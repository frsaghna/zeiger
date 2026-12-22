//! TLS with a persistent self-signed certificate.
//!
//! The token and every keystroke used to travel in cleartext on the
//! LAN. Now the server speaks HTTPS/WSS by default, with a
//! self-signed cert generated once per machine and stored under the
//! config dir, so the phone's "not private" warning is a once-per-
//! device tap (Advanced -> Proceed), not a per-run ritual. The cert
//! is an end-entity server cert, not a CA: trusting it on the phone
//! can never mint certs for other sites if the key leaks.
//!
//! TLS itself is rustls (ring provider) and cert generation is
//! rcgen -- the two crates this project deliberately added deps
//! for. Hand-rolling TLS would be malpractice; everything above it
//! (HTTP, WebSocket, JSON) stays hand-rolled std.
//!
//! Stored files (paths::tls_dir): cert.der, key.der (0600 on Unix),
//! meta.txt (SAN list + expiry we generated with). On startup the
//! stored cert is reused only if its SANs still cover the current
//! LAN IP / hostname / bind address and it is not near expiry;
//! otherwise a fresh one is generated (the phone warns once more).
//! Delete the directory to force a new cert.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::ServerConfig;

/// ~2.2 years: long enough that the warning stays once-per-device,
/// under the 825-day cap some mobile trust stores enforce.
const VALIDITY_DAYS: i64 = 800;
/// Regenerate this long before expiry so a cert never dies mid-use.
const RENEW_BEFORE_DAYS: i64 = 30;

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Machine hostname, best effort per OS. Only used as a cert SAN,
/// so a miss just means one fewer name on the cert.
fn hostname() -> Option<String> {
    for var in ["HOSTNAME", "COMPUTERNAME"] {
        if let Ok(value) = std::env::var(var) {
            let value = value.trim().to_string();
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        // SAFETY: gethostname writes at most buf.len() bytes and
        // NUL-terminates on success (Linux/macOS both do).
        let rc = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
        if rc == 0 {
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            let name = String::from_utf8_lossy(&buf[..end]).trim().to_string();
            if !name.is_empty() {
                return Some(name);
            }
        }
        if let Ok(name) = fs::read_to_string("/etc/hostname") {
            let name = name.trim().to_string();
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    None
}

/// Names/addresses the cert must cover: the LAN IP the QR points
/// at, zeiger.local (the mDNS bookmark name), loopback (local
/// testing), localhost, the hostname (and its .local mDNS form),
/// and a specific bind address when given. Adding zeiger.local
/// regenerated existing certs once on upgrade -- the phone warns
/// one extra time, then never again.
pub fn required_sans(bind_host: &str) -> Vec<String> {
    let mut sans: Vec<String> = Vec::new();
    let mut push = |name: &str| {
        let name = name.trim().trim_end_matches('.').to_string();
        if !name.is_empty() && !sans.contains(&name) {
            sans.push(name);
        }
    };
    push(&crate::lan_ip());
    push("127.0.0.1");
    push("::1");
    push("localhost");
    push(crate::mdns::MDNS_NAME);
    if let Some(host) = hostname() {
        // Strip any domain: "kimlaptop.lan" -> also cover bare name.
        if let Some((short, _)) = host.split_once('.') {
            push(short);
        }
        push(&host);
        if !host.contains('.') {
            push(&format!("{host}.local"));
        }
    }
    // 0.0.0.0 / :: are bind wildcards, not names a phone dials.
    if bind_host != "0.0.0.0" && bind_host != "::" {
        push(bind_host);
    }
    sans
}

struct StoredMeta {
    expiry_unix: i64,
    sans: Vec<String>,
}

fn read_meta(path: &Path) -> Option<StoredMeta> {
    let text = fs::read_to_string(path).ok()?;
    let mut expiry_unix = None;
    let mut sans = Vec::new();
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("expiry=") {
            expiry_unix = value.trim().parse().ok();
        } else if let Some(value) = line.strip_prefix("san=") {
            sans.push(value.trim().to_string());
        }
    }
    Some(StoredMeta { expiry_unix: expiry_unix?, sans })
}

/// True when the stored cert can be reused: every required SAN is
/// covered (case-insensitive for names) and expiry is comfortably
/// ahead. A LAN IP change therefore triggers regeneration.
fn meta_covers(meta: &StoredMeta, required: &[String], now: i64) -> bool {
    if meta.expiry_unix - now < RENEW_BEFORE_DAYS * 86_400 {
        return false;
    }
    required.iter().all(|want| {
        meta.sans
            .iter()
            .any(|have| have.eq_ignore_ascii_case(want))
    })
}

fn build_config(cert_der: Vec<u8>, key_der: Vec<u8>) -> io::Result<Arc<ServerConfig>> {
    // ring on purpose (no aws-lc cmake/nasm build, no OpenSSL);
    // rustls deprecates it only for lacking post-quantum KX,
    // which a LAN trackpad does not need.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(cert_der)],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der)),
        )
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

/// Civil date (y, m, d) for a unix timestamp, UTC. Howard
/// Hinnant's days-from-civil inverse; avoids a date crate for the
/// two dates rcgen needs.
fn civil_from_unix(unix: i64) -> (i32, u8, u8) {
    let days = unix.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u8, d as u8)
}

fn generate(sans: &[String], now: i64) -> io::Result<(Vec<u8>, Vec<u8>, i64)> {
    let key_pair = rcgen::KeyPair::generate()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    let mut params = rcgen::CertificateParams::new(sans.to_vec())
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "zeiger");
    params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
    // Backdate a day for phone/PC clock skew.
    let (y, m, d) = civil_from_unix(now - 86_400);
    params.not_before = rcgen::date_time_ymd(y, m, d);
    let expiry = now + VALIDITY_DAYS * 86_400;
    let (y, m, d) = civil_from_unix(expiry);
    params.not_after = rcgen::date_time_ymd(y, m, d);
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    Ok((
        cert.der().to_vec(),
        key_pair.serialize_der(),
        expiry,
    ))
}

fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // Write-then-rename so a crash never leaves a half cert.
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path)
}

/// Load the stored cert if it still covers `required`, else
/// generate + store a fresh one. Returns a ready rustls config.
pub fn ensure_config_in(dir: &Path, required: &[String]) -> io::Result<Arc<ServerConfig>> {
    let cert_path = dir.join("cert.der");
    let key_path = dir.join("key.der");
    let meta_path = dir.join("meta.txt");
    let now = now_unix();

    if let Some(meta) = read_meta(&meta_path) {
        if meta_covers(&meta, required, now) {
            if let (Ok(cert), Ok(key)) = (fs::read(&cert_path), fs::read(&key_path)) {
                // If the stored pair no longer parses as a pair
                // (corruption, hand-edited), fall through and
                // regenerate instead of failing startup.
                if let Ok(config) = build_config(cert, key) {
                    return Ok(config);
                }
            }
        }
    }

    fs::create_dir_all(dir)?;
    let (cert, key, expiry) = generate(required, now)?;
    write_private(&cert_path, &cert)?;
    write_private(&key_path, &key)?;
    let mut meta = format!("expiry={expiry}\n");
    for san in required {
        meta.push_str(&format!("san={san}\n"));
    }
    write_private(&meta_path, meta.as_bytes())?;
    eprintln!(
        "[zeiger] generated self-signed TLS certificate in {} \
         (phone warns once per device; delete that folder to reset)",
        dir.display()
    );
    build_config(cert, key)
}

/// Startup entry: config for the standard per-OS cert location.
pub fn ensure_config(bind_host: &str) -> io::Result<Arc<ServerConfig>> {
    let dir: PathBuf = crate::paths::tls_dir();
    ensure_config_in(&dir, &required_sans(bind_host))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_unix(0), (1970, 1, 1));
        assert_eq!(civil_from_unix(1_767_225_600), (2026, 1, 1));
        assert_eq!(civil_from_unix(1_735_689_600), (2025, 1, 1));
        // Leap day.
        assert_eq!(civil_from_unix(1_709_164_800), (2024, 2, 29));
    }

    #[test]
    fn meta_coverage_and_renewal() {
        let now = 1_800_000_000;
        let meta = StoredMeta {
            expiry_unix: now + 400 * 86_400,
            sans: vec!["192.168.1.18".into(), "localhost".into()],
        };
        assert!(meta_covers(&meta, &["192.168.1.18".into()], now));
        assert!(meta_covers(&meta, &["LOCALHOST".into()], now));
        // LAN IP changed -> regenerate.
        assert!(!meta_covers(&meta, &["192.168.1.99".into()], now));
        // Near expiry -> regenerate even if SANs match.
        let soon = StoredMeta {
            expiry_unix: now + 10 * 86_400,
            sans: meta.sans.clone(),
        };
        assert!(!meta_covers(&soon, &["localhost".into()], now));
    }

    #[test]
    fn generate_persist_reuse_regenerate() {
        let dir = std::env::temp_dir().join(format!(
            "zeiger-tls-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let sans = vec!["127.0.0.1".to_string(), "localhost".to_string()];
        ensure_config_in(&dir, &sans).expect("first generate");
        let cert1 = fs::read(dir.join("cert.der")).unwrap();
        assert!(!cert1.is_empty());
        // Same SANs: stored cert is reused byte-for-byte, so the
        // phone's accepted warning stays accepted.
        ensure_config_in(&dir, &sans).expect("reuse");
        assert_eq!(fs::read(dir.join("cert.der")).unwrap(), cert1);
        // New SAN (LAN IP changed): fresh cert.
        let sans2 = vec!["127.0.0.1".to_string(), "192.168.9.9".to_string()];
        ensure_config_in(&dir, &sans2).expect("regenerate");
        assert_ne!(fs::read(dir.join("cert.der")).unwrap(), cert1);
        let _ = fs::remove_dir_all(&dir);
    }
}
