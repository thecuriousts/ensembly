use crate::refusal::Refusal;

/// An endpoint on this machine only: `localhost`, `127.0.0.1` or `[::1]`.
///
/// Parsed against a strict grammar rather than a general URL parser, so userinfo,
/// lookalike hosts, short or decimal IPv4 forms, queries and fragments cannot slip
/// through. Cross-host services are reached through a port forward whose local end
/// is the only thing stored here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    host: &'static str,
    port: u16,
    secure: bool,
    path: String,
}

impl Endpoint {
    /// Parse and check an endpoint.
    ///
    /// # Errors
    ///
    /// Returns [`Refusal::NotLocal`] unless the text is exactly `http` or `https`,
    /// then one of the three local hosts, a port, and an optional plain path; and
    /// [`Refusal::Endpoint`] for another scheme or a missing, zero or oversized port.
    pub fn parse(url: &str) -> Result<Self, Refusal> {
        let not_local = || Refusal::NotLocal {
            url: url.to_owned(),
        };
        let bad = |why| Refusal::Endpoint {
            url: url.to_owned(),
            why,
        };

        let (scheme, rest) = url.split_once("://").ok_or_else(not_local)?;
        if !["http", "https"]
            .iter()
            .any(|s| scheme.eq_ignore_ascii_case(s))
        {
            return Err(bad("scheme must be http or https"));
        }
        let (authority, path) = rest.find('/').map_or((rest, ""), |i| rest.split_at(i));
        if !path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._~/-".contains(c))
        {
            return Err(not_local());
        }

        let (host, port) = match authority.strip_prefix('[') {
            Some(inner) => {
                let (addr, after) = inner.split_once(']').ok_or_else(not_local)?;
                if !after.is_empty() && !after.starts_with(':') {
                    return Err(not_local());
                }
                (
                    format!("[{}]", addr.to_ascii_lowercase()),
                    after.strip_prefix(':'),
                )
            }
            None => match authority.rsplit_once(':') {
                Some((host, port)) => (host.to_ascii_lowercase(), Some(port)),
                None => (authority.to_ascii_lowercase(), None),
            },
        };
        let host = match host.as_str() {
            "localhost" => "localhost",
            "127.0.0.1" => "127.0.0.1",
            "[::1]" => "::1",
            _ => return Err(not_local()),
        };
        let port = port.ok_or_else(|| bad("a port is required"))?;
        if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
            return Err(not_local());
        }
        let port = port
            .parse::<u16>()
            .ok()
            .filter(|p| *p != 0)
            .ok_or_else(|| bad("port must be 1 to 65535"))?;
        Ok(Self {
            host,
            port,
            secure: scheme.eq_ignore_ascii_case("https"),
            path: path.to_owned(),
        })
    }

    /// `localhost`, `127.0.0.1` or `::1`.
    #[must_use]
    pub fn host(&self) -> &str {
        self.host
    }

    /// The port.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The base path, such as `/v1`, or empty.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Whether the scheme is https. The client speaks plain http on loopback only.
    #[must_use]
    pub fn is_https(&self) -> bool {
        self.secure
    }
}
