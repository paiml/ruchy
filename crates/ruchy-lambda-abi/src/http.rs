//! Pure byte-slice HTTP/1.1 wire serializer and strict smuggling-resistant parser
//! for the AWS Lambda Custom Runtime API.

use crate::endpoint::{
    init_error_path, invocation_error_path, next_invocation_path, response_path, RequestId,
    RuntimeEndpoint,
};
use crate::error::AbiError;

/// Maximum permitted HTTP response header section size (16 KiB).
pub const MAX_HEADER_BYTES: usize = 16 * 1024;

/// Maximum permitted number of HTTP headers in a response.
pub const MAX_HEADERS: usize = 64;

/// Maximum permitted payload body size (AWS Lambda 6 MiB limit).
pub const MAX_BODY_BYTES: usize = 6 * 1024 * 1024;

/// Maximum permitted length for a validated outgoing header value.
const MAX_OUTGOING_HEADER_VALUE_LEN: usize = 256;

/// Parsed HTTP/1.1 response returned by [`parse_http_response`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    /// Three-digit HTTP status code (e.g. `200`, `202`, `400`).
    pub status_code: u16,
    /// Optional HTTP reason phrase.
    pub reason: String,
    /// Parsed response headers in wire order.
    pub headers: Vec<(String, String)>,
    /// Exact response body bytes.
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// Looks up the first header matching `name` ASCII case-insensitively.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Decoded AWS Lambda invocation event extracted from a `GET /invocation/next` response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvocationEvent {
    /// Validated `Lambda-Runtime-Aws-Request-Id`.
    pub request_id: RequestId,
    /// Parsed `Lambda-Runtime-Deadline-Ms` (epoch milliseconds).
    pub deadline_ms: u64,
    /// Optional `Lambda-Runtime-Invoked-Function-Arn`.
    pub invoked_function_arn: Option<String>,
    /// Optional `Lambda-Runtime-Trace-Id`.
    pub trace_id: Option<String>,
    /// Raw invocation payload bytes.
    pub payload: Vec<u8>,
}

/// Builds a deterministic HTTP/1.1 `GET /2018-06-01/runtime/invocation/next` wire request.
#[must_use]
pub fn build_get_next_request(endpoint: &RuntimeEndpoint) -> Vec<u8> {
    format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: ruchy-lambda-abi/0.1\r\nConnection: keep-alive\r\n\r\n",
        next_invocation_path(),
        endpoint.host_header()
    )
    .into_bytes()
}

/// Builds a deterministic HTTP/1.1 `POST .../response` wire request.
///
/// Validates `body.len() <= MAX_BODY_BYTES` and ensures `content_type` contains no CR/LF or control characters.
pub fn build_post_response_request(
    endpoint: &RuntimeEndpoint,
    request_id: &RequestId,
    body: &[u8],
    content_type: &str,
) -> Result<Vec<u8>, AbiError> {
    if body.len() > MAX_BODY_BYTES {
        return Err(AbiError::PayloadTooLarge {
            actual: body.len(),
            max: MAX_BODY_BYTES,
        });
    }
    validate_outgoing_header_value(content_type, "Content-Type")?;
    let path = response_path(request_id);
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
        endpoint.host_header(),
        body.len()
    );
    let mut out = Vec::with_capacity(head.len() + body.len());
    out.extend_from_slice(head.as_bytes());
    out.extend_from_slice(body);
    Ok(out)
}

/// Builds a deterministic HTTP/1.1 `POST .../error` or `POST /init/error` wire request.
///
/// Validates `error_type` for `Lambda-Runtime-Function-Error-Type` (no CR/LF or control characters)
/// and serializes the RFC 8259 JSON body `{"errorMessage":"...","errorType":"..."}` escaping
/// C0, DEL, C1, LS/PS, and Bidi control characters while enforcing `MAX_BODY_BYTES` incrementally.
pub fn build_post_error_request(
    endpoint: &RuntimeEndpoint,
    request_id: Option<&RequestId>,
    error_type: &str,
    error_message: &str,
) -> Result<Vec<u8>, AbiError> {
    validate_outgoing_header_value(error_type, "Lambda-Runtime-Function-Error-Type")?;
    const JSON_OVERHEAD: usize = 34; // {"errorMessage":"","errorType":""}
    let min_len = error_message
        .len()
        .saturating_add(error_type.len())
        .saturating_add(JSON_OVERHEAD);
    if min_len > MAX_BODY_BYTES {
        return Err(AbiError::PayloadTooLarge {
            actual: min_len,
            max: MAX_BODY_BYTES,
        });
    }

    let cap = error_type
        .len()
        .saturating_add(error_message.len())
        .saturating_add(48)
        .min(MAX_BODY_BYTES);
    let mut json = String::with_capacity(cap);
    json.push_str("{\"errorMessage\":\"");
    escape_json_str(error_message, &mut json, MAX_BODY_BYTES)?;
    push_checked(&mut json, "\",\"errorType\":\"", MAX_BODY_BYTES)?;
    escape_json_str(error_type, &mut json, MAX_BODY_BYTES)?;
    push_checked(&mut json, "\"}", MAX_BODY_BYTES)?;

    let body = json.as_bytes();
    let path = match request_id {
        Some(id) => invocation_error_path(id),
        None => init_error_path().to_string(),
    };
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nLambda-Runtime-Function-Error-Type: {error_type}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
        endpoint.host_header(),
        body.len()
    );
    let mut out = Vec::with_capacity(head.len() + body.len());
    out.extend_from_slice(head.as_bytes());
    out.extend_from_slice(body);
    Ok(out)
}

/// Strictly parses a raw HTTP/1.1 response buffer without performing any I/O.
///
/// Enforces `MAX_HEADER_BYTES`, `MAX_HEADERS`, `MAX_BODY_BYTES`, strict ASCII
/// and `\r\n` framing (rejecting bare `\r`, bare `\n`, and non-ASCII/control bytes),
/// rejects `Transfer-Encoding` and duplicate `Content-Length`, and enforces
/// status-specific body framing (`1xx`/`204`/`304` empty body; all others require
/// exact `Content-Length`).
pub fn parse_http_response(raw: &[u8]) -> Result<HttpResponse, AbiError> {
    let (head_bytes, body_bytes) = split_head_and_body(raw)?;
    validate_strict_ascii_crlf(head_bytes)?;

    let head_str = std::str::from_utf8(head_bytes)
        .map_err(|_| AbiError::MalformedHttp("non-UTF-8 header bytes"))?;
    let mut lines = head_str.split("\r\n");
    let status_line = lines
        .next()
        .ok_or(AbiError::MalformedHttp("missing status line"))?;
    let (status_code, reason) = parse_status_line(status_line)?;

    let (headers, content_length) = parse_headers(lines)?;
    let body = extract_body(status_code, body_bytes, content_length)?;

    Ok(HttpResponse {
        status_code,
        reason,
        headers,
        body,
    })
}

/// Extracts and validates an [`InvocationEvent`] from a parsed `GET /invocation/next` [`HttpResponse`].
pub fn parse_invocation_event(resp: &HttpResponse) -> Result<InvocationEvent, AbiError> {
    if resp.status_code != 200 {
        return Err(AbiError::InvalidInvocation(
            "expected HTTP 200 status for /invocation/next",
        ));
    }
    if resp.body.len() > MAX_BODY_BYTES {
        return Err(AbiError::PayloadTooLarge {
            actual: resp.body.len(),
            max: MAX_BODY_BYTES,
        });
    }

    let req_id_str = find_unique_header(&resp.headers, "Lambda-Runtime-Aws-Request-Id")?.ok_or(
        AbiError::InvalidInvocation("missing Lambda-Runtime-Aws-Request-Id"),
    )?;
    let request_id = RequestId::parse(req_id_str)?;

    let deadline_str = find_unique_header(&resp.headers, "Lambda-Runtime-Deadline-Ms")?.ok_or(
        AbiError::InvalidInvocation("missing Lambda-Runtime-Deadline-Ms"),
    )?;
    if deadline_str.is_empty()
        || deadline_str.starts_with('0')
        || !deadline_str.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(AbiError::InvalidInvocation(
            "Lambda-Runtime-Deadline-Ms must be a positive unsigned integer without leading zeros",
        ));
    }
    let deadline_ms: u64 = deadline_str
        .parse()
        .map_err(|_| AbiError::InvalidInvocation("Lambda-Runtime-Deadline-Ms overflow"))?;
    if deadline_ms == 0 {
        return Err(AbiError::InvalidInvocation(
            "Lambda-Runtime-Deadline-Ms must be non-zero",
        ));
    }

    let invoked_function_arn =
        find_unique_header(&resp.headers, "Lambda-Runtime-Invoked-Function-Arn")?
            .map(ToString::to_string);
    let trace_id =
        find_unique_header(&resp.headers, "Lambda-Runtime-Trace-Id")?.map(ToString::to_string);

    Ok(InvocationEvent {
        request_id,
        deadline_ms,
        invoked_function_arn,
        trace_id,
        payload: resp.body.clone(),
    })
}

fn find_unique_header<'a>(
    headers: &'a [(String, String)],
    name: &str,
) -> Result<Option<&'a str>, AbiError> {
    let mut found: Option<&'a str> = None;
    for (k, v) in headers {
        if k.eq_ignore_ascii_case(name) {
            if found.is_some() {
                return Err(AbiError::InvalidInvocation(
                    "duplicate Lambda runtime header",
                ));
            }
            found = Some(v.as_str());
        }
    }
    Ok(found)
}

fn split_head_and_body(raw: &[u8]) -> Result<(&[u8], &[u8]), AbiError> {
    let scan_limit = raw.len().min(MAX_HEADER_BYTES + 4);
    let window = &raw[..scan_limit];
    for i in 0..window.len().saturating_sub(3) {
        if &window[i..i + 4] == b"\r\n\r\n" {
            if i > MAX_HEADER_BYTES {
                return Err(AbiError::MalformedHttp("headers exceed MAX_HEADER_BYTES"));
            }
            return Ok((&raw[..i], &raw[i + 4..]));
        }
    }
    if raw.len() > MAX_HEADER_BYTES {
        Err(AbiError::MalformedHttp("headers exceed MAX_HEADER_BYTES"))
    } else {
        Err(AbiError::MalformedHttp(
            "missing CRLFCRLF header terminator",
        ))
    }
}

fn validate_header_byte(head_bytes: &[u8], i: usize, b: u8) -> Result<(), AbiError> {
    match b {
        b'\r' if head_bytes.get(i + 1) != Some(&b'\n') => {
            Err(AbiError::MalformedHttp("bare CR in HTTP headers"))
        }
        b'\n' if i == 0 || head_bytes[i - 1] != b'\r' => {
            Err(AbiError::MalformedHttp("bare LF in HTTP headers"))
        }
        b'\r' | b'\n' | b'\t' | 0x20..=0x7e => Ok(()),
        _ => Err(AbiError::MalformedHttp(
            "non-ASCII or control byte in HTTP headers",
        )),
    }
}

fn validate_strict_ascii_crlf(head_bytes: &[u8]) -> Result<(), AbiError> {
    for (i, &b) in head_bytes.iter().enumerate() {
        validate_header_byte(head_bytes, i, b)?;
    }
    Ok(())
}

fn parse_status_line(line: &str) -> Result<(u16, String), AbiError> {
    let rest = line
        .strip_prefix("HTTP/1.1 ")
        .ok_or(AbiError::MalformedHttp(
            "status line must start with HTTP/1.1",
        ))?;
    let rest_bytes = rest.as_bytes();
    if rest_bytes.len() < 3 {
        return Err(AbiError::MalformedHttp("truncated status code"));
    }
    if !rest_bytes[..3].iter().all(u8::is_ascii_digit) {
        return Err(AbiError::MalformedHttp("non-numeric HTTP status code"));
    }
    let code_str = &rest[..3];
    let status_code: u16 = code_str
        .parse()
        .map_err(|_| AbiError::MalformedHttp("invalid HTTP status code"))?;
    if !(100..=599).contains(&status_code) {
        return Err(AbiError::MalformedHttp("HTTP status code out of 100..=599"));
    }
    let tail = &rest[3..];
    let reason = if tail.is_empty() {
        String::new()
    } else if let Some(r) = tail.strip_prefix(' ') {
        r.to_string()
    } else {
        return Err(AbiError::MalformedHttp(
            "status code must be followed by space or CRLF",
        ));
    };
    Ok((status_code, reason))
}

type ParsedHeaders = (Vec<(String, String)>, Option<usize>);

fn parse_headers<'a>(lines: impl Iterator<Item = &'a str>) -> Result<ParsedHeaders, AbiError> {
    let mut headers = Vec::new();
    let mut content_length: Option<usize> = None;

    for line in lines {
        if headers.len() >= MAX_HEADERS {
            return Err(AbiError::MalformedHttp("header count exceeds MAX_HEADERS"));
        }
        let (name, value) = parse_single_header(line)?;
        if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(AbiError::MalformedHttp(
                "Transfer-Encoding is rejected to prevent request/response smuggling",
            ));
        }
        if name.eq_ignore_ascii_case("content-length") {
            if content_length.is_some() {
                return Err(AbiError::MalformedHttp("duplicate Content-Length header"));
            }
            content_length = Some(parse_content_length(value)?);
        }
        headers.push((name.to_string(), value.to_string()));
    }

    Ok((headers, content_length))
}

fn parse_single_header(line: &str) -> Result<(&str, &str), AbiError> {
    let (name, raw_val) = line
        .split_once(':')
        .ok_or(AbiError::MalformedHttp("header line missing colon"))?;
    if name.is_empty() || !name.bytes().all(is_http_tchar) {
        return Err(AbiError::MalformedHttp("invalid HTTP header name"));
    }
    let val = raw_val.trim_matches(|c| c == ' ' || c == '\t');
    Ok((name, val))
}

fn parse_content_length(val: &str) -> Result<usize, AbiError> {
    if val.is_empty()
        || (val.len() > 1 && val.starts_with('0'))
        || !val.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(AbiError::MalformedHttp("invalid Content-Length value"));
    }
    let len: usize = val
        .parse()
        .map_err(|_| AbiError::MalformedHttp("Content-Length overflow"))?;
    if len > MAX_BODY_BYTES {
        return Err(AbiError::PayloadTooLarge {
            actual: len,
            max: MAX_BODY_BYTES,
        });
    }
    Ok(len)
}

fn extract_body(
    status_code: u16,
    body_bytes: &[u8],
    content_length: Option<usize>,
) -> Result<Vec<u8>, AbiError> {
    if body_bytes.len() > MAX_BODY_BYTES {
        return Err(AbiError::PayloadTooLarge {
            actual: body_bytes.len(),
            max: MAX_BODY_BYTES,
        });
    }
    if (100..=199).contains(&status_code) || status_code == 204 {
        return extract_no_content_body(body_bytes, content_length);
    }
    if status_code == 304 {
        return if body_bytes.is_empty() {
            Ok(Vec::new())
        } else {
            Err(AbiError::MalformedHttp(
                "non-empty body is forbidden on 304 responses",
            ))
        };
    }
    extract_exact_body(body_bytes, content_length)
}

fn extract_no_content_body(
    body_bytes: &[u8],
    content_length: Option<usize>,
) -> Result<Vec<u8>, AbiError> {
    if content_length.is_some() {
        return Err(AbiError::MalformedHttp(
            "Content-Length is forbidden on 1xx and 204 responses",
        ));
    }
    if !body_bytes.is_empty() {
        return Err(AbiError::MalformedHttp(
            "non-empty body is forbidden on 1xx and 204 responses",
        ));
    }
    Ok(Vec::new())
}

fn extract_exact_body(
    body_bytes: &[u8],
    content_length: Option<usize>,
) -> Result<Vec<u8>, AbiError> {
    let expected = content_length.ok_or(AbiError::MalformedHttp(
        "missing Content-Length header on response",
    ))?;
    if body_bytes.len() < expected {
        return Err(AbiError::MalformedHttp(
            "truncated HTTP body shorter than Content-Length",
        ));
    }
    if body_bytes.len() > expected {
        return Err(AbiError::MalformedHttp(
            "trailing bytes after HTTP Content-Length body",
        ));
    }
    Ok(body_bytes.to_vec())
}

fn is_http_tchar(b: u8) -> bool {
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

fn validate_outgoing_header_value(val: &str, _name: &'static str) -> Result<(), AbiError> {
    if val.is_empty() || val.len() > MAX_OUTGOING_HEADER_VALUE_LEN {
        return Err(AbiError::InvalidHeaderValue(
            "header value length must be 1..=256",
        ));
    }
    if val.starts_with(' ') || val.ends_with(' ') {
        return Err(AbiError::InvalidHeaderValue(
            "header value must not have leading or trailing spaces",
        ));
    }
    if val.bytes().any(|b| !(0x20..0x7f).contains(&b)) {
        return Err(AbiError::InvalidHeaderValue(
            "header value must contain only printable ASCII without CR/LF/controls",
        ));
    }
    Ok(())
}

fn push_checked(out: &mut String, s: &str, budget: usize) -> Result<(), AbiError> {
    let next = out.len().saturating_add(s.len());
    if next > budget {
        return Err(AbiError::PayloadTooLarge {
            actual: next,
            max: budget,
        });
    }
    out.push_str(s);
    Ok(())
}

fn escape_json_char(ch: char, out: &mut String, budget: usize) -> Result<(), AbiError> {
    let simple = match ch {
        '"' => Some("\\\""),
        '\\' => Some("\\\\"),
        '\u{08}' => Some("\\b"),
        '\u{0C}' => Some("\\f"),
        '\n' => Some("\\n"),
        '\r' => Some("\\r"),
        '\t' => Some("\\t"),
        _ => None,
    };
    if let Some(esc) = simple {
        return push_checked(out, esc, budget);
    }
    if needs_unicode_escape(ch) {
        let next = out.len().saturating_add(6);
        if next > budget {
            return Err(AbiError::PayloadTooLarge {
                actual: next,
                max: budget,
            });
        }
        use std::fmt::Write as _;
        let _ = write!(out, "\\u{:04x}", ch as u32);
        return Ok(());
    }
    let next = out.len().saturating_add(ch.len_utf8());
    if next > budget {
        return Err(AbiError::PayloadTooLarge {
            actual: next,
            max: budget,
        });
    }
    out.push(ch);
    Ok(())
}

/// Escapes a string per RFC 8259 plus C1, LS/PS, and Unicode Bidi controls,
/// failing fast if the output exceeds `budget` bytes.
pub(crate) fn escape_json_str(
    input: &str,
    out: &mut String,
    budget: usize,
) -> Result<(), AbiError> {
    for ch in input.chars() {
        escape_json_char(ch, out, budget)?;
    }
    Ok(())
}

fn needs_unicode_escape(c: char) -> bool {
    let cp = c as u32;
    cp <= 0x001F
        || cp == 0x007F
        || (0x0080..=0x009F).contains(&cp)
        || cp == 0x2028
        || cp == 0x2029
        || cp == 0x061C
        || cp == 0x200E
        || cp == 0x200F
        || (0x202A..=0x202E).contains(&cp)
        || (0x2066..=0x2069).contains(&cp)
}
