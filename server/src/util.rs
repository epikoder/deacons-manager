use rand::Rng;
use regex::Regex;
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

pub fn sha256_hex(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

/// A random token of `len` URL-safe characters.
pub fn random_token(len: usize) -> String {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut rng = rand::rng();
    (0..len).map(|_| CHARS[rng.random_range(0..CHARS.len())] as char).collect()
}

/// A password people can read off a screen: no 0/O, 1/l/I.
pub fn random_password(len: usize) -> String {
    const CHARS: &[u8] = b"abcdefghjkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut rng = rand::rng();
    (0..len).map(|_| CHARS[rng.random_range(0..CHARS.len())] as char).collect()
}

static NON_DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\D+").unwrap());

/// 0803 123 4567, +234 803 123 4567 and 2348031234567 all become 08031234567.
pub fn normalize_phone(input: &str) -> Option<String> {
    let mut d = NON_DIGITS.replace_all(input, "").to_string();
    if d.starts_with("00234") && d.len() == 15 {
        d = format!("0{}", &d[5..]);
    } else if d.starts_with("234") && d.len() == 13 {
        d = format!("0{}", &d[3..]);
    } else if d.len() == 10 && !d.starts_with('0') {
        d = format!("0{d}");
    }
    let b = d.as_bytes();
    if b.len() == 11 && b[0] == b'0' && matches!(b[1], b'7' | b'8' | b'9') {
        Some(d)
    } else {
        None
    }
}

static EMAIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[^@\s]+@[^@\s]+\.[^@\s]+$").unwrap());

pub fn valid_email(e: &str) -> bool {
    EMAIL.is_match(e)
}

/// Hashes a password for storage (bcrypt, cost 10).
pub fn hash_password(p: &str) -> anyhow::Result<String> {
    Ok(bcrypt::hash(p, 10)?)
}

pub fn check_password(p: &str, hash: &str) -> bool {
    bcrypt::verify(p, hash).unwrap_or(false)
}

/// What a password has to satisfy to be set by anyone.
pub fn check_password_rule(p: &str) -> Result<(), String> {
    if p.chars().count() < 8 {
        return Err("a password needs at least 8 characters".into());
    }
    if p.len() > 200 {
        return Err("that password is too long".into());
    }
    Ok(())
}

/// A page number and size from query values, bounded.
/// Who is calling, for rate limits: the first `X-Forwarded-For` address (the proxy sets it),
/// else the connection's own address without its port.
pub fn client_ip(req: &salvo::Request) -> String {
    if let Some(ip) = req.headers().get("x-forwarded-for").and_then(|v| v.to_str().ok()).and_then(|v| v.split(',').next()).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        return ip.to_string();
    }
    let a = req.remote_addr();
    a.as_ipv4().map(|s| s.ip().to_string()).or_else(|| a.as_ipv6().map(|s| s.ip().to_string())).unwrap_or_else(|| "unknown".into())
}

pub fn paging(page: Option<i64>, per_page: Option<i64>) -> (i64, i64, i64) {
    let per = per_page.unwrap_or(25).clamp(1, 200);
    let page = page.unwrap_or(1).max(1);
    (page, per, (page - 1) * per)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones() {
        for (i, want) in [
            ("08031234567", "08031234567"),
            ("0803 123 4567", "08031234567"),
            ("+234 803 123 4567", "08031234567"),
            ("2348031234567", "08031234567"),
            ("8031234567", "08031234567"),
            ("00234 803 123 4567", "08031234567"),
        ] {
            assert_eq!(normalize_phone(i).as_deref(), Some(want), "{i}");
        }
        for bad in ["", "123", "06031234567", "080312345", "abc"] {
            assert_eq!(normalize_phone(bad), None, "{bad}");
        }
    }

    #[test]
    fn passwords() {
        let h = hash_password("correct horse").unwrap();
        assert!(check_password("correct horse", &h));
        assert!(!check_password("wrong", &h));
        assert!(check_password_rule("short").is_err());
        assert!(check_password_rule("long enough").is_ok());
        assert_eq!(random_password(12).len(), 12);
    }
}
