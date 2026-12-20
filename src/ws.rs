//! Minimal WebSocket (RFC 6455) server framing, hand-rolled.
//!
//! Why not a crate: the handshake needs SHA-1 + base64 (~100 lines
//! below) and the frame codec is another ~100. zeiger's whole point
//! is near-zero dependencies (qrcode + libc), and a tungstenite-
//! style crate would outweigh the rest of the server combined.
//! SHA-1 here is only the RFC 6455 accept-key ritual, not security:
//! auth is the pairing token, checked before the upgrade.
//!
//! Scope: server side only. Client frames must be masked (RFC
//! requires it; browsers always mask). Text/binary messages,
//! fragmentation reassembly, ping->pong, close echo. No
//! extensions (permessage-deflate not offered, so none used).

use std::io::{self, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::Mutex;

const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
/// Same cap as HTTP bodies: clipboard_set can be ~100k chars.
const MAX_MESSAGE: usize = 2_000_000;

pub enum Message {
    Text(Vec<u8>),
    Close,
}

/// Sec-WebSocket-Accept value for a client's Sec-WebSocket-Key.
pub fn accept_key(client_key: &str) -> String {
    let mut input = Vec::with_capacity(client_key.len() + GUID.len());
    input.extend_from_slice(client_key.trim().as_bytes());
    input.extend_from_slice(GUID.as_bytes());
    base64_encode(&sha1(&input))
}

/// Read one complete message, answering pings and reassembling
/// fragments along the way. `None` = connection dead / protocol
/// error; caller just drops it (the page reconnects or falls
/// back to HTTP).
pub fn read_message(
    reader: &mut BufReader<TcpStream>,
    writer: &Mutex<TcpStream>,
) -> Option<Message> {
    let mut assembled: Vec<u8> = Vec::new();
    let mut assembling = false;
    loop {
        let (fin, opcode, payload) = read_frame(reader)?;
        match opcode {
            0x0 => {
                // Continuation.
                if !assembling {
                    return None;
                }
                assembled.extend_from_slice(&payload);
                if assembled.len() > MAX_MESSAGE {
                    return None;
                }
                if fin {
                    return Some(Message::Text(assembled));
                }
            }
            0x1 | 0x2 => {
                // Text / binary (events are JSON either way).
                if assembling {
                    return None;
                }
                if fin {
                    return Some(Message::Text(payload));
                }
                assembling = true;
                assembled = payload;
            }
            0x8 => {
                // Close: echo it back, then done.
                let _ = write_frame(writer, 0x8, &payload);
                return Some(Message::Close);
            }
            0x9 => {
                // Ping -> pong, identical payload.
                write_frame(writer, 0xA, &payload).ok()?;
            }
            0xA => {} // Pong: nothing to do.
            _ => return None,
        }
    }
}

fn read_frame(reader: &mut BufReader<TcpStream>) -> Option<(bool, u8, Vec<u8>)> {
    let mut head = [0u8; 2];
    reader.read_exact(&mut head).ok()?;
    let fin = head[0] & 0x80 != 0;
    if head[0] & 0x70 != 0 {
        return None; // RSV bits: no extensions negotiated.
    }
    let opcode = head[0] & 0x0F;
    let masked = head[1] & 0x80 != 0;
    if !masked {
        return None; // RFC 6455: server MUST close on unmasked client frame.
    }
    let mut len = (head[1] & 0x7F) as usize;
    if len == 126 {
        let mut ext = [0u8; 2];
        reader.read_exact(&mut ext).ok()?;
        len = u16::from_be_bytes(ext) as usize;
    } else if len == 127 {
        let mut ext = [0u8; 8];
        reader.read_exact(&mut ext).ok()?;
        len = usize::try_from(u64::from_be_bytes(ext)).ok()?;
    }
    if len > MAX_MESSAGE {
        return None;
    }
    // Control frames (close/ping/pong) are never fragmented, <=125 bytes.
    if opcode >= 0x8 && (!fin || len > 125) {
        return None;
    }
    let mut mask = [0u8; 4];
    reader.read_exact(&mut mask).ok()?;
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).ok()?;
    for (i, byte) in payload.iter_mut().enumerate() {
        *byte ^= mask[i % 4];
    }
    Some((fin, opcode, payload))
}

/// Server frames are never masked.
pub fn write_text(writer: &Mutex<TcpStream>, text: &str) -> io::Result<()> {
    write_frame(writer, 0x1, text.as_bytes())
}

/// One lock per frame: acks, pongs and server broadcasts (typing
/// mode) share the socket and must never interleave mid-frame.
fn write_frame(writer: &Mutex<TcpStream>, opcode: u8, payload: &[u8]) -> io::Result<()> {
    let mut head = Vec::with_capacity(10);
    head.push(0x80 | opcode);
    match payload.len() {
        n if n < 126 => head.push(n as u8),
        n if n <= u16::MAX as usize => {
            head.push(126);
            head.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            head.push(127);
            head.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    head.extend_from_slice(payload);
    let mut stream = writer.lock().unwrap();
    stream.write_all(&head)?;
    stream.flush()
}

// ---------- SHA-1 (FIPS 180-1), handshake only ----------

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, &word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let tmp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = tmp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

// ---------- base64 encode (RFC 4648, padded) ----------

fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0] as u32,
            *chunk.get(1).unwrap_or(&0) as u32,
            *chunk.get(2).unwrap_or(&0) as u32,
        ];
        let n = (b[0] << 16) | (b[1] << 8) | b[2];
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc6455_accept_example() {
        // RFC 6455 section 1.3 worked example.
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn sha1_known_vectors() {
        let hex = |d: &[u8]| sha1(d).iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
    }

    #[test]
    fn base64_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }
}
