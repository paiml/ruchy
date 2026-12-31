//! Validated AWS Lambda Runtime API endpoint, request ID, and URI path builders.

use crate::error::AbiError;

/// AWS Lambda Runtime API version prefix.
pub const RUNTIME_API_PREFIX: &str = "/2018-06-01/runtime";

/// Maximum permitted hostname length per RFC 1035.
pub const MAX_HOST_LEN: usize = 253;

/// Maximum permitted AWS Lambda request ID length.
pub const MAX_REQUEST_ID_LEN: usize = 128;

/// Validated `AWS_LAMBDA_RUNTIME_API` endpoint (`host:port` or `[ipv6]:port`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RuntimeEndpoint {
    host: String,
    port: u16,
    is_ipv6: bool,
}

impl RuntimeEndpoint {
    /// Parses and strictly validates an `AWS_LAMBDA_RUNTIME_API` value.
    ///
    /// Accepts `host:port` (IPv4 or DNS hostname) and bracketed IPv6 `[::1]:9001`.
    /// Rejects schemes, paths, query/fragment/userinfo characters, whitespace,
    /// control characters, empty or oversized hosts (`> 253`), and port `0` or `> 65535`.
    pub fn parse(raw: &str) -> Result<Self, AbiError> {
        if raw.is_empty() {
            return Err(AbiError::InvalidEndpoint("endpoint must not be empty"));
        }
        if raw.contains("://") {
            return Err(AbiError::InvalidEndpoint("scheme prefix is not allowed"));
        }
        for b in raw.bytes() {
            if b <= 0x20 || b >= 0x7f {
                return Err(AbiError::InvalidEndpoint(
                    "whitespace, control, or non-ASCII characters are not allowed",
                ));
            }
            if matches!(b, b'/' | b'?' | b'#' | b'@' | b'\\') {
                return Err(AbiError::InvalidEndpoint(
                    "path, query, fragment, or userinfo characters are not allowed",
                ));
            }
        }

        if raw.starts_with('[') {
            parse_ipv6_endpoint(raw)
        } else {
            parse_host_port_endpoint(raw)
        }
    }

    /// Returns the validated host string (without surrounding IPv6 brackets).
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Returns the validated non-zero TCP port.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Returns `true` if the host is a bracketed IPv6 literal.
    #[must_use]
    pub const fn is_ipv6(&self) -> bool {
        self.is_ipv6
    }

    /// Formats the canonical HTTP/1.1 `Host` header value (`host:port` or `[ipv6]:port`).
    #[must_use]
    pub fn host_header(&self) -> String {
        if self.is_ipv6 {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

fn parse_port(port_str: &str) -> Result<u16, AbiError> {
    if port_str.is_empty() || port_str.len() > 5 || !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err(AbiError::InvalidEndpoint("port must be 1..=65535"));
    }
    let port: u16 = port_str
        .parse()
        .map_err(|_| AbiError::InvalidEndpoint("port exceeds 65535"))?;
    if port == 0 {
        return Err(AbiError::InvalidEndpoint("port must be non-zero"));
    }
    Ok(port)
}

fn parse_ipv6_endpoint(raw: &str) -> Result<RuntimeEndpoint, AbiError> {
    let Some((bracketed, port_str)) = raw.split_once("]:") else {
        return Err(AbiError::InvalidEndpoint(
            "bracketed IPv6 endpoint must have form `[addr]:port`",
        ));
    };
    let host = &bracketed[1..];
    if host.is_empty() || host.len() > MAX_HOST_LEN {
        return Err(AbiError::InvalidEndpoint("IPv6 host length out of range"));
    }
    if !host.contains(':')
        || !host
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
    {
        return Err(AbiError::InvalidEndpoint("invalid IPv6 literal"));
    }
    let port = parse_port(port_str)?;
    Ok(RuntimeEndpoint {
        host: host.to_string(),
        port,
        is_ipv6: true,
    })
}

fn parse_host_port_endpoint(raw: &str) -> Result<RuntimeEndpoint, AbiError> {
    let Some((host, port_str)) = raw.rsplit_once(':') else {
        return Err(AbiError::InvalidEndpoint("missing `:port` separator"));
    };
    if host.is_empty() || host.len() > MAX_HOST_LEN {
        return Err(AbiError::InvalidEndpoint("host length must be 1..=253"));
    }
    if host.contains(':') || host.contains('[') || host.contains(']') {
        return Err(AbiError::InvalidEndpoint(
            "unbracketed IPv6 or stray brackets are not allowed",
        ));
    }
    if host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return Err(AbiError::InvalidEndpoint("invalid hostname label dots"));
    }
    if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    {
        return Err(AbiError::InvalidEndpoint("invalid character in host"));
    }
    let port = parse_port(port_str)?;
    Ok(RuntimeEndpoint {
        host: host.to_string(),
        port,
        is_ipv6: false,
    })
}

/// Validated AWS Lambda invocation request ID (`1..=128` ASCII `[A-Za-z0-9._:-]`, no `..`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RequestId(String);

impl RequestId {
    /// Parses and validates an AWS Lambda request ID.
    pub fn parse(raw: &str) -> Result<Self, AbiError> {
        if raw.is_empty() || raw.len() > MAX_REQUEST_ID_LEN {
            return Err(AbiError::InvalidRequestId(
                "request id length must be 1..=128",
            ));
        }
        if raw.contains("..") {
            return Err(AbiError::InvalidRequestId(
                "path traversal sequence `..` is not allowed",
            ));
        }
        if !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
        {
            return Err(AbiError::InvalidRequestId(
                "request id must contain only ASCII [A-Za-z0-9._:-]",
            ));
        }
        Ok(Self(raw.to_string()))
    }

    /// Returns the validated request ID string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Returns the deterministic URI path for polling the next invocation.
#[must_use]
pub const fn next_invocation_path() -> &'static str {
    "/2018-06-01/runtime/invocation/next"
}

/// Returns the deterministic URI path for posting an invocation response.
#[must_use]
pub fn response_path(request_id: &RequestId) -> String {
    format!(
        "{RUNTIME_API_PREFIX}/invocation/{}/response",
        request_id.as_str()
    )
}

/// Returns the deterministic URI path for posting an invocation error.
#[must_use]
pub fn invocation_error_path(request_id: &RequestId) -> String {
    format!(
        "{RUNTIME_API_PREFIX}/invocation/{}/error",
        request_id.as_str()
    )
}

/// Returns the deterministic URI path for posting a runtime initialization error.
#[must_use]
pub const fn init_error_path() -> &'static str {
    "/2018-06-01/runtime/init/error"
}
