//! mDNS responder for `zeiger.local` — hand-rolled, no deps.
//!
//! Why: the bookmarkable persistent-token URL carries the LAN IP,
//! which changes between home/cafe/campus. `zeiger.local` follows
//! the machine instead. The QR still encodes the LAN IP (most
//! reliable scan); mDNS is the convenience layer on top.
//!
//! Scope, deliberately small: answer A queries for `zeiger.local`
//! with the current LAN IP, AAAA/other types with NODATA (empty
//! answer, so resolvers don't stall waiting). No service records
//! (PTR/SRV/TXT): nothing needs discovery, and a TXT record must
//! never carry the pairing token — that would broadcast the
//! credential to the whole LAN. No name probing/conflict handling
//! either: two zeigers on one LAN would both answer, so the name
//! is only unambiguous with one zeiger per network (the QR/IP URL
//! always works regardless).
//!
//! Coexists with avahi/Bonjour/adb on UDP 5353 via SO_REUSEADDR +
//! SO_REUSEPORT. (Side effect of REUSEPORT: a datagram unicast
//! directly to this host's :5353 may be load-balanced to avahi
//! instead of us. The standard paths -- multicast query, QU bit,
//! legacy ephemeral-port querier -- all reach us, verified
//! against avahi-resolve and raw python queries.) Any failure (bind, multicast join, client
//! isolation) logs one line and the server keeps running: mDNS is
//! convenience, never fatal. `--no-mdns` turns it off.
//!
//! Idle cost: one thread parked in recv_from, waking every few
//! seconds to notice network changes, no periodic announcements.
//! The LAN IP is resolved at query time (the UDP-connect trick
//! in `crate::lan_ip`).
//!
//! Autostart races the network: at boot the service can start
//! before Wi-Fi associates, when there is no LAN interface yet
//! (lan_ip falls back to 127.0.0.1 and the multicast join fails
//! ENODEV). Giving up there left zeiger.local dead until a manual
//! restart, so setup retries with backoff until a usable LAN IP
//! appears, and rejoins when the IP changes (office -> home,
//! suspend/resume on another network): the multicast membership
//! is tied to the interface it joined on.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

pub const MDNS_NAME: &str = "zeiger.local";
const MDNS_PORT: u16 = 5353;
const MDNS_GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const TTL_SECS: u32 = 120;

const TYPE_A: u16 = 1;
const TYPE_ANY: u16 = 255;
const CLASS_IN: u16 = 1;
const CLASS_ANY: u16 = 255;
const QU_BIT: u16 = 0x8000;
const CACHE_FLUSH: u16 = 0x8000;

/// Start the responder thread. `bind_host` is the server's bind
/// address: wildcard means "answer with the current LAN IP",
/// a specific IPv4 means "answer with that", anything else
/// (IPv6, loopback-only setups still get LAN IP if wildcard)
/// is handled by falling back to the LAN IP. Never blocks,
/// never fails the caller.
pub fn spawn(bind_host: &str) {
    let fixed_ip = match bind_host.parse::<Ipv4Addr>() {
        Ok(ip) if !ip.is_unspecified() && !ip.is_loopback() => Some(ip),
        _ => None,
    };
    std::thread::spawn(move || run(fixed_ip));
}

fn current_ip(fixed_ip: Option<Ipv4Addr>) -> Ipv4Addr {
    fixed_ip.unwrap_or_else(|| crate::lan_ip().parse().unwrap_or(Ipv4Addr::LOCALHOST))
}

/// An IP mDNS can actually join/answer on. Loopback means "no
/// network yet" (the lan_ip fallback at boot); link-local means
/// DHCP has not finished. Neither is reachable from the phone.
fn usable_ip(ip: Ipv4Addr) -> bool {
    !ip.is_loopback()
        && !ip.is_unspecified()
        && !ip.is_link_local()
        && !ip.is_multicast()
        && !ip.is_broadcast()
}

fn run(fixed_ip: Option<Ipv4Addr>) -> ! {
    let mut backoff = Duration::from_secs(1);
    let mut logged_waiting = false;
    loop {
        match setup(fixed_ip) {
            Ok((socket, joined_ip)) => {
                backoff = Duration::from_secs(1);
                logged_waiting = false;
                serve(&socket, joined_ip, fixed_ip);
                // serve returns only when the LAN IP changed:
                // drop the socket (and its stale membership)
                // and rejoin on the new network.
                eprintln!("[zeiger] mDNS: network changed, rejoining");
            }
            Err(exc) => {
                if !logged_waiting {
                    eprintln!("[zeiger] mDNS waiting for network ({exc}); retrying");
                    logged_waiting = true;
                }
                std::thread::sleep(backoff);
                backoff = (backoff * 2).min(Duration::from_secs(10));
            }
        }
    }
}

fn setup(fixed_ip: Option<Ipv4Addr>) -> io::Result<(UdpSocket, Ipv4Addr)> {
    let ip = current_ip(fixed_ip);
    if !usable_ip(ip) {
        return Err(io::Error::new(
            io::ErrorKind::AddrNotAvailable,
            format!("no LAN IP yet ({ip})"),
        ));
    }
    let socket = bind_reuse()?;
    // Join on the LAN interface specifically, not UNSPECIFIED:
    // at boot the default route may not exist yet (ENODEV), and
    // an explicit interface makes the membership's lifetime
    // obvious when the network changes.
    socket.join_multicast_v4(&MDNS_GROUP, &ip)?;
    // RFC 6762: mDNS packets go out with TTL 255 so receivers can
    // tell they originated on-link.
    let _ = socket.set_multicast_ttl_v4(255);
    // Wake periodically to notice network changes even when no
    // queries arrive (a stale membership hears none).
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    eprintln!("[zeiger] mDNS: {MDNS_NAME} -> {ip} (UDP {MDNS_PORT})");
    Ok((socket, ip))
}

fn serve(socket: &UdpSocket, joined_ip: Ipv4Addr, fixed_ip: Option<Ipv4Addr>) {
    // One gratuitous announcement so caches learn the name
    // without waiting for a query. No periodic re-announce:
    // idle means idle.
    if let Some(announce) = build_response(
        0,
        &[Question {
            qtype: TYPE_A,
            qu: false,
        }],
        joined_ip,
        false,
    ) {
        let _ = socket.send_to(&announce, (MDNS_GROUP, MDNS_PORT));
    }

    let mut buf = [0u8; 4096];
    // Single-entry rate limit: identical query burst from the
    // same source within 100 ms gets one answer. Resolvers that
    // lost the packet retry after ~1 s, so this never starves a
    // real retry; it only blunts reflection/amplification games
    // (response is about the size of the query anyway).
    let mut last: Option<(SocketAddr, Vec<u16>, Instant)> = None;
    // Multicast responses are heard by everyone, so a second
    // identical one within 100 ms is pure noise. This happens
    // in practice: avahi queries on every interface (wlan,
    // tailscale, virbr, loopback) and a wildcard socket hears
    // each copy. Dedupe multicast answers across sources;
    // unicast (QU/legacy) answers are never deduped this way.
    let mut last_multicast: Option<(Vec<u16>, Instant)> = None;
    loop {
        let (len, src) = match socket.recv_from(&mut buf) {
            Ok(pair) => pair,
            Err(exc)
                if matches!(
                    exc.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                // Read timeout: the periodic network check.
                if current_ip(fixed_ip) != joined_ip {
                    return;
                }
                continue;
            }
            Err(_) => {
                // Transient recv errors (e.g. ICMP port
                // unreachable surfacing on some platforms) must
                // not kill the responder or spin the CPU.
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
        };
        if current_ip(fixed_ip) != joined_ip {
            return;
        }
        let Some((id, questions)) = parse_query(&buf[..len]) else {
            continue;
        };
        if questions.is_empty() {
            continue;
        }
        let qtypes: Vec<u16> = questions.iter().map(|q| q.qtype).collect();
        let now = Instant::now();
        if let Some((last_src, last_qtypes, last_at)) = &last {
            if *last_src == src
                && *last_qtypes == qtypes
                && now.duration_since(*last_at) < Duration::from_millis(100)
            {
                continue;
            }
        }
        // QU bit, or a legacy querier on an ephemeral port:
        // unicast answer, echoing the query ID. Otherwise
        // multicast answer with ID 0 (RFC 6762 §18.1).
        // Question section: mDNS responses must not carry one
        // (avahi/Bonjour ignore responses that do -- verified
        // against avahi-resolve); only legacy unicast queriers
        // get the question echoed back, per RFC 6762 §6.7.
        let legacy = src.port() != MDNS_PORT;
        let unicast = legacy || questions.iter().any(|q| q.qu);
        if !unicast {
            if let Some((last_qtypes, last_at)) = &last_multicast {
                if *last_qtypes == qtypes
                    && now.duration_since(*last_at) < Duration::from_millis(100)
                {
                    continue;
                }
            }
        }
        let response_id = if unicast { id } else { 0 };
        let Some(response) = build_response(response_id, &questions, current_ip(fixed_ip), legacy)
        else {
            continue;
        };
        let dest: SocketAddr = if unicast {
            src
        } else {
            SocketAddr::from((MDNS_GROUP, MDNS_PORT))
        };
        if socket.send_to(&response, dest).is_ok() {
            if !unicast {
                last_multicast = Some((qtypes.clone(), now));
            }
            last = Some((src, qtypes, now));
        }
    }
}

#[derive(Debug, PartialEq)]
struct Question {
    qtype: u16,
    qu: bool,
}

/// Parse a DNS query, returning only the questions that ask for
/// `zeiger.local` in class IN/ANY. Returns None for anything
/// malformed or not a query — mDNS sockets see plenty of other
/// people's traffic; ignoring is the correct response.
fn parse_query(buf: &[u8]) -> Option<(u16, Vec<Question>)> {
    if buf.len() < 12 {
        return None;
    }
    let id = u16::from_be_bytes([buf[0], buf[1]]);
    let flags = u16::from_be_bytes([buf[2], buf[3]]);
    if flags & 0x8000 != 0 {
        return None; // QR set: it's a response, not a query
    }
    if flags & 0x7800 != 0 {
        return None; // opcode != QUERY
    }
    let qdcount = u16::from_be_bytes([buf[4], buf[5]]) as usize;
    if qdcount == 0 || qdcount > 16 {
        return None;
    }
    let mut offset = 12;
    let mut questions = Vec::new();
    for _ in 0..qdcount {
        let (name, next) = read_name(buf, offset)?;
        offset = next;
        if offset + 4 > buf.len() {
            return None;
        }
        let qtype = u16::from_be_bytes([buf[offset], buf[offset + 1]]);
        let qclass = u16::from_be_bytes([buf[offset + 2], buf[offset + 3]]);
        offset += 4;
        let class = qclass & !QU_BIT;
        if name.eq_ignore_ascii_case(MDNS_NAME) && (class == CLASS_IN || class == CLASS_ANY) {
            questions.push(Question {
                qtype,
                qu: qclass & QU_BIT != 0,
            });
        }
    }
    Some((id, questions))
}

/// Read a (possibly compressed) DNS name. Returns the dotted
/// name without trailing dot and the offset just past the name
/// in the original stream (past the pointer, if one was used).
/// Bounds-checked and loop-safe: compression pointers must jump
/// backwards and at most a few times.
fn read_name(buf: &[u8], start: usize) -> Option<(String, usize)> {
    let mut labels: Vec<String> = Vec::new();
    let mut offset = start;
    let mut next_after_name: Option<usize> = None;
    let mut jumps = 0;
    loop {
        let len = *buf.get(offset)? as usize;
        if len == 0 {
            offset += 1;
            break;
        }
        if len & 0xC0 == 0xC0 {
            // Compression pointer: 14-bit offset.
            let lo = *buf.get(offset + 1)? as usize;
            let target = ((len & 0x3F) << 8) | lo;
            if target >= offset {
                return None; // pointers only jump backwards
            }
            if next_after_name.is_none() {
                next_after_name = Some(offset + 2);
            }
            jumps += 1;
            if jumps > 8 {
                return None;
            }
            offset = target;
            continue;
        }
        if len & 0xC0 != 0 {
            return None; // reserved label types
        }
        offset += 1;
        let end = offset.checked_add(len)?;
        let label = buf.get(offset..end)?;
        labels.push(String::from_utf8_lossy(label).into_owned());
        if labels.len() > 16 {
            return None;
        }
        offset = end;
    }
    let name = labels.join(".");
    if name.len() > 253 {
        return None;
    }
    Some((name, next_after_name.unwrap_or(offset)))
}

fn write_name(out: &mut Vec<u8>, name: &str) {
    for label in name.split('.') {
        out.push(label.len() as u8);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
}

/// Build the response for already-filtered zeiger.local
/// questions. A/ANY get an A record. Other types (AAAA
/// included): with `include_questions` (legacy unicast) they
/// get NODATA — question echoed, zero answers — so the
/// resolver stops waiting immediately. Without it (real mDNS
/// responses carry no question section), a query asking only
/// for non-A types gets no response at all: an answer-less,
/// question-less packet would convey nothing.
fn build_response(
    id: u16,
    questions: &[Question],
    ip: Ipv4Addr,
    include_questions: bool,
) -> Option<Vec<u8>> {
    if questions.is_empty() {
        return None;
    }
    let answers = questions
        .iter()
        .filter(|q| q.qtype == TYPE_A || q.qtype == TYPE_ANY)
        .count();
    if answers == 0 && !include_questions {
        return None;
    }
    let echoed = if include_questions {
        questions.len()
    } else {
        0
    };
    let mut out = Vec::with_capacity(64 + questions.len() * 24);
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&0x8400u16.to_be_bytes()); // QR + AA, rcode 0
    out.extend_from_slice(&(echoed as u16).to_be_bytes());
    out.extend_from_slice(&(answers as u16).to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes()); // NSCOUNT
    out.extend_from_slice(&0u16.to_be_bytes()); // ARCOUNT
    if include_questions {
        for q in questions {
            write_name(&mut out, MDNS_NAME);
            out.extend_from_slice(&q.qtype.to_be_bytes());
            out.extend_from_slice(&CLASS_IN.to_be_bytes());
        }
    }
    for q in questions {
        if q.qtype == TYPE_A || q.qtype == TYPE_ANY {
            write_name(&mut out, MDNS_NAME);
            out.extend_from_slice(&TYPE_A.to_be_bytes());
            // Legacy unicast (RFC 6762 §6.7): plain class, no
            // cache-flush bit, TTL capped at 10s. Android's
            // resolver is a legacy querier and silently drops
            // answers carrying the cache-flush class 0x8001 --
            // verified live: queries arrived, retries never
            // stopped, until the class was plain IN.
            let (class, ttl) = if include_questions {
                (CLASS_IN, 10)
            } else {
                (CLASS_IN | CACHE_FLUSH, TTL_SECS)
            };
            out.extend_from_slice(&class.to_be_bytes());
            out.extend_from_slice(&ttl.to_be_bytes());
            out.extend_from_slice(&4u16.to_be_bytes());
            out.extend_from_slice(&ip.octets());
        }
    }
    Some(out)
}

/// Bind UDP 5353 with address/port reuse so we coexist with
/// avahi/Bonjour/adb instead of failing with EADDRINUSE.
/// std can't set socket options before bind, hence the raw
/// socket dance per platform.
#[cfg(unix)]
fn bind_reuse() -> io::Result<UdpSocket> {
    use std::os::unix::io::FromRawFd;
    // SAFETY: plain socket()/setsockopt()/bind() with checked
    // return values; the fd is closed on every error path and
    // ownership moves to the UdpSocket on success.
    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let one: libc::c_int = 1;
        let opt_len = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_REUSEADDR,
            &one as *const _ as *const libc::c_void,
            opt_len,
        );
        // SO_REUSEPORT is what actually lets multiple processes
        // share 5353 on Linux/macOS; ignore failure (some BSDs
        // spell it differently) and let bind() be the judge.
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_REUSEPORT,
            &one as *const _ as *const libc::c_void,
            opt_len,
        );
        let mut addr: libc::sockaddr_in = std::mem::zeroed();
        #[cfg(any(
            target_os = "macos",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd"
        ))]
        {
            addr.sin_len = std::mem::size_of::<libc::sockaddr_in>() as u8;
        }
        addr.sin_family = libc::AF_INET as libc::sa_family_t;
        addr.sin_port = MDNS_PORT.to_be();
        addr.sin_addr.s_addr = libc::INADDR_ANY.to_be();
        let rc = libc::bind(
            fd,
            &addr as *const _ as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
        );
        if rc != 0 {
            let err = io::Error::last_os_error();
            libc::close(fd);
            return Err(err);
        }
        Ok(UdpSocket::from_raw_fd(fd))
    }
}

#[cfg(windows)]
fn bind_reuse() -> io::Result<UdpSocket> {
    use std::os::windows::io::FromRawSocket;
    // Same shape as the other winsock/user32 FFI in this
    // codebase: declare what we call, check every return.
    #[link(name = "ws2_32")]
    extern "system" {
        fn WSAStartup(version: u16, data: *mut u8) -> i32;
        fn socket(af: i32, ty: i32, protocol: i32) -> usize;
        fn setsockopt(s: usize, level: i32, optname: i32, optval: *const u8, optlen: i32) -> i32;
        fn bind(s: usize, addr: *const SockaddrIn, addrlen: i32) -> i32;
        fn closesocket(s: usize) -> i32;
        fn WSAGetLastError() -> i32;
    }
    #[repr(C)]
    struct SockaddrIn {
        sin_family: u16,
        sin_port: u16,
        sin_addr: u32,
        sin_zero: [u8; 8],
    }
    const AF_INET: i32 = 2;
    const SOCK_DGRAM: i32 = 2;
    const IPPROTO_UDP: i32 = 17;
    const SOL_SOCKET: i32 = 0xffff;
    const SO_REUSEADDR: i32 = 0x0004;
    const INVALID_SOCKET: usize = usize::MAX;
    // SAFETY: WSAStartup with a 408-byte WSADATA buffer (the
    // documented size), socket options set before bind, socket
    // closed on error, ownership moves to UdpSocket on success.
    // Windows SO_REUSEADDR allows sharing the port with Bonjour
    // (weaker semantics than Unix, but the standard approach).
    unsafe {
        let mut wsadata = [0u8; 408];
        if WSAStartup(0x0202, wsadata.as_mut_ptr()) != 0 {
            return Err(io::Error::from_raw_os_error(WSAGetLastError()));
        }
        let s = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
        if s == INVALID_SOCKET {
            return Err(io::Error::from_raw_os_error(WSAGetLastError()));
        }
        let one: i32 = 1;
        setsockopt(
            s,
            SOL_SOCKET,
            SO_REUSEADDR,
            &one as *const i32 as *const u8,
            std::mem::size_of::<i32>() as i32,
        );
        let addr = SockaddrIn {
            sin_family: AF_INET as u16,
            sin_port: MDNS_PORT.to_be(),
            sin_addr: 0, // INADDR_ANY
            sin_zero: [0; 8],
        };
        if bind(s, &addr, std::mem::size_of::<SockaddrIn>() as i32) != 0 {
            let err = io::Error::from_raw_os_error(WSAGetLastError());
            closesocket(s);
            return Err(err);
        }
        Ok(UdpSocket::from_raw_socket(
            s as std::os::windows::io::RawSocket,
        ))
    }
}

#[cfg(not(any(unix, windows)))]
fn bind_reuse() -> io::Result<UdpSocket> {
    UdpSocket::bind((Ipv4Addr::UNSPECIFIED, MDNS_PORT))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPE_AAAA: u16 = 28;

    fn query(id: u16, name: &str, qtype: u16, qclass: u16) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&id.to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes()); // flags: query
        out.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT
        out.extend_from_slice(&0u16.to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes());
        write_name(&mut out, name);
        out.extend_from_slice(&qtype.to_be_bytes());
        out.extend_from_slice(&qclass.to_be_bytes());
        out
    }

    #[test]
    fn a_query_gets_a_answer() {
        let packet = query(0x1234, "zeiger.local", TYPE_A, CLASS_IN);
        let (id, questions) = parse_query(&packet).unwrap();
        assert_eq!(id, 0x1234);
        assert_eq!(
            questions,
            vec![Question {
                qtype: TYPE_A,
                qu: false
            }]
        );
        let ip = Ipv4Addr::new(192, 168, 1, 42);
        let response = build_response(0, &questions, ip, false).unwrap();
        // Header: ID 0 (multicast), QR+AA, NO question section
        // (mDNS responses must not carry one), 1 answer.
        assert_eq!(&response[0..2], &[0, 0]);
        assert_eq!(&response[2..4], &[0x84, 0x00]);
        assert_eq!(&response[4..6], &[0, 0]);
        assert_eq!(&response[6..8], &[0, 1]);
        // Answer tail: type A, cache-flush class, TTL 120,
        // rdlen 4, IP.
        let tail = &response[response.len() - 14..];
        assert_eq!(&tail[0..2], &[0, 1]);
        assert_eq!(&tail[2..4], &[0x80, 0x01]);
        assert_eq!(&tail[4..8], &120u32.to_be_bytes());
        assert_eq!(&tail[8..10], &[0, 4]);
        assert_eq!(&tail[10..14], &[192, 168, 1, 42]);
    }

    #[test]
    fn qu_bit_and_case_and_trailing_dot() {
        // Uppercase name, QU bit set on the class.
        let packet = query(7, "ZEIGER.LOCAL", TYPE_A, CLASS_IN | QU_BIT);
        let (_, questions) = parse_query(&packet).unwrap();
        assert_eq!(
            questions,
            vec![Question {
                qtype: TYPE_A,
                qu: true
            }]
        );
    }

    #[test]
    fn aaaa_gets_nodata() {
        let packet = query(9, "zeiger.local", TYPE_AAAA, CLASS_IN);
        let (_, questions) = parse_query(&packet).unwrap();
        // Legacy unicast: question echoed, zero answers = NODATA.
        let response = build_response(9, &questions, Ipv4Addr::new(10, 0, 0, 5), true).unwrap();
        assert_eq!(&response[0..2], &[0, 9]); // unicast: ID echoed
        assert_eq!(&response[4..6], &[0, 1]); // question echoed
        assert_eq!(&response[6..8], &[0, 0]); // zero answers: NODATA
                                              // Real mDNS (no question section): AAAA-only gets silence,
                                              // an answer-less packet would convey nothing.
        assert!(build_response(0, &questions, Ipv4Addr::new(10, 0, 0, 5), false).is_none());
    }

    #[test]
    fn legacy_unicast_answer_is_plain_dns() {
        // Android resolver: ephemeral port, RD set, no QU bit.
        // The answer must look like plain DNS -- question echoed,
        // class IN with NO cache-flush bit, TTL capped at 10 --
        // or Android silently drops it (verified live).
        let packet = query(0x1234, "zeiger.local", TYPE_A, CLASS_IN);
        let (_, questions) = parse_query(&packet).unwrap();
        let response =
            build_response(0x1234, &questions, Ipv4Addr::new(10, 0, 0, 5), true).unwrap();
        assert_eq!(&response[0..2], &[0x12, 0x34]); // ID echoed
        assert_eq!(&response[4..6], &[0, 1]); // question echoed
        assert_eq!(&response[6..8], &[0, 1]); // one answer
        let tail = &response[response.len() - 14..];
        assert_eq!(&tail[0..2], &[0, 1]); // type A
        assert_eq!(&tail[2..4], &[0, 1]); // class IN, no cache-flush
        assert_eq!(&tail[4..8], &10u32.to_be_bytes()); // TTL capped
        assert_eq!(&tail[10..14], &[10, 0, 0, 5]);
    }

    #[test]
    fn other_names_and_malformed_ignored() {
        // Different name: parses, but no questions for us.
        let packet = query(1, "kimlaptop.local", TYPE_A, CLASS_IN);
        let (_, questions) = parse_query(&packet).unwrap();
        assert!(questions.is_empty());
        assert!(build_response(0, &questions, Ipv4Addr::LOCALHOST, false).is_none());
        // Response packet (QR set) is not a query.
        let mut response = query(1, "zeiger.local", TYPE_A, CLASS_IN);
        response[2] = 0x84;
        assert!(parse_query(&response).is_none());
        // Truncated / garbage.
        assert!(parse_query(&[]).is_none());
        assert!(parse_query(&[0xff; 11]).is_none());
        let mut truncated = query(1, "zeiger.local", TYPE_A, CLASS_IN);
        truncated.truncate(16);
        assert!(parse_query(&truncated).is_none());
        // Label length running past the packet.
        let mut bad_label = query(1, "zeiger.local", TYPE_A, CLASS_IN);
        bad_label[12] = 60;
        assert!(parse_query(&bad_label).is_none());
    }

    #[test]
    fn compression_pointer_question() {
        // Two questions; second name is a pointer to the first.
        let mut packet = Vec::new();
        packet.extend_from_slice(&3u16.to_be_bytes());
        packet.extend_from_slice(&0u16.to_be_bytes());
        packet.extend_from_slice(&2u16.to_be_bytes()); // QDCOUNT 2
        packet.extend_from_slice(&0u16.to_be_bytes());
        packet.extend_from_slice(&0u16.to_be_bytes());
        packet.extend_from_slice(&0u16.to_be_bytes());
        write_name(&mut packet, "zeiger.local");
        packet.extend_from_slice(&TYPE_A.to_be_bytes());
        packet.extend_from_slice(&CLASS_IN.to_be_bytes());
        packet.extend_from_slice(&[0xC0, 0x0C]); // -> offset 12
        packet.extend_from_slice(&TYPE_AAAA.to_be_bytes());
        packet.extend_from_slice(&(CLASS_IN | QU_BIT).to_be_bytes());
        let (_, questions) = parse_query(&packet).unwrap();
        assert_eq!(
            questions,
            vec![
                Question {
                    qtype: TYPE_A,
                    qu: false
                },
                Question {
                    qtype: TYPE_AAAA,
                    qu: true
                },
            ]
        );
        // Pointer loop (points at itself) is rejected, not hung on.
        let mut loopy = query(1, "zeiger.local", TYPE_A, CLASS_IN);
        loopy[12] = 0xC0;
        loopy[13] = 12;
        assert!(parse_query(&loopy).is_none());
    }

    #[test]
    fn usable_ip_rejects_boot_and_dhcp_states() {
        // Boot race: lan_ip fallback before Wi-Fi associates.
        assert!(!usable_ip(Ipv4Addr::LOCALHOST));
        assert!(!usable_ip(Ipv4Addr::UNSPECIFIED));
        // DHCP not finished yet.
        assert!(!usable_ip(Ipv4Addr::new(169, 254, 1, 2)));
        assert!(usable_ip(Ipv4Addr::new(192, 168, 1, 18)));
        assert!(usable_ip(Ipv4Addr::new(10, 100, 8, 133)));
    }
}
