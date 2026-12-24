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
    while i + 4 < bytes.len() {
        if bytes[i..].starts_with(b"100.") {
            let rest = &lower[i + 4..];
            if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn has_gps(lower: &str) -> bool {
    lower.contains("gps") || lower.contains("latitude") || lower.contains("longitude")
}
