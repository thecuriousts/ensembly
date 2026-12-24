use crate::error::Error;

const PATTERNS: &[&str] = &[
    "/home/",
    "/users/",
    "biomarker",
    "biomarkers",
    "health",
    "bio_ext",
    "hrv",
    "spo2",
    "heart_rate",
    "sleep_stage",
    "session_id",
    "sess-",
    ".ts.net",
    ".local",
    "hostname",
];

pub fn scan_public(text: &str, field: &'static str) -> Result<(), Error> {
    let lower = text.to_ascii_lowercase();
    if PATTERNS.iter().any(|p| lower.contains(p)) {
        return Err(Error::Redaction(field));
    }
    if has_cgnat(&lower) {
        return Err(Error::Redaction(field));
    }
    if has_gps(&lower) {
        return Err(Error::Redaction(field));
    }
    Ok(())
}

fn has_cgnat(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"100.") {
            let before_ok = i == 0 || !bytes[i - 1].is_ascii_digit();
            if before_ok {
                if let Some(end) = ipv4_100_end(bytes, i) {
                    let after_ok = end == bytes.len() || !bytes[end].is_ascii_digit();
                    if after_ok {
                        return true;
                    }
                }
            }
        }
        i += 1;
    }
    false
}

fn ipv4_100_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 4;
    for octet_idx in 0..3 {
        let (value, next) = parse_octet(bytes, i)?;
        if value > 255 {
            return None;
        }
        i = next;
        if octet_idx < 2 {
            if bytes.get(i) != Some(&b'.') {
                return None;
            }
            i += 1;
        }
    }
    Some(i)
}

fn parse_octet(bytes: &[u8], start: usize) -> Option<(u16, usize)> {
    let mut i = start;
    if i >= bytes.len() || !bytes[i].is_ascii_digit() {
        return None;
    }
    if bytes[i] == b'0' {
        return Some((0, i + 1));
    }
    let mut value = 0u16;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        value = value
            .saturating_mul(10)
            .saturating_add(u16::from(bytes[i] - b'0'));
        i += 1;
        if i - start > 3 {
            return None;
        }
    }
    Some((value, i))
}

fn has_gps(lower: &str) -> bool {
    lower.contains("gps") || lower.contains("latitude") || lower.contains("longitude")
}

#[cfg(test)]
mod tests {
    use super::scan_public;

    #[test]
    fn cgnat_requires_four_octet_ipv4() {
        assert!(scan_public("v100.2", "note").is_ok());
        assert!(scan_public("$100.50", "note").is_ok());
        assert!(scan_public("100.1%", "note").is_ok());
        assert!(scan_public("2100.64.0.1", "note").is_ok()); // pre-push-allow
        assert!(scan_public("100.64.0.1000", "note").is_ok()); // pre-push-allow
        assert!(scan_public("100.256.0.1", "note").is_ok()); // pre-push-allow
        assert!(scan_public("100.64.0.1", "note").is_err()); // pre-push-allow
        assert!(scan_public("100.64.0.1:443", "note").is_err()); // pre-push-allow
    }
}
