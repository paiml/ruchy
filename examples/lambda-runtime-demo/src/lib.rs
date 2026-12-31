//! Standalone zero-dependency AWS Lambda custom runtime wire-protocol demo (`#133`).
//!
//! Provides:
//! - [`RuntimePhase`]: strict lifecycle state machine (`Uninit`, `Ready`,
//!   `Invoking`, `Responding`, `Erroring`, `Fatal`).
//! - [`parse_http_response`] / [`format_http_request`]: strict HTTP/1.1 wire
//!   parser and formatter with UTF-8 char-boundary safety, pre-allocation
//!   bounds checks, and header injection defenses.
//! - [`RequestId`]: strict request-ID validator for runtime API paths.
//! - [`format_error_payload`]: RFC 8259 JSON error serializer with C0/DEL/C1/LS/PS/Bidi
//!   escaping and incremental [`MAX_PAYLOAD_BYTES`] enforcement.
//! - [`MockRuntimeEndpoint`] and [`LambdaRuntime`]: deterministic in-memory
//!   runtime driver for end-to-end verification.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::collections::VecDeque;
use std::fmt;

/// Maximum permitted HTTP/1.1 header section size in bytes (excluding `\r\n\r\n`).
pub const MAX_HEADER_BYTES: usize = 16 * 1024;

/// Maximum permitted number of HTTP/1.1 headers in a single message.
pub const MAX_HEADER_COUNT: usize = 64;

/// Maximum permitted HTTP/1.1 body size in bytes.
///
/// Checked against declared `Content-Length` before any body buffer allocation.
pub const MAX_BODY_BYTES: usize = 64 * 1024;

/// Maximum permitted size in bytes of a serialized RFC 8259 error payload.
///
/// Enforced incrementally while escaping so memory never exceeds this bound.
pub const MAX_PAYLOAD_BYTES: usize = 4 * 1024;

/// Maximum permitted length in bytes of a Lambda request identifier.
pub const MAX_REQUEST_ID_LEN: usize = 256;

/// AWS Lambda Runtime API version prefix.
pub const RUNTIME_API_PREFIX: &str = "/2018-06-01/runtime";

/// Lifecycle phases of an AWS Lambda custom runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimePhase {
    /// Initial bootstrap phase before runtime initialization completes.
    Uninit,
    /// Initialized and ready to poll for the next invocation.
    Ready,
    /// Currently processing an active invocation fetched from `/invocation/next`.
    Invoking,
    /// Sending a successful invocation response to `/invocation/{id}/response`.
    Responding,
    /// Sending an invocation error to `/invocation/{id}/error`.
    Erroring,
    /// Terminal unrecoverable state (e.g., after `fail_init()` or fatal wire fault).
    Fatal,
}

impl RuntimePhase {
    /// Returns the canonical lowercase label for this lifecycle phase.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Uninit => "uninit",
            Self::Ready => "ready",
            Self::Invoking => "invoking",
            Self::Responding => "responding",
            Self::Erroring => "erroring",
            Self::Fatal => "fatal",
        }
    }

    /// Returns `true` if transitioning directly from `self` to `next` is legal.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Uninit, Self::Ready | Self::Fatal)
                | (Self::Ready, Self::Invoking | Self::Fatal)
                | (
                    Self::Invoking,
                    Self::Responding | Self::Erroring | Self::Fatal
                )
                | (Self::Responding | Self::Erroring, Self::Ready | Self::Fatal)
        )
    }

    /// Attempts a strict state transition from `self` to `next`.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::InvalidPhaseTransition`] if the transition is
    /// not permitted by the lifecycle state machine.
    pub const fn transition_to(self, next: Self) -> Result<Self, RuntimeError> {
        if self.can_transition_to(next) {
            Ok(next)
        } else {
            Err(RuntimeError::InvalidPhaseTransition {
                from: self,
                to: next,
            })
        }
    }
}

impl fmt::Display for RuntimePhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Errors produced by the Lambda runtime state machine, wire codec, or validators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeError {
    /// An illegal lifecycle phase transition was attempted.
    InvalidPhaseTransition {
        /// Current lifecycle phase.
        from: RuntimePhase,
        /// Attempted target lifecycle phase.
        to: RuntimePhase,
    },
    /// `fail_init()` was called outside [`RuntimePhase::Uninit`].
    InitErrorNotAllowedInPhase(RuntimePhase),
    /// A request identifier failed strict validation.
    InvalidRequestId(String),
    /// `Lambda-Runtime-Deadline-Ms` was missing, non-numeric, or zero.
    InvalidDeadline(String),
    /// A host, method, or request target failed validation.
    InvalidRequestMetadata(String),
    /// An HTTP header name or value failed strict validation.
    InvalidHeader(String),
    /// HTTP/1.1 framing, status line, or body length validation failed.
    InvalidHttpFraming(String),
    /// HTTP body exceeded [`MAX_BODY_BYTES`] before allocation.
    BodyTooLarge {
        /// Declared or provided body size in bytes.
        size: usize,
        /// Maximum permitted body size in bytes.
        limit: usize,
    },
    /// JSON error payload exceeded [`MAX_PAYLOAD_BYTES`] during incremental escaping.
    PayloadTooLarge {
        /// Maximum permitted payload size in bytes.
        limit: usize,
    },
    /// Endpoint returned an unexpected HTTP status code.
    UnexpectedStatus {
        /// Expected HTTP status code.
        expected: u16,
        /// Observed HTTP status code.
        actual: u16,
    },
    /// Required runtime response header was absent.
    MissingRequiredHeader(&'static str),
    /// Mock endpoint had no scripted response queued for a request.
    NoQueuedResponse,
    /// Provided request ID did not match the currently active invocation.
    RequestIdMismatch {
        /// Active invocation's request ID.
        expected: String,
        /// Supplied request ID.
        actual: String,
    },
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPhaseTransition { from, to } => {
                write!(f, "illegal phase transition: {from} -> {to}")
            }
            Self::InitErrorNotAllowedInPhase(phase) => {
                write!(f, "fail_init() is only allowed in uninit, not {phase}")
            }
            Self::InvalidRequestId(msg) => write!(f, "invalid request id: {msg}"),
            Self::InvalidDeadline(msg) => write!(f, "invalid deadline_ms: {msg}"),
            Self::InvalidRequestMetadata(msg) => write!(f, "invalid request metadata: {msg}"),
            Self::InvalidHeader(msg) => write!(f, "invalid header: {msg}"),
            Self::InvalidHttpFraming(msg) => write!(f, "invalid HTTP/1.1 framing: {msg}"),
            Self::BodyTooLarge { size, limit } => {
                write!(f, "HTTP body size {size} exceeds limit {limit}")
            }
            Self::PayloadTooLarge { limit } => {
                write!(f, "JSON error payload exceeds limit {limit}")
            }
            Self::UnexpectedStatus { expected, actual } => {
                write!(
                    f,
                    "unexpected HTTP status: expected {expected}, got {actual}"
                )
            }
            Self::MissingRequiredHeader(name) => {
                write!(f, "missing required header: {name}")
            }
            Self::NoQueuedResponse => write!(f, "mock runtime endpoint has no queued response"),
            Self::RequestIdMismatch { expected, actual } => {
                write!(
                    f,
                    "request id mismatch: active invocation is {expected}, got {actual}"
                )
            }
        }
    }
}

impl std::error::Error for RuntimeError {}

/// Validated AWS Lambda request identifier safe for URL path interpolation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestId(String);

/// Validates a single byte inside a Lambda request identifier.
fn validate_request_id_byte(b: u8) -> Result<(), RuntimeError> {
    if !b.is_ascii() {
        return Err(RuntimeError::InvalidRequestId(
            "non-ASCII bytes are forbidden".into(),
        ));
    }
    if b <= 0x20 || b == 0x7F {
        return Err(RuntimeError::InvalidRequestId(
            "whitespace and control characters are forbidden".into(),
        ));
    }
    if matches!(b, b'/' | b'\\' | b'?' | b'#' | b'%') {
        return Err(RuntimeError::InvalidRequestId(format!(
            "forbidden character '{}'",
            b as char
        )));
    }
    Ok(())
}

impl RequestId {
    /// Parses and validates a raw request identifier.
    ///
    /// Rejects empty strings, strings exceeding [`MAX_REQUEST_ID_LEN`], `.`,
    /// `..`, `/`, `\`, `?`, `#`, `%`, whitespace, control characters, and
    /// non-ASCII bytes.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::InvalidRequestId`] if any validation rule fails.
    pub fn parse(raw: &str) -> Result<Self, RuntimeError> {
        if raw.is_empty() {
            return Err(RuntimeError::InvalidRequestId("must not be empty".into()));
        }
        if raw.len() > MAX_REQUEST_ID_LEN {
            return Err(RuntimeError::InvalidRequestId(format!(
                "length {} exceeds limit {}",
                raw.len(),
                MAX_REQUEST_ID_LEN
            )));
        }
        if raw == "." || raw == ".." {
            return Err(RuntimeError::InvalidRequestId(
                "dot path segments are forbidden".into(),
            ));
        }
        for b in raw.bytes() {
            validate_request_id_byte(b)?;
        }
        Ok(Self(raw.to_owned()))
    }

    /// Returns the validated request identifier as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RequestId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Returns `true` if `b` is a valid RFC 7230 HTTP token character (`tchar`).
const fn is_http_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

/// Returns `true` if `ch` is a Unicode bidirectional control character.
const fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// Validates an HTTP header name against strict RFC 7230 `tchar` rules.
///
/// # Errors
///
/// Returns [`RuntimeError::InvalidHeader`] if the name is empty or contains
/// any non-`tchar` byte (including whitespace, colons, CRLF, or non-ASCII).
pub fn validate_header_name(name: &str) -> Result<(), RuntimeError> {
    if name.is_empty() {
        return Err(RuntimeError::InvalidHeader(
            "header name must not be empty".into(),
        ));
    }
    if !name.bytes().all(is_http_tchar) {
        return Err(RuntimeError::InvalidHeader(format!(
            "header name contains forbidden byte: {name:?}"
        )));
    }
    Ok(())
}

/// Validates a single byte inside an HTTP header value.
fn validate_header_value_byte(b: u8) -> Result<(), RuntimeError> {
    if b == b'\r' || b == b'\n' {
        return Err(RuntimeError::InvalidHeader(
            "CRLF injection forbidden in header value".into(),
        ));
    }
    if b < 0x20 || b == 0x7F {
        return Err(RuntimeError::InvalidHeader(format!(
            "C0/DEL control byte 0x{b:02x} forbidden in header value"
        )));
    }
    if !b.is_ascii() {
        return Err(RuntimeError::InvalidHeader(
            "non-ASCII/C1/Bidi byte forbidden in header value".into(),
        ));
    }
    Ok(())
}

/// Validates an HTTP header value against strict printable-ASCII rules.
///
/// Rejects C0 (`0x00..=0x1F`, including CR/LF/NUL/TAB), DEL (`0x7F`), C1
/// (`U+0080..=U+009F`), Unicode Bidi controls, and all other non-ASCII bytes.
///
/// # Errors
///
/// Returns [`RuntimeError::InvalidHeader`] if any forbidden byte or character
/// is present.
pub fn validate_header_value(value: &str) -> Result<(), RuntimeError> {
    for b in value.bytes() {
        validate_header_value_byte(b)?;
    }
    if value.chars().any(is_bidi_control) {
        return Err(RuntimeError::InvalidHeader(
            "Bidi control character forbidden in header value".into(),
        ));
    }
    Ok(())
}

/// Safely extracts an ASCII prefix of length `n` from `s`.
///
/// Checks that `n <= s.len()` and that all bytes in `s.as_bytes()[..n]` are
/// strictly ASCII before performing the `&s[..n]` slice, guaranteeing UTF-8
/// char-boundary safety.
///
/// # Errors
///
/// Returns [`RuntimeError::InvalidHttpFraming`] if `n` is out of bounds or
/// any byte in the prefix is non-ASCII.
pub fn ascii_prefix(s: &str, n: usize) -> Result<&str, RuntimeError> {
    let bytes = s.as_bytes();
    if n > bytes.len() {
        return Err(RuntimeError::InvalidHttpFraming(
            "prefix length exceeds input length".into(),
        ));
    }
    if !bytes[..n].is_ascii() {
        return Err(RuntimeError::InvalidHttpFraming(
            "non-ASCII byte in protocol prefix".into(),
        ));
    }
    Ok(&s[..n])
}

/// Parses a strictly positive base-10 ASCII `u64` deadline in milliseconds.
///
/// # Errors
///
/// Returns [`RuntimeError::InvalidDeadline`] if the value is empty, contains
/// non-digit characters, overflows `u64`, or equals `0`.
pub fn parse_deadline_ms(raw: &str) -> Result<u64, RuntimeError> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RuntimeError::InvalidDeadline(
            "must be non-empty ASCII digits".into(),
        ));
    }
    let val = raw
        .parse::<u64>()
        .map_err(|_| RuntimeError::InvalidDeadline("integer overflow".into()))?;
    if val == 0 {
        return Err(RuntimeError::InvalidDeadline(
            "deadline_ms must be > 0".into(),
        ));
    }
    Ok(val)
}

/// A validated HTTP/1.1 header name-value pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpHeader {
    /// Header field name.
    pub name: String,
    /// Header field value.
    pub value: String,
}

impl HttpHeader {
    /// Creates a new validated [`HttpHeader`].
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::InvalidHeader`] if `name` or `value` is invalid.
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Result<Self, RuntimeError> {
        let name = name.into();
        let value = value.into();
        validate_header_name(&name)?;
        validate_header_value(&value)?;
        Ok(Self { name, value })
    }
}

/// An outbound HTTP/1.1 request to the Lambda Runtime API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    /// HTTP method (`GET` or `POST`).
    pub method: String,
    /// Origin-form request target starting with `/`.
    pub path: String,
    /// `Host` header value (e.g. `127.0.0.1:9001`).
    pub host: String,
    /// Additional validated headers.
    pub headers: Vec<HttpHeader>,
    /// Request body bytes.
    pub body: Vec<u8>,
}

/// A parsed inbound HTTP/1.1 response from the Lambda Runtime API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// Numeric HTTP status code (`200..=599`, excluding `204` and `304`).
    pub status: u16,
    /// ASCII reason phrase from the status line.
    pub reason: String,
    /// Validated response headers.
    pub headers: Vec<HttpHeader>,
    /// Response body bytes (guaranteed `body.len() <= MAX_BODY_BYTES`).
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// Looks up the first header matching `name` (ASCII case-insensitive).
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(name))
            .map(|h| h.value.as_str())
    }

    /// Looks up a singleton header matching `name` (ASCII case-insensitive),
    /// rejecting duplicate occurrences.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::InvalidHeader`] if multiple headers match `name`.
    pub fn single_header(&self, name: &str) -> Result<Option<&str>, RuntimeError> {
        let mut found: Option<&str> = None;
        for h in &self.headers {
            if h.name.eq_ignore_ascii_case(name) {
                if found.is_some() {
                    return Err(RuntimeError::InvalidHeader(format!(
                        "duplicate singleton header: {name}"
                    )));
                }
                found = Some(h.value.as_str());
            }
        }
        Ok(found)
    }
}

/// Validates a non-zero numeric TCP port (`1..=65535`).
fn validate_port(port: &str) -> Result<(), RuntimeError> {
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RuntimeError::InvalidRequestMetadata(
            "host port must be ASCII digits".into(),
        ));
    }
    let val = port
        .parse::<u16>()
        .map_err(|_| RuntimeError::InvalidRequestMetadata("host port out of u16 range".into()))?;
    if val == 0 {
        return Err(RuntimeError::InvalidRequestMetadata(
            "host port must be > 0".into(),
        ));
    }
    Ok(())
}

/// Validates a non-IPv6 hostname or IPv4 address label sequence.
fn validate_reg_name(name: &str) -> Result<(), RuntimeError> {
    if name.is_empty() {
        return Err(RuntimeError::InvalidRequestMetadata(
            "host name must not be empty".into(),
        ));
    }
    for label in name.split('.') {
        if label.is_empty()
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(RuntimeError::InvalidRequestMetadata(
                "invalid hostname label".into(),
            ));
        }
    }
    Ok(())
}

/// Validates a bracketed IPv6 literal host with optional `:port` (after leading `[`).
fn validate_ipv6_host(rest: &str) -> Result<(), RuntimeError> {
    let Some((addr, after)) = rest.split_once(']') else {
        return Err(RuntimeError::InvalidRequestMetadata(
            "unclosed IPv6 host bracket".into(),
        ));
    };
    if addr.parse::<std::net::Ipv6Addr>().is_err() {
        return Err(RuntimeError::InvalidRequestMetadata(
            "invalid IPv6 literal in host".into(),
        ));
    }
    if after.is_empty() {
        return Ok(());
    }
    let Some(port) = after.strip_prefix(':') else {
        return Err(RuntimeError::InvalidRequestMetadata(
            "unexpected characters after IPv6 host bracket".into(),
        ));
    };
    validate_port(port)
}

/// Validates a host header value against strict RFC 3986 `host[:port]` syntax.
fn validate_host(host: &str) -> Result<(), RuntimeError> {
    if host.is_empty() || !host.is_ascii() {
        return Err(RuntimeError::InvalidRequestMetadata(
            "host must be non-empty ASCII".into(),
        ));
    }
    if let Some(rest) = host.strip_prefix('[') {
        return validate_ipv6_host(rest);
    }
    if host.contains('[') || host.contains(']') {
        return Err(RuntimeError::InvalidRequestMetadata(
            "unexpected bracket in host".into(),
        ));
    }
    if let Some((name, port)) = host.split_once(':') {
        if port.contains(':') {
            return Err(RuntimeError::InvalidRequestMetadata(
                "multiple colons outside IPv6 brackets".into(),
            ));
        }
        validate_reg_name(name)?;
        validate_port(port)
    } else {
        validate_reg_name(host)
    }
}

/// Validates an origin-form HTTP request target.
fn validate_request_path(path: &str) -> Result<(), RuntimeError> {
    if !path.starts_with('/') || path.contains("//") {
        return Err(RuntimeError::InvalidRequestMetadata(
            "request path must start with '/' and not contain '//'".into(),
        ));
    }
    for b in path.bytes() {
        if !b.is_ascii() || b <= 0x20 || b == 0x7F || matches!(b, b'\\' | b'%' | b'?' | b'#') {
            return Err(RuntimeError::InvalidRequestMetadata(
                "request path contains forbidden byte".into(),
            ));
        }
    }
    if path.split('/').any(|seg| seg == "." || seg == "..") {
        return Err(RuntimeError::InvalidRequestMetadata(
            "request path must not contain '.' or '..' segments".into(),
        ));
    }
    Ok(())
}

/// Validates custom headers and computes the exact serialized header byte length
/// (excluding the final `\r\n\r\n`) BEFORE allocating the outbound wire buffer.
fn validate_and_measure_request_headers(
    req: &HttpRequest,
    cl_len: usize,
) -> Result<usize, RuntimeError> {
    let mut total: usize = 0;
    let mut add = |n: usize| -> Result<(), RuntimeError> {
        total = total.checked_add(n).ok_or_else(|| {
            RuntimeError::InvalidHttpFraming(format!(
                "formatted header section exceeds limit {MAX_HEADER_BYTES}"
            ))
        })?;
        if total > MAX_HEADER_BYTES {
            return Err(RuntimeError::InvalidHttpFraming(format!(
                "formatted header section exceeds limit {MAX_HEADER_BYTES}"
            )));
        }
        Ok(())
    };

    // "<METHOD> <PATH> HTTP/1.1\r\n"
    add(req.method.len())?;
    add(1)?;
    add(req.path.len())?;
    add(11)?;
    // "Host: <HOST>\r\n"
    add(6)?;
    add(req.host.len())?;
    add(2)?;

    for h in &req.headers {
        validate_header_name(&h.name)?;
        validate_header_value(&h.value)?;
        if h.name.eq_ignore_ascii_case("host")
            || h.name.eq_ignore_ascii_case("content-length")
            || h.name.eq_ignore_ascii_case("transfer-encoding")
        {
            return Err(RuntimeError::InvalidHeader(format!(
                "managed or forbidden request header: {}",
                h.name
            )));
        }
        add(h.name.len())?;
        add(2)?;
        add(h.value.len())?;
        add(2)?;
    }

    // "Content-Length: <CL>" (terminator "\r\n\r\n" excluded from header limit)
    add(16)?;
    add(cl_len)?;
    Ok(total)
}

/// Formats a validated [`HttpRequest`] into strict HTTP/1.1 wire bytes.
///
/// Enforces [`MAX_BODY_BYTES`] and [`MAX_HEADER_BYTES`] before allocating the
/// wire buffer.
///
/// # Errors
///
/// Returns an error if method, path, host, headers, or body bounds are invalid.
pub fn format_http_request(req: &HttpRequest) -> Result<Vec<u8>, RuntimeError> {
    if req.method != "GET" && req.method != "POST" {
        return Err(RuntimeError::InvalidRequestMetadata(format!(
            "unsupported HTTP method: {}",
            req.method
        )));
    }
    validate_request_path(&req.path)?;
    validate_host(&req.host)?;
    if req.body.len() > MAX_BODY_BYTES {
        return Err(RuntimeError::BodyTooLarge {
            size: req.body.len(),
            limit: MAX_BODY_BYTES,
        });
    }
    let total_headers = req.headers.len().saturating_add(2);
    if total_headers > MAX_HEADER_COUNT {
        return Err(RuntimeError::InvalidHeader(format!(
            "total header count {total_headers} exceeds limit {MAX_HEADER_COUNT}"
        )));
    }

    let cl = req.body.len().to_string();
    let header_len = validate_and_measure_request_headers(req, cl.len())?;
    let total_cap = header_len + 4 + req.body.len();

    let mut wire = Vec::with_capacity(total_cap);
    wire.extend_from_slice(req.method.as_bytes());
    wire.push(b' ');
    wire.extend_from_slice(req.path.as_bytes());
    wire.extend_from_slice(b" HTTP/1.1\r\n");

    wire.extend_from_slice(b"Host: ");
    wire.extend_from_slice(req.host.as_bytes());
    wire.extend_from_slice(b"\r\n");

    for h in &req.headers {
        wire.extend_from_slice(h.name.as_bytes());
        wire.extend_from_slice(b": ");
        wire.extend_from_slice(h.value.as_bytes());
        wire.extend_from_slice(b"\r\n");
    }

    wire.extend_from_slice(b"Content-Length: ");
    wire.extend_from_slice(cl.as_bytes());
    wire.extend_from_slice(b"\r\n\r\n");
    wire.extend_from_slice(&req.body);
    Ok(wire)
}

/// Finds the byte index of the `\r\n\r\n` header terminator within `MAX_HEADER_BYTES`.
fn find_header_end(wire: &[u8]) -> Result<usize, RuntimeError> {
    let search_limit = wire.len().min(MAX_HEADER_BYTES + 4);
    let window = &wire[..search_limit];
    for i in 0..window.len().saturating_sub(3) {
        if &window[i..i + 4] == b"\r\n\r\n" {
            if i > MAX_HEADER_BYTES {
                return Err(RuntimeError::InvalidHttpFraming(format!(
                    "header section exceeds limit {MAX_HEADER_BYTES}"
                )));
            }
            return Ok(i);
        }
    }
    if wire.len() > MAX_HEADER_BYTES {
        Err(RuntimeError::InvalidHttpFraming(format!(
            "header section exceeds limit {MAX_HEADER_BYTES}"
        )))
    } else {
        Err(RuntimeError::InvalidHttpFraming(
            "missing CRLFCRLF header terminator".into(),
        ))
    }
}

/// Parses and validates an HTTP/1.1 response status line.
fn parse_status_line(status_line: &str) -> Result<(u16, String), RuntimeError> {
    if status_line.contains('\r') || status_line.contains('\n') {
        return Err(RuntimeError::InvalidHttpFraming(
            "bare CR or LF in status line".into(),
        ));
    }
    if status_line.len() < 13 {
        return Err(RuntimeError::InvalidHttpFraming(
            "truncated HTTP/1.1 status line".into(),
        ));
    }
    if ascii_prefix(status_line, 9)? != "HTTP/1.1 " {
        return Err(RuntimeError::InvalidHttpFraming(
            "expected HTTP/1.1 status prefix".into(),
        ));
    }
    let status_prefix = ascii_prefix(status_line, 13)?;
    let code_str = &status_prefix[9..12];
    if !code_str.bytes().all(|b| b.is_ascii_digit()) || status_prefix.as_bytes()[12] != b' ' {
        return Err(RuntimeError::InvalidHttpFraming(
            "malformed HTTP status code".into(),
        ));
    }
    let status: u16 = code_str
        .parse()
        .map_err(|_| RuntimeError::InvalidHttpFraming("invalid status code".into()))?;
    if !(100..=599).contains(&status) {
        return Err(RuntimeError::InvalidHttpFraming(format!(
            "status code out of range: {status}"
        )));
    }
    if (100..=199).contains(&status) || status == 204 || status == 304 {
        return Err(RuntimeError::InvalidHttpFraming(format!(
            "disallowed HTTP status code for strict Content-Length framing: {status}"
        )));
    }
    let reason = &status_line[13..];
    validate_header_value(reason)
        .map_err(|_| RuntimeError::InvalidHttpFraming("invalid reason phrase".into()))?;
    Ok((status, reason.to_owned()))
}

/// Parses and bounds-checks a `Content-Length` header value before body allocation.
fn parse_content_length(value: &str) -> Result<usize, RuntimeError> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RuntimeError::InvalidHttpFraming(
            "Content-Length must be ASCII digits".into(),
        ));
    }
    let parsed_len = value
        .parse::<usize>()
        .map_err(|_| RuntimeError::InvalidHttpFraming("Content-Length integer overflow".into()))?;
    if parsed_len > MAX_BODY_BYTES {
        return Err(RuntimeError::BodyTooLarge {
            size: parsed_len,
            limit: MAX_BODY_BYTES,
        });
    }
    Ok(parsed_len)
}

/// Parses and validates a single HTTP/1.1 header line.
fn parse_header_line(line: &str) -> Result<HttpHeader, RuntimeError> {
    if line.contains('\r') || line.contains('\n') {
        return Err(RuntimeError::InvalidHttpFraming(
            "bare CR or LF in header line".into(),
        ));
    }
    if line.is_empty() {
        return Err(RuntimeError::InvalidHttpFraming(
            "unexpected empty header line".into(),
        ));
    }
    if line.starts_with(' ') || line.starts_with('\t') {
        return Err(RuntimeError::InvalidHttpFraming(
            "obsolete line folding (obs-fold) is forbidden".into(),
        ));
    }
    let colon = line.find(':').ok_or_else(|| {
        RuntimeError::InvalidHttpFraming("header line missing ':' separator".into())
    })?;
    let name = ascii_prefix(line, colon)?;
    let value = line[colon + 1..].trim_matches(' ');
    validate_header_name(name)?;
    validate_header_value(value)?;
    Ok(HttpHeader {
        name: name.to_owned(),
        value: value.to_owned(),
    })
}

/// Parses all response header lines and extracts the single required `Content-Length`.
fn parse_response_headers<'a>(
    lines: impl Iterator<Item = &'a str>,
) -> Result<(Vec<HttpHeader>, usize), RuntimeError> {
    let mut headers = Vec::new();
    let mut content_length: Option<usize> = None;

    for line in lines {
        if headers.len() >= MAX_HEADER_COUNT {
            return Err(RuntimeError::InvalidHeader(format!(
                "header count exceeds limit {MAX_HEADER_COUNT}"
            )));
        }
        let header = parse_header_line(line)?;
        if header.name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(RuntimeError::InvalidHttpFraming(
                "Transfer-Encoding (including chunked) is forbidden".into(),
            ));
        }
        if header.name.eq_ignore_ascii_case("content-length") {
            if content_length.is_some() {
                return Err(RuntimeError::InvalidHttpFraming(
                    "duplicate Content-Length header is forbidden".into(),
                ));
            }
            content_length = Some(parse_content_length(&header.value)?);
        }
        headers.push(header);
    }

    let expected_len = content_length.ok_or_else(|| {
        RuntimeError::InvalidHttpFraming("missing required Content-Length header".into())
    })?;
    Ok((headers, expected_len))
}

/// Parses strict ASCII HTTP/1.1 response wire bytes into an [`HttpResponse`].
///
/// Enforces:
/// - Strict ASCII validation before any UTF-8 conversion or `&str[..n]` slice.
/// - Strict CRLF framing (no bare `\r` or `\n`).
/// - Rejects `1xx`, `204`, and `304` responses.
/// - Rejects `Transfer-Encoding` (including `chunked`) and duplicate `Content-Length`.
/// - Requires `Content-Length` and rejects `Content-Length > MAX_BODY_BYTES` or
///   mismatched body length **before** allocating the body buffer.
/// - Rejects non-ASCII, C0/DEL/C1/Bidi, and CRLF injection in headers.
///
/// # Errors
///
/// Returns a [`RuntimeError`] if any framing, header, status, or body bound
/// check fails.
pub fn parse_http_response(wire: &[u8]) -> Result<HttpResponse, RuntimeError> {
    let header_end = find_header_end(wire)?;
    let header_bytes = &wire[..header_end];
    let body_bytes = &wire[header_end + 4..];

    if !header_bytes.is_ascii() {
        return Err(RuntimeError::InvalidHeader(
            "non-ASCII byte in HTTP response headers".into(),
        ));
    }
    let header_str = std::str::from_utf8(header_bytes)
        .map_err(|_| RuntimeError::InvalidHttpFraming("invalid UTF-8 in headers".into()))?;

    let mut lines = header_str.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| RuntimeError::InvalidHttpFraming("missing status line".into()))?;
    let (status, reason) = parse_status_line(status_line)?;
    let (headers, expected_len) = parse_response_headers(lines)?;

    // Reject mismatched body length BEFORE allocating the body buffer.
    if body_bytes.len() != expected_len {
        return Err(RuntimeError::InvalidHttpFraming(format!(
            "body length mismatch: Content-Length={expected_len}, actual={}",
            body_bytes.len()
        )));
    }

    let mut body = Vec::with_capacity(expected_len);
    body.extend_from_slice(body_bytes);

    Ok(HttpResponse {
        status,
        reason,
        headers,
        body,
    })
}

/// Pushes `piece` onto `out` only if `out.len() + piece.len() <= max_bytes`.
fn push_bounded(out: &mut String, piece: &str, max_bytes: usize) -> Result<(), RuntimeError> {
    let next_len = out
        .len()
        .checked_add(piece.len())
        .ok_or(RuntimeError::PayloadTooLarge { limit: max_bytes })?;
    if next_len > max_bytes {
        return Err(RuntimeError::PayloadTooLarge { limit: max_bytes });
    }
    out.push_str(piece);
    Ok(())
}

/// Appends `input` as an RFC 8259 JSON string (without surrounding quotes) into
/// `out`, escaping quotes, backslashes, C0, DEL, C1, LS (`U+2028`), PS
/// (`U+2029`), and Unicode Bidi controls, while enforcing `max_bytes`
/// incrementally before every write.
///
/// # Errors
///
/// Returns [`RuntimeError::PayloadTooLarge`] if appending would exceed `max_bytes`.
pub fn escape_json_string_bounded(
    input: &str,
    out: &mut String,
    max_bytes: usize,
) -> Result<(), RuntimeError> {
    let mut utf8_buf = [0u8; 4];
    for ch in input.chars() {
        let code = ch as u32;
        match ch {
            '"' => push_bounded(out, "\\\"", max_bytes)?,
            '\\' => push_bounded(out, "\\\\", max_bytes)?,
            '\u{0008}' => push_bounded(out, "\\b", max_bytes)?,
            '\u{000C}' => push_bounded(out, "\\f", max_bytes)?,
            '\n' => push_bounded(out, "\\n", max_bytes)?,
            '\r' => push_bounded(out, "\\r", max_bytes)?,
            '\t' => push_bounded(out, "\\t", max_bytes)?,
            _ if code <= 0x1F
                || code == 0x7F
                || (0x80..=0x9F).contains(&code)
                || code == 0x2028
                || code == 0x2029
                || is_bidi_control(ch) =>
            {
                let escaped = format!("\\u{code:04x}");
                push_bounded(out, &escaped, max_bytes)?;
            }
            _ => {
                let s = ch.encode_utf8(&mut utf8_buf);
                push_bounded(out, s, max_bytes)?;
            }
        }
    }
    Ok(())
}

/// Formats an AWS Lambda runtime JSON error payload with strict RFC 8259
/// escaping and incremental [`MAX_PAYLOAD_BYTES`] enforcement.
///
/// # Errors
///
/// Returns [`RuntimeError::PayloadTooLarge`] if the serialized payload would
/// exceed [`MAX_PAYLOAD_BYTES`].
pub fn format_error_payload(error_type: &str, error_message: &str) -> Result<String, RuntimeError> {
    format_error_payload_with_limit(error_type, error_message, MAX_PAYLOAD_BYTES)
}

/// Formats a Lambda JSON error payload with a caller-specified byte cap.
///
/// # Errors
///
/// Returns [`RuntimeError::PayloadTooLarge`] if the serialized payload would
/// exceed `max_bytes`.
pub fn format_error_payload_with_limit(
    error_type: &str,
    error_message: &str,
    max_bytes: usize,
) -> Result<String, RuntimeError> {
    let mut out = String::new();
    push_bounded(&mut out, "{\"errorMessage\":\"", max_bytes)?;
    escape_json_string_bounded(error_message, &mut out, max_bytes)?;
    push_bounded(&mut out, "\",\"errorType\":\"", max_bytes)?;
    escape_json_string_bounded(error_type, &mut out, max_bytes)?;
    push_bounded(&mut out, "\"}", max_bytes)?;
    Ok(out)
}

/// A validated Lambda invocation received from `/2018-06-01/runtime/invocation/next`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    /// Validated `Lambda-Runtime-Aws-Request-Id`.
    pub request_id: RequestId,
    /// Validated `Lambda-Runtime-Deadline-Ms` (`> 0`).
    pub deadline_ms: u64,
    /// Optional `Lambda-Runtime-Invoked-Function-Arn`.
    pub invoked_function_arn: Option<String>,
    /// Optional `Lambda-Runtime-Trace-Id`.
    pub trace_id: Option<String>,
    /// Raw invocation event payload bytes.
    pub payload: Vec<u8>,
}

/// Deterministic in-memory mock of the AWS Lambda Runtime API HTTP/1.1 endpoint.
#[derive(Debug, Clone, Default)]
pub struct MockRuntimeEndpoint {
    queued_responses: VecDeque<Vec<u8>>,
    recorded_requests: Vec<Vec<u8>>,
}

impl MockRuntimeEndpoint {
    /// Creates an empty mock endpoint.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Enqueues raw HTTP/1.1 response wire bytes to be returned on the next exchange.
    pub fn push_raw_response(&mut self, wire: impl Into<Vec<u8>>) {
        self.queued_responses.push_back(wire.into());
    }

    /// Enqueues a well-formed HTTP/1.1 response with automatic `Content-Length`.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::InvalidHeader`] if any header fails validation.
    pub fn push_response(
        &mut self,
        status: u16,
        reason: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Result<(), RuntimeError> {
        validate_header_value(reason)?;
        let mut wire = format!("HTTP/1.1 {status} {reason}\r\n").into_bytes();
        for (name, value) in headers {
            validate_header_name(name)?;
            validate_header_value(value)?;
            wire.extend_from_slice(name.as_bytes());
            wire.extend_from_slice(b": ");
            wire.extend_from_slice(value.as_bytes());
            wire.extend_from_slice(b"\r\n");
        }
        wire.extend_from_slice(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes());
        wire.extend_from_slice(body);
        self.queued_responses.push_back(wire);
        Ok(())
    }

    /// Records the outbound request wire bytes and pops the next queued response.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::NoQueuedResponse`] if the queue is empty.
    pub fn exchange(&mut self, request_wire: Vec<u8>) -> Result<Vec<u8>, RuntimeError> {
        self.recorded_requests.push(request_wire);
        self.queued_responses
            .pop_front()
            .ok_or(RuntimeError::NoQueuedResponse)
    }

    /// Returns all raw HTTP/1.1 requests recorded by this endpoint.
    #[must_use]
    pub fn recorded_requests(&self) -> &[Vec<u8>] {
        &self.recorded_requests
    }
}

/// Deterministic AWS Lambda custom runtime protocol driver.
#[derive(Debug, Clone)]
pub struct LambdaRuntime {
    host: String,
    phase: RuntimePhase,
    active_request_id: Option<RequestId>,
    endpoint: MockRuntimeEndpoint,
    trace: Vec<String>,
}

/// Validates a Lambda error type header value (non-empty printable ASCII).
fn validate_error_type(error_type: &str) -> Result<(), RuntimeError> {
    if error_type.trim().is_empty() {
        return Err(RuntimeError::InvalidHeader(
            "error_type must not be empty".into(),
        ));
    }
    validate_header_value(error_type)
}

impl LambdaRuntime {
    /// Creates a new runtime in [`RuntimePhase::Uninit`].
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::InvalidRequestMetadata`] if `host` is invalid.
    pub fn new(host: &str, endpoint: MockRuntimeEndpoint) -> Result<Self, RuntimeError> {
        validate_host(host)?;
        Ok(Self {
            host: host.to_owned(),
            phase: RuntimePhase::Uninit,
            active_request_id: None,
            endpoint,
            trace: vec!["phase=uninit".to_owned()],
        })
    }

    /// Returns the current lifecycle phase.
    #[must_use]
    pub const fn phase(&self) -> RuntimePhase {
        self.phase
    }

    /// Returns the recorded protocol trace lines.
    #[must_use]
    pub fn trace(&self) -> &[String] {
        &self.trace
    }

    /// Returns a reference to the underlying mock endpoint.
    #[must_use]
    pub const fn endpoint(&self) -> &MockRuntimeEndpoint {
        &self.endpoint
    }

    fn set_phase(&mut self, next: RuntimePhase) -> Result<(), RuntimeError> {
        let prev = self.phase;
        self.phase = self.phase.transition_to(next)?;
        self.trace.push(format!("transition={prev}->{next}"));
        Ok(())
    }

    /// Marks runtime bootstrap complete (`Uninit -> Ready`).
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::InvalidPhaseTransition`] if not in `Uninit`.
    pub fn mark_ready(&mut self) -> Result<(), RuntimeError> {
        self.set_phase(RuntimePhase::Ready)
    }

    /// Reports an initialization error (`Uninit -> Fatal`).
    ///
    /// Strictly rejected outside [`RuntimePhase::Uninit`].
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::InitErrorNotAllowedInPhase`] if called outside
    /// `Uninit`, or a wire/validation error if sending or parsing fails.
    pub fn fail_init(&mut self, error_type: &str, error_message: &str) -> Result<(), RuntimeError> {
        if self.phase != RuntimePhase::Uninit {
            return Err(RuntimeError::InitErrorNotAllowedInPhase(self.phase));
        }
        validate_error_type(error_type)?;
        let payload = format_error_payload(error_type, error_message)?;
        let req = HttpRequest {
            method: "POST".into(),
            path: format!("{RUNTIME_API_PREFIX}/init/error"),
            host: self.host.clone(),
            headers: vec![
                HttpHeader::new("Content-Type", "application/json")?,
                HttpHeader::new("Lambda-Runtime-Function-Error-Type", error_type)?,
            ],
            body: payload.into_bytes(),
        };
        let wire_req = format_http_request(&req)?;
        let res = self
            .endpoint
            .exchange(wire_req)
            .and_then(|wire| parse_http_response(&wire));
        let res = match res {
            Ok(r) => r,
            Err(e) => {
                let _ = self.set_phase(RuntimePhase::Fatal);
                return Err(e);
            }
        };
        if res.status != 202 {
            let _ = self.set_phase(RuntimePhase::Fatal);
            return Err(RuntimeError::UnexpectedStatus {
                expected: 202,
                actual: res.status,
            });
        }
        self.trace
            .push(format!("init_error type={error_type} status=202"));
        self.set_phase(RuntimePhase::Fatal)?;
        Ok(())
    }

    /// Polls `/2018-06-01/runtime/invocation/next` (`Ready -> Invoking`).
    ///
    /// # Errors
    ///
    /// Returns an error if not in `Ready`, if HTTP framing fails, if status is
    /// not `200`, or if required Lambda headers fail strict validation.
    pub fn next_invocation(&mut self) -> Result<Invocation, RuntimeError> {
        if self.phase != RuntimePhase::Ready {
            return Err(RuntimeError::InvalidPhaseTransition {
                from: self.phase,
                to: RuntimePhase::Invoking,
            });
        }
        let req = HttpRequest {
            method: "GET".into(),
            path: format!("{RUNTIME_API_PREFIX}/invocation/next"),
            host: self.host.clone(),
            headers: Vec::new(),
            body: Vec::new(),
        };
        let wire_req = format_http_request(&req)?;
        let wire_res = self.endpoint.exchange(wire_req)?;
        let res = parse_http_response(&wire_res)?;
        if res.status != 200 {
            return Err(RuntimeError::UnexpectedStatus {
                expected: 200,
                actual: res.status,
            });
        }

        let raw_id = res.single_header("Lambda-Runtime-Aws-Request-Id")?.ok_or(
            RuntimeError::MissingRequiredHeader("Lambda-Runtime-Aws-Request-Id"),
        )?;
        let request_id = RequestId::parse(raw_id)?;

        let raw_deadline = res.single_header("Lambda-Runtime-Deadline-Ms")?.ok_or(
            RuntimeError::MissingRequiredHeader("Lambda-Runtime-Deadline-Ms"),
        )?;
        let deadline_ms = parse_deadline_ms(raw_deadline)?;

        let invoked_function_arn = res
            .single_header("Lambda-Runtime-Invoked-Function-Arn")?
            .map(str::to_owned);
        let trace_id = res
            .single_header("Lambda-Runtime-Trace-Id")?
            .map(str::to_owned);

        self.set_phase(RuntimePhase::Invoking)?;
        self.active_request_id = Some(request_id.clone());
        self.trace.push(format!(
            "next_invocation id={} deadline_ms={} bytes={}",
            request_id,
            deadline_ms,
            res.body.len()
        ));

        Ok(Invocation {
            request_id,
            deadline_ms,
            invoked_function_arn,
            trace_id,
            payload: res.body,
        })
    }

    /// Posts an invocation response (`Invoking -> Responding -> Ready`).
    ///
    /// # Errors
    ///
    /// Returns an error if not in `Invoking`, if `request_id` does not match
    /// the active invocation, if framing/bounds fail, or if status is not `202`.
    pub fn post_response(
        &mut self,
        request_id: &RequestId,
        body: &[u8],
    ) -> Result<(), RuntimeError> {
        if self.phase != RuntimePhase::Invoking {
            return Err(RuntimeError::InvalidPhaseTransition {
                from: self.phase,
                to: RuntimePhase::Responding,
            });
        }
        self.verify_active_request_id(request_id)?;
        if body.len() > MAX_BODY_BYTES {
            return Err(RuntimeError::BodyTooLarge {
                size: body.len(),
                limit: MAX_BODY_BYTES,
            });
        }

        let req = HttpRequest {
            method: "POST".into(),
            path: format!(
                "{RUNTIME_API_PREFIX}/invocation/{}/response",
                request_id.as_str()
            ),
            host: self.host.clone(),
            headers: vec![HttpHeader::new("Content-Type", "application/json")?],
            body: body.to_vec(),
        };
        let wire_req = format_http_request(&req)?;

        self.set_phase(RuntimePhase::Responding)?;
        let res = self
            .endpoint
            .exchange(wire_req)
            .and_then(|wire| parse_http_response(&wire));
        let res = match res {
            Ok(r) => r,
            Err(e) => {
                let _ = self.set_phase(RuntimePhase::Fatal);
                self.active_request_id = None;
                return Err(e);
            }
        };
        if res.status != 202 {
            let _ = self.set_phase(RuntimePhase::Fatal);
            self.active_request_id = None;
            return Err(RuntimeError::UnexpectedStatus {
                expected: 202,
                actual: res.status,
            });
        }

        self.trace.push(format!(
            "post_response id={} bytes={} status=202",
            request_id,
            body.len()
        ));
        self.active_request_id = None;
        self.set_phase(RuntimePhase::Ready)?;
        Ok(())
    }

    /// Posts an invocation error (`Invoking -> Erroring -> Ready`).
    ///
    /// # Errors
    ///
    /// Returns an error if not in `Invoking`, if `request_id` does not match
    /// the active invocation, if `error_type` fails header validation, if the
    /// JSON payload exceeds [`MAX_PAYLOAD_BYTES`], or if status is not `202`.
    pub fn post_invocation_error(
        &mut self,
        request_id: &RequestId,
        error_type: &str,
        error_message: &str,
    ) -> Result<(), RuntimeError> {
        if self.phase != RuntimePhase::Invoking {
            return Err(RuntimeError::InvalidPhaseTransition {
                from: self.phase,
                to: RuntimePhase::Erroring,
            });
        }
        self.verify_active_request_id(request_id)?;
        validate_error_type(error_type)?;
        let payload = format_error_payload(error_type, error_message)?;

        let req = HttpRequest {
            method: "POST".into(),
            path: format!(
                "{RUNTIME_API_PREFIX}/invocation/{}/error",
                request_id.as_str()
            ),
            host: self.host.clone(),
            headers: vec![
                HttpHeader::new("Content-Type", "application/json")?,
                HttpHeader::new("Lambda-Runtime-Function-Error-Type", error_type)?,
            ],
            body: payload.into_bytes(),
        };
        let wire_req = format_http_request(&req)?;

        self.set_phase(RuntimePhase::Erroring)?;
        let res = self
            .endpoint
            .exchange(wire_req)
            .and_then(|wire| parse_http_response(&wire));
        let res = match res {
            Ok(r) => r,
            Err(e) => {
                let _ = self.set_phase(RuntimePhase::Fatal);
                self.active_request_id = None;
                return Err(e);
            }
        };
        if res.status != 202 {
            let _ = self.set_phase(RuntimePhase::Fatal);
            self.active_request_id = None;
            return Err(RuntimeError::UnexpectedStatus {
                expected: 202,
                actual: res.status,
            });
        }

        self.trace.push(format!(
            "post_invocation_error id={} type={} status=202",
            request_id, error_type
        ));
        self.active_request_id = None;
        self.set_phase(RuntimePhase::Ready)?;
        Ok(())
    }

    fn verify_active_request_id(&self, supplied: &RequestId) -> Result<(), RuntimeError> {
        match &self.active_request_id {
            Some(active) if active == supplied => Ok(()),
            Some(active) => Err(RuntimeError::RequestIdMismatch {
                expected: active.as_str().to_owned(),
                actual: supplied.as_str().to_owned(),
            }),
            None => Err(RuntimeError::InvalidRequestId(
                "no active invocation request id".into(),
            )),
        }
    }
}

/// Summary of the deterministic lifecycle demo run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemoReport {
    /// Total wire requests exchanged across the happy-path and init-error runs.
    pub requests_exchanged: usize,
    /// Ordered trace lines recorded during execution.
    pub trace: Vec<String>,
}

/// Summary of the full self-verification run (`--verify-all`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationSummary {
    /// Number of protocol and adversarial checks passed.
    pub checks_passed: usize,
    /// Total wire requests exchanged during the happy-path demo.
    pub requests_exchanged: usize,
}

/// Executes the deterministic end-to-end lifecycle demo:
/// 1. `Uninit -> Ready -> next -> response -> next -> invocation_error -> Ready`
/// 2. `Uninit -> fail_init -> Fatal`
///
/// # Errors
///
/// Returns [`RuntimeError`] if any protocol step unexpectedly fails.
pub fn run_demo_cycle() -> Result<DemoReport, RuntimeError> {
    let mut ep = MockRuntimeEndpoint::new();
    ep.push_response(
        200,
        "OK",
        &[
            ("Lambda-Runtime-Aws-Request-Id", "req-0001-happy"),
            ("Lambda-Runtime-Deadline-Ms", "1735689600000"),
            (
                "Lambda-Runtime-Invoked-Function-Arn",
                "arn:aws:lambda:us-east-1:123456789012:function:ruchy-demo",
            ),
        ],
        br#"{"input":"hello"}"#,
    )?;
    ep.push_response(202, "Accepted", &[], br#"{"status":"OK"}"#)?;
    ep.push_response(
        200,
        "OK",
        &[
            ("Lambda-Runtime-Aws-Request-Id", "req-0002-err"),
            ("Lambda-Runtime-Deadline-Ms", "1735689605000"),
        ],
        br#"{"input":"trigger-error"}"#,
    )?;
    ep.push_response(202, "Accepted", &[], br#"{"status":"OK"}"#)?;

    let mut rt = LambdaRuntime::new("127.0.0.1:9001", ep)?;
    rt.mark_ready()?;

    let inv1 = rt.next_invocation()?;
    rt.post_response(&inv1.request_id, br#"{"result":"world"}"#)?;

    let inv2 = rt.next_invocation()?;
    rt.post_invocation_error(
        &inv2.request_id,
        "Handler.ValidationError",
        "bad input\nline2",
    )?;

    let mut trace = rt.trace().to_vec();
    let mut requests = rt.endpoint().recorded_requests().len();

    let mut ep_init = MockRuntimeEndpoint::new();
    ep_init.push_response(202, "Accepted", &[], br#"{"status":"OK"}"#)?;
    let mut rt_init = LambdaRuntime::new("127.0.0.1:9001", ep_init)?;
    rt_init.fail_init("Runtime.InitError", "missing bootstrap config")?;
    trace.push("--- init-error-path ---".to_owned());
    trace.extend(rt_init.trace().iter().cloned());
    requests += rt_init.endpoint().recorded_requests().len();

    Ok(DemoReport {
        requests_exchanged: requests,
        trace,
    })
}

fn verify_adversarial_state_and_ids() -> Result<usize, RuntimeError> {
    let mut rt = LambdaRuntime::new("127.0.0.1:9001", MockRuntimeEndpoint::new())?;
    rt.mark_ready()?;
    if rt.fail_init("Init.Late", "nope").is_ok() {
        return Err(RuntimeError::InvalidHttpFraming(
            "expected fail_init to be rejected in Ready".into(),
        ));
    }

    for bad_id in ["", ".", "..", "a/b", "a\\b", "a?b", "a#b", "a%20b", "a b"] {
        if RequestId::parse(bad_id).is_ok() {
            return Err(RuntimeError::InvalidRequestId(format!(
                "expected rejection for {bad_id:?}"
            )));
        }
    }

    if parse_deadline_ms("0").is_ok() {
        return Err(RuntimeError::InvalidDeadline(
            "expected deadline_ms=0 to be rejected".into(),
        ));
    }
    Ok(3)
}

fn verify_adversarial_wire_and_json() -> Result<usize, RuntimeError> {
    let bad_wires: [&[u8]; 4] = [
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
        b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Length: 2\r\n\r\nok",
        b"HTTP/1.1 200 OK\r\nContent-Length: 999999999\r\n\r\n",
    ];
    for wire in bad_wires {
        if parse_http_response(wire).is_ok() {
            return Err(RuntimeError::InvalidHttpFraming(
                "expected malformed HTTP response to be rejected".into(),
            ));
        }
    }

    for bad_val in [
        "ok\r\nX-Evil: 1",
        "bad\x00nul",
        "bad\x7fdel",
        "bad\u{0085}c1",
        "bad\u{202E}bidi",
    ] {
        if validate_header_value(bad_val).is_ok() {
            return Err(RuntimeError::InvalidHeader(
                "expected forbidden header value to be rejected".into(),
            ));
        }
    }

    let escaped = format_error_payload("Err", "\x01\x7f\u{0085}\u{2028}\u{2029}\u{202E}")?;
    if !escaped.contains("\\u0001\\u007f\\u0085\\u2028\\u2029\\u202e") {
        return Err(RuntimeError::InvalidHttpFraming(
            "missing required JSON control escapes".into(),
        ));
    }
    let oversized = "a".repeat(MAX_PAYLOAD_BYTES + 1);
    if format_error_payload("Err", &oversized).is_ok() {
        return Err(RuntimeError::PayloadTooLarge {
            limit: MAX_PAYLOAD_BYTES,
        });
    }
    Ok(3)
}

/// Runs the end-to-end happy path and verifies core adversarial invariants.
///
/// # Errors
///
/// Returns [`RuntimeError`] if any happy-path step fails or any adversarial
/// input is unexpectedly accepted.
pub fn verify_all() -> Result<VerificationSummary, RuntimeError> {
    let report = run_demo_cycle()?;
    let checks_passed =
        1 + verify_adversarial_state_and_ids()? + verify_adversarial_wire_and_json()?;

    Ok(VerificationSummary {
        checks_passed,
        requests_exchanged: report.requests_exchanged,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_happy_path_init_next_response_next_error() {
        let report = run_demo_cycle().expect("happy path must succeed");
        assert_eq!(report.requests_exchanged, 5);
        assert!(report.trace.iter().any(|l| l == "transition=uninit->ready"));
        assert!(report
            .trace
            .iter()
            .any(|l| l == "transition=ready->invoking"));
        assert!(report
            .trace
            .iter()
            .any(|l| l == "transition=invoking->responding"));
        assert!(report
            .trace
            .iter()
            .any(|l| l == "transition=responding->ready"));
        assert!(report
            .trace
            .iter()
            .any(|l| l == "transition=invoking->erroring"));
        assert!(report
            .trace
            .iter()
            .any(|l| l == "transition=erroring->ready"));
        assert!(report.trace.iter().any(|l| l == "transition=uninit->fatal"));
    }

    #[test]
    fn verify_all_passes() {
        let summary = verify_all().expect("verify_all must pass");
        assert_eq!(summary.checks_passed, 7);
        assert_eq!(summary.requests_exchanged, 5);
    }

    #[test]
    fn state_machine_forbids_fail_init_after_uninit() {
        // Ready -> fail_init rejected
        let mut rt = LambdaRuntime::new("127.0.0.1:9001", MockRuntimeEndpoint::new()).unwrap();
        rt.mark_ready().unwrap();
        assert_eq!(
            rt.fail_init("Init.Late", "should fail"),
            Err(RuntimeError::InitErrorNotAllowedInPhase(
                RuntimePhase::Ready
            ))
        );

        // Invoking -> fail_init rejected
        let mut ep = MockRuntimeEndpoint::new();
        ep.push_response(
            200,
            "OK",
            &[
                ("Lambda-Runtime-Aws-Request-Id", "req-1"),
                ("Lambda-Runtime-Deadline-Ms", "1000"),
            ],
            b"{}",
        )
        .unwrap();
        let mut rt2 = LambdaRuntime::new("127.0.0.1:9001", ep).unwrap();
        rt2.mark_ready().unwrap();
        let _inv = rt2.next_invocation().unwrap();
        assert_eq!(rt2.phase(), RuntimePhase::Invoking);
        assert_eq!(
            rt2.fail_init("Init.Late", "should fail"),
            Err(RuntimeError::InitErrorNotAllowedInPhase(
                RuntimePhase::Invoking
            ))
        );

        // Fatal -> terminal, no transitions out
        assert!(!RuntimePhase::Fatal.can_transition_to(RuntimePhase::Uninit));
        assert!(!RuntimePhase::Fatal.can_transition_to(RuntimePhase::Ready));
        assert!(!RuntimePhase::Fatal.can_transition_to(RuntimePhase::Invoking));
        assert!(!RuntimePhase::Fatal.can_transition_to(RuntimePhase::Responding));
        assert!(!RuntimePhase::Fatal.can_transition_to(RuntimePhase::Erroring));
        assert!(!RuntimePhase::Fatal.can_transition_to(RuntimePhase::Fatal));
    }

    #[test]
    fn state_machine_forbids_illegal_transitions() {
        assert!(RuntimePhase::Uninit
            .transition_to(RuntimePhase::Invoking)
            .is_err());
        assert!(RuntimePhase::Ready
            .transition_to(RuntimePhase::Responding)
            .is_err());
        assert!(RuntimePhase::Ready
            .transition_to(RuntimePhase::Erroring)
            .is_err());
        assert!(RuntimePhase::Invoking
            .transition_to(RuntimePhase::Ready)
            .is_err());
        assert!(RuntimePhase::Responding
            .transition_to(RuntimePhase::Erroring)
            .is_err());
        assert!(RuntimePhase::Erroring
            .transition_to(RuntimePhase::Responding)
            .is_err());
    }

    #[test]
    fn request_id_strict_validation() {
        assert!(RequestId::parse("8476a536-e9f4-11e8-9739-2dfe598c3fcd").is_ok());
        assert!(RequestId::parse("req_123.abc-456").is_ok());

        for bad in [
            "",
            ".",
            "..",
            "a/b",
            "/leading",
            "a\\b",
            "a?q=1",
            "a#frag",
            "a%2fb",
            "a b",
            "a\tb",
            "a\nb",
            "a\rb",
            "a\x00b",
            "a\x7fb",
            "req-\u{00E9}",
            "req-\u{202E}",
        ] {
            assert!(
                RequestId::parse(bad).is_err(),
                "expected RequestId::parse to reject {bad:?}"
            );
        }
        let too_long = "a".repeat(MAX_REQUEST_ID_LEN + 1);
        assert!(RequestId::parse(&too_long).is_err());
    }

    #[test]
    fn deadline_ms_strict_validation() {
        assert_eq!(parse_deadline_ms("1"), Ok(1));
        assert_eq!(parse_deadline_ms("1735689600000"), Ok(1_735_689_600_000));
        assert!(parse_deadline_ms("").is_err());
        assert!(parse_deadline_ms("0").is_err());
        assert!(parse_deadline_ms("-1").is_err());
        assert!(parse_deadline_ms("+10").is_err());
        assert!(parse_deadline_ms(" 10").is_err());
        assert!(parse_deadline_ms("10ms").is_err());
        assert!(parse_deadline_ms("99999999999999999999999999999").is_err());
    }

    #[test]
    fn ascii_prefix_checks_utf8_boundaries_safely() {
        assert_eq!(ascii_prefix("HTTP/1.1 200 OK", 9), Ok("HTTP/1.1 "));
        // Multi-byte UTF-8 char starting at byte 0: slicing at 1 would panic without ASCII check.
        assert!(ascii_prefix("\u{00E9}bc", 1).is_err());
        assert!(ascii_prefix("abc\u{2603}", 4).is_err());
        assert!(ascii_prefix("short", 10).is_err());
    }

    #[test]
    fn http_parser_rejects_disallowed_statuses_and_framing() {
        // 1xx, 204, 304
        for wire in [
            b"HTTP/1.1 100 Continue\r\nContent-Length: 0\r\n\r\n".as_slice(),
            b"HTTP/1.1 101 Switching Protocols\r\nContent-Length: 0\r\n\r\n".as_slice(),
            b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n".as_slice(),
            b"HTTP/1.1 304 Not Modified\r\nContent-Length: 0\r\n\r\n".as_slice(),
        ] {
            assert!(parse_http_response(wire).is_err());
        }

        // Missing Content-Length
        assert!(parse_http_response(b"HTTP/1.1 200 OK\r\n\r\nhi").is_err());

        // Chunked / Transfer-Encoding
        assert!(parse_http_response(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"
        )
        .is_err());
        assert!(parse_http_response(
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding: chunked\r\n\r\nhi"
        )
        .is_err());

        // Duplicate Content-Length
        assert!(parse_http_response(
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Length: 2\r\n\r\nhi"
        )
        .is_err());

        // Mismatched body length (too short and too long)
        assert!(parse_http_response(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhi").is_err());
        assert!(parse_http_response(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi!").is_err());

        // Oversized Content-Length rejected before allocation
        let huge = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
            MAX_BODY_BYTES + 1
        );
        assert_eq!(
            parse_http_response(huge.as_bytes()),
            Err(RuntimeError::BodyTooLarge {
                size: MAX_BODY_BYTES + 1,
                limit: MAX_BODY_BYTES,
            })
        );

        // Bare LF / obs-fold / non-ASCII header
        assert!(parse_http_response(b"HTTP/1.1 200 OK\nContent-Length: 0\r\n\r\n").is_err());
        assert!(parse_http_response(
            b"HTTP/1.1 200 OK\r\nX-A: 1\r\n fold\r\nContent-Length: 0\r\n\r\n"
        )
        .is_err());
        assert!(parse_http_response(
            b"HTTP/1.1 200 OK\r\nX-A: \xc3\xa9\r\nContent-Length: 0\r\n\r\n"
        )
        .is_err());
    }

    #[test]
    fn header_validation_rejects_injection_and_controls() {
        assert!(validate_header_name("Lambda-Runtime-Aws-Request-Id").is_ok());
        assert!(validate_header_name("").is_err());
        assert!(validate_header_name("Bad Name").is_err());
        assert!(validate_header_name("Bad:Name").is_err());
        assert!(validate_header_name("Bad\r\nName").is_err());

        assert!(validate_header_value("normal-value 123").is_ok());
        assert!(validate_header_value("a\r\nX-Injected: 1").is_err());
        assert!(validate_header_value("a\nb").is_err());
        assert!(validate_header_value("a\rb").is_err());
        assert!(validate_header_value("a\tb").is_err());
        assert!(validate_header_value("a\x00b").is_err());
        assert!(validate_header_value("a\x7fb").is_err());
        assert!(validate_header_value("a\u{0080}b").is_err());
        assert!(validate_header_value("a\u{009F}b").is_err());
        assert!(validate_header_value("a\u{202E}b").is_err());
        assert!(validate_header_value("a\u{2066}b").is_err());
    }

    #[test]
    fn json_error_payload_escaping_and_incremental_cap() {
        let payload = format_error_payload(
            "Type\"\\Test",
            "a\x00\x08\x0c\n\r\t\x1f\x7f\u{0080}\u{009f}\u{2028}\u{2029}\u{061C}\u{200E}\u{200F}\u{202A}\u{202E}\u{2066}\u{2069}z",
        )
        .unwrap();
        assert_eq!(
            payload,
            "{\"errorMessage\":\"a\\u0000\\b\\f\\n\\r\\t\\u001f\\u007f\\u0080\\u009f\\u2028\\u2029\\u061c\\u200e\\u200f\\u202a\\u202e\\u2066\\u2069z\",\"errorType\":\"Type\\\"\\\\Test\"}"
        );

        // Incremental cap stops immediately when limit would be exceeded.
        let err = format_error_payload_with_limit("E", "1234567890", 35);
        assert_eq!(err, Err(RuntimeError::PayloadTooLarge { limit: 35 }));
    }

    #[test]
    fn request_id_mismatch_is_rejected() {
        let mut ep = MockRuntimeEndpoint::new();
        ep.push_response(
            200,
            "OK",
            &[
                ("Lambda-Runtime-Aws-Request-Id", "req-active"),
                ("Lambda-Runtime-Deadline-Ms", "9999"),
            ],
            b"{}",
        )
        .unwrap();
        let mut rt = LambdaRuntime::new("127.0.0.1:9001", ep).unwrap();
        rt.mark_ready().unwrap();
        let _inv = rt.next_invocation().unwrap();
        let wrong = RequestId::parse("req-other").unwrap();
        assert!(matches!(
            rt.post_response(&wrong, b"{}"),
            Err(RuntimeError::RequestIdMismatch { .. })
        ));
    }

    #[test]
    fn format_http_request_rejects_invalid_inputs() {
        let valid = HttpRequest {
            method: "GET".into(),
            path: "/2018-06-01/runtime/invocation/next".into(),
            host: "127.0.0.1:9001".into(),
            headers: Vec::new(),
            body: Vec::new(),
        };
        assert!(format_http_request(&valid).is_ok());

        let mut bad_method = valid.clone();
        bad_method.method = "DELETE".into();
        assert!(format_http_request(&bad_method).is_err());

        let mut bad_path = valid.clone();
        bad_path.path = "/2018-06-01/../secret".into();
        assert!(format_http_request(&bad_path).is_err());

        let mut bad_host = valid.clone();
        bad_host.host = "127.0.0.1:9001\r\nEvil: 1".into();
        assert!(format_http_request(&bad_host).is_err());

        let mut bad_managed = valid.clone();
        bad_managed.headers = vec![HttpHeader {
            name: "Transfer-Encoding".into(),
            value: "chunked".into(),
        }];
        assert!(format_http_request(&bad_managed).is_err());

        let mut bad_body = valid.clone();
        bad_body.body = vec![0u8; MAX_BODY_BYTES + 1];
        assert!(matches!(
            format_http_request(&bad_body),
            Err(RuntimeError::BodyTooLarge { .. })
        ));

        // Additional traversal, authority-confusion, host-delimiter, and pre-alloc header-cap checks
        for bad_p in [
            "//evil.example/path",
            "/2018-06-01//runtime",
            "/2018-06-01/.",
            "/2018-06-01/..?x=1",
            "/2018-06-01/..#frag",
            "/2018-06-01/%2e%2e/secret",
            "/2018-06-01/..\\secret",
        ] {
            let mut r = valid.clone();
            r.path = bad_p.into();
            assert!(
                format_http_request(&r).is_err(),
                "expected path rejection for {bad_p:?}"
            );
        }
        for bad_h in [
            "",
            ":",
            ":9001",
            "127.0.0.1:",
            "127.0.0.1:notaport",
            "127.0.0.1:0",
            "127.0.0.1:99999",
            "127.0.0.1:9001:8080",
            "::1",
            "[::1",
            "::1]",
            "[]",
            "[::1]evil:9001",
            "..",
            "-bad.example",
            "bad-.example",
            "127.0.0.1:9001/injected",
            "user@evil.example",
            "a?b",
            "a#b",
        ] {
            let mut r = valid.clone();
            r.host = bad_h.into();
            assert!(
                format_http_request(&r).is_err(),
                "expected host rejection for {bad_h:?}"
            );
        }
        for good_h in ["[::1]", "[::1]:9001", "localhost", "runtime.local:8080"] {
            let mut r = valid.clone();
            r.host = good_h.into();
            assert!(
                format_http_request(&r).is_ok(),
                "expected valid host {good_h:?}"
            );
        }

        // Exact MAX_HEADER_COUNT symmetry (Host + Content-Length account for 2 headers).
        let mut at_limit = valid.clone();
        at_limit.headers = (0..MAX_HEADER_COUNT - 2)
            .map(|i| HttpHeader {
                name: format!("X-H{i}"),
                value: "v".into(),
            })
            .collect();
        assert!(format_http_request(&at_limit).is_ok());

        let mut over_limit = valid.clone();
        over_limit.headers = (0..MAX_HEADER_COUNT - 1)
            .map(|i| HttpHeader {
                name: format!("X-H{i}"),
                value: "v".into(),
            })
            .collect();
        assert!(format_http_request(&over_limit).is_err());

        let mut huge_hdr = valid;
        huge_hdr.headers = vec![HttpHeader {
            name: "X-Pad".into(),
            value: "a".repeat(MAX_HEADER_BYTES + 1),
        }];
        assert!(format_http_request(&huge_hdr).is_err());

        // Empty error_type rejected in fail_init.
        let mut rt = LambdaRuntime::new("127.0.0.1:9001", MockRuntimeEndpoint::new()).unwrap();
        assert!(rt.fail_init("", "msg").is_err());
        assert!(rt.fail_init("   ", "msg").is_err());
    }

    #[test]
    fn next_invocation_rejects_duplicate_singleton_headers() {
        let mut ep = MockRuntimeEndpoint::new();
        ep.push_response(
            200,
            "OK",
            &[
                ("Lambda-Runtime-Aws-Request-Id", "req-1"),
                ("Lambda-Runtime-Aws-Request-Id", "req-2"),
                ("Lambda-Runtime-Deadline-Ms", "5000"),
            ],
            b"{}",
        )
        .unwrap();
        let mut rt = LambdaRuntime::new("127.0.0.1:9001", ep).unwrap();
        rt.mark_ready().unwrap();
        assert!(matches!(
            rt.next_invocation(),
            Err(RuntimeError::InvalidHeader(_))
        ));

        let mut ep2 = MockRuntimeEndpoint::new();
        ep2.push_response(
            200,
            "OK",
            &[
                ("Lambda-Runtime-Aws-Request-Id", "req-1"),
                ("Lambda-Runtime-Deadline-Ms", "5000"),
                ("Lambda-Runtime-Deadline-Ms", "0"),
            ],
            b"{}",
        )
        .unwrap();
        let mut rt2 = LambdaRuntime::new("127.0.0.1:9001", ep2).unwrap();
        rt2.mark_ready().unwrap();
        assert!(matches!(
            rt2.next_invocation(),
            Err(RuntimeError::InvalidHeader(_))
        ));
    }

    #[test]
    fn http_parser_rejects_header_limits_and_version_errors() {
        assert!(parse_http_response(b"HTTP/1.0 200 OK\r\nContent-Length: 0\r\n\r\n").is_err());
        assert!(parse_http_response(b"HTTP/1.1 200 OK\r\nContent-Length: 0").is_err());
        assert!(parse_http_response(b"HTTP/1.1 200 OK\r\nContent-Length: -1\r\n\r\n").is_err());
        assert!(parse_http_response(
            b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999999999999999999\r\n\r\n"
        )
        .is_err());

        // Header section exceeding MAX_HEADER_BYTES
        let mut huge_hdr = b"HTTP/1.1 200 OK\r\nX-Pad: ".to_vec();
        huge_hdr.extend(std::iter::repeat_n(b'a', MAX_HEADER_BYTES + 16));
        huge_hdr.extend_from_slice(b"\r\nContent-Length: 0\r\n\r\n");
        assert!(parse_http_response(&huge_hdr).is_err());

        // Too many headers (> MAX_HEADER_COUNT)
        let mut many_hdr = String::from("HTTP/1.1 200 OK\r\n");
        for i in 0..=MAX_HEADER_COUNT {
            many_hdr.push_str(&format!("X-H{i}: v\r\n"));
        }
        many_hdr.push_str("Content-Length: 0\r\n\r\n");
        assert!(parse_http_response(many_hdr.as_bytes()).is_err());
    }

    #[test]
    fn runtime_transitions_to_fatal_on_wire_status_failure() {
        let mut ep = MockRuntimeEndpoint::new();
        ep.push_response(
            200,
            "OK",
            &[
                ("Lambda-Runtime-Aws-Request-Id", "req-fatal"),
                ("Lambda-Runtime-Deadline-Ms", "5000"),
            ],
            b"{}",
        )
        .unwrap();
        ep.push_response(500, "Internal Server Error", &[], b"err")
            .unwrap();

        let mut rt = LambdaRuntime::new("127.0.0.1:9001", ep).unwrap();
        rt.mark_ready().unwrap();
        let inv = rt.next_invocation().unwrap();
        let err = rt.post_response(&inv.request_id, b"{}");
        assert_eq!(
            err,
            Err(RuntimeError::UnexpectedStatus {
                expected: 202,
                actual: 500
            })
        );
        assert_eq!(rt.phase(), RuntimePhase::Fatal);
    }
}
