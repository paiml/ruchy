//! The client side of MCP over HTTP: one `POST` of one JSON-RPC
//! message to a loopback address, and its reply. Only the standard
//! library is used.
//!
//! What is sent: `POST <path>`, `Host`, `Content-Type: application/json`,
//! `Accept`, `Content-Length`, `Connection: close`, and
//! `Authorization: Bearer <token>` when there is a token: the one the
//! program gave with `declassify authorization`, or else the one in
//! `RUCHY_MCP_TOKEN`. The token goes to a loopback address only:
//! `mcp::peer` gives no other, and nothing is sent unless the address
//! the socket is connected to is loopback too.
//!
//! What is read: a reply with a `Content-Length`, or one that ends
//! when the connection does. Not read: a chunked reply, and a stream
//! of events. A reply is given up after `PATIENCE` in all, and when it
//! is longer than a head of `MAX_HEAD` and a body of `MAX_MESSAGE`.

use crate::mcp::{Refused, MAX_MESSAGE};
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

/// The variable the token to send is read from.
pub(crate) const TOKEN_VAR: &str = "RUCHY_MCP_TOKEN";
/// The longest head of a reply, in bytes.
const MAX_HEAD: usize = 16 << 10;
/// How long a connection may take to open.
const CONNECT: Duration = Duration::from_secs(10);
/// How long a reply may take in all, from the request being sent.
const PATIENCE: Duration = Duration::from_secs(60);

/// The token to send, if there is one: `given`, or else the one in
/// the environment. One that could not be a header value is not sent,
/// and the call is refused before any connection.
fn token(given: Option<&str>) -> Result<Option<String>, Refused> {
    let set = std::env::var_os(TOKEN_VAR);
    let token = match (given, &set) {
        (Some(t), _) => Some(t),
        (None, None) => return Ok(None),
        (None, Some(t)) => t.to_str(),
    };
    match token {
        Some(t) if crate::mcp::fit(t) => Ok(Some(t.to_string())),
        _ => Err(Refused::Unauthorized),
    }
}

/// Sends `body` to `path` at `addr`, and gives the status and the body
/// of the reply. `given` is the token to send, in place of the one in
/// the environment.
pub(crate) fn post(
    addr: SocketAddr,
    path: &str,
    body: &str,
    given: Option<&str>,
) -> Result<(u16, String), Refused> {
    let token = token(given)?;
    let gone = |_| Refused::Unreachable;
    let mut stream = TcpStream::connect_timeout(&addr, CONNECT).map_err(gone)?;
    // The token is for a loopback peer: asked of the socket, not of
    // the address that was written.
    if !stream.peer_addr().map_err(gone)?.ip().is_loopback() {
        return Err(Refused::Unreachable);
    }
    stream.set_write_timeout(Some(PATIENCE)).map_err(gone)?;
    let mut head = format!(
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\nContent-Length: {}\r\n\
         Connection: close\r\n",
        body.len()
    );
    if let Some(token) = token {
        head.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    head.push_str("\r\n");
    // A server may refuse on the head alone and close; its reply is
    // still read, so a failure to send is not yet the end.
    let sent = stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body.as_bytes()));
    let reply = read_reply(&mut stream, Instant::now())?;
    match (parse(&reply, true), sent) {
        (Ok(Some(reply)), _) => Ok(reply),
        (Ok(None), Err(_)) => Err(Refused::Unreachable),
        (Ok(None), Ok(())) if reply.is_empty() => Err(Refused::Unreachable),
        (Ok(None), Ok(())) => Err(Refused::BadReply("it ended early".to_string())),
        (Err(why), _) => Err(Refused::BadReply(why)),
    }
}

/// The bytes of the reply: up to its end, the end of the connection,
/// or an error after some of it came.
fn read_reply(stream: &mut TcpStream, started: Instant) -> Result<Vec<u8>, Refused> {
    let mut reply = Vec::new();
    loop {
        let left = PATIENCE.saturating_sub(started.elapsed());
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
            return Err(Refused::Unreachable);
        }
        // Whole, or wrong in a way `post` finds again.
        if !more(stream, &mut reply)? || !matches!(parse(&reply, false), Ok(None)) {
            return Ok(reply);
        }
    }
}

/// Reads once into `reply`, and says whether more may come.
fn more(stream: &mut TcpStream, reply: &mut Vec<u8>) -> Result<bool, Refused> {
    let mut buf = [0u8; 8192];
    match stream.read(&mut buf) {
        Ok(0) => Ok(false),
        Ok(n) => {
            reply.extend_from_slice(&buf[..n]);
            Ok(true)
        }
        Err(e) => match e.kind() {
            ErrorKind::Interrupted => Ok(true),
            ErrorKind::WouldBlock | ErrorKind::TimedOut => Err(Refused::Unreachable),
            _ => Ok(false),
        },
    }
}

/// The status and the body of a reply; `None` while more of it is to
/// come (`ended` says none is); or why it is no reply that is read.
fn parse(reply: &[u8], ended: bool) -> Result<Option<(u16, String)>, String> {
    let Some(end) = reply.windows(4).position(|w| w == b"\r\n\r\n") else {
        if reply.len() > MAX_HEAD {
            return Err(format!("a head of more than {MAX_HEAD} bytes"));
        }
        return Ok(None);
    };
    if end + 4 > MAX_HEAD {
        return Err(format!("a head of more than {MAX_HEAD} bytes"));
    }
    let Ok(head) = std::str::from_utf8(&reply[..end]) else {
        return Err("a head that is not text".to_string());
    };
    let (status, length) = head_of(head)?;
    let body = &reply[end + 4..];
    let too_long = || Err(format!("a body of more than {MAX_MESSAGE} bytes"));
    let body = match length {
        Some(n) if n > MAX_MESSAGE => return too_long(),
        Some(n) if body.len() < n => return Ok(None),
        Some(n) => &body[..n],
        None if body.len() > MAX_MESSAGE => return too_long(),
        None if !ended => return Ok(None),
        None => body,
    };
    match std::str::from_utf8(body) {
        Ok(body) => Ok(Some((status, body.to_string()))),
        Err(_) => Err("a body that is not text".to_string()),
    }
}

/// The status a head starts with, and the length of the body it
/// names, if it names one.
fn head_of(head: &str) -> Result<(u16, Option<usize>), String> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (version, status) = (first.next().unwrap_or_default(), first.next());
    let status = status.and_then(|s| s.parse::<u16>().ok());
    let Some(status) = status.filter(|s| version.starts_with("HTTP/1.") && (200..600).contains(s))
    else {
        return Err("a first line that is not a status of HTTP/1".to_string());
    };
    let mut length = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            return Err("a header line with no colon".to_string());
        };
        if let Some(n) = header(&name.to_ascii_lowercase(), value.trim())? {
            if length.is_some_and(|l| l != n) {
                return Err("a `Content-Length` that is no one length".to_string());
            }
            length = Some(n);
        }
    }
    Ok((status, length))
}

/// The length a header line names, if it is `Content-Length`; or why
/// a reply with this line is not read.
fn header(name: &str, value: &str) -> Result<Option<usize>, String> {
    match name {
        "transfer-encoding" => Err("a chunked body, which is not read".to_string()),
        "content-type" if value.to_ascii_lowercase().starts_with("text/event-stream") => {
            Err("a stream of events, which is not read".to_string())
        }
        "content-length" => match value.parse::<usize>() {
            Ok(n) => Ok(Some(n)),
            Err(_) => Err("a `Content-Length` that is no one length".to_string()),
        },
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(reply: &str) -> Result<Option<(u16, String)>, String> {
        parse(reply.as_bytes(), true)
    }

    #[test]
    fn a_reply_is_its_status_and_its_body() {
        let ok = Ok(Some((200, "{}".to_string())));
        assert_eq!(whole("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}"), ok);
        assert_eq!(
            whole("HTTP/1.1 200 OK\r\ncontent-length:2\r\n\r\n{}more"),
            ok
        );
        assert_eq!(whole("HTTP/1.0 200\r\n\r\n{}"), ok);
        let two = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Length: 2\r\n\r\n{}";
        assert_eq!(whole(two), ok);
        let refused = whole("HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(refused, Ok(Some((401, String::new()))));
    }

    #[test]
    fn a_reply_that_is_not_all_there_is_waited_for() {
        assert_eq!(parse(b"", false), Ok(None));
        assert_eq!(parse(b"HTTP/1.1 200 OK\r\nContent-Le", false), Ok(None));
        let part = b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\n{}";
        assert_eq!(parse(part, false), Ok(None));
        assert_eq!(parse(part, true), Ok(None));
        // With no length the body ends when the connection does.
        assert_eq!(parse(b"HTTP/1.1 200 OK\r\n\r\n{}", false), Ok(None));
    }

    #[test]
    fn a_reply_that_is_not_read_is_refused_with_the_reason() {
        let reason = |reply: &str| whole(reply).expect_err(reply);
        assert!(reason("garbage\r\n\r\n").contains("first line"));
        assert!(reason("HTTP/2 200\r\n\r\n").contains("first line"));
        assert!(reason("HTTP/1.1 abc\r\n\r\n").contains("first line"));
        assert!(reason("HTTP/1.1 100 Continue\r\n\r\n").contains("first line"));
        assert!(reason("HTTP/1.1 600\r\n\r\n").contains("first line"));
        assert!(reason("HTTP/1.1 200 OK\r\nnothing\r\n\r\n").contains("colon"));
        let chunked = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n";
        assert!(reason(chunked).contains("chunked"));
        let events = "HTTP/1.1 200 OK\r\nContent-Type: Text/Event-Stream\r\n\r\n";
        assert!(reason(events).contains("stream of events"));
        for length in ["x", "-1", "1\r\nContent-Length: 2"] {
            let reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n{{}}");
            assert!(reason(&reply).contains("no one length"), "{length}");
        }
        let long = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
            MAX_MESSAGE + 1
        );
        assert!(reason(&long).contains("a body of more"));
        let mut bytes = b"HTTP/1.1 200 OK\r\n\r\n".to_vec();
        bytes.resize(bytes.len() + MAX_MESSAGE + 1, b' ');
        assert!(parse(&bytes, false)
            .expect_err("long")
            .contains("a body of more"));
        assert_eq!(
            parse(b"HTTP/1.1 200 OK\r\n\r\n\xff", true),
            Err("a body that is not text".to_string())
        );
        assert_eq!(
            parse(b"HTTP/1.1 200 \xff\r\n\r\n", true),
            Err("a head that is not text".to_string())
        );
    }

    #[test]
    fn a_head_has_a_longest_length() {
        let pad = |n: usize| format!("HTTP/1.1 200 OK\r\nX: {}\r\n\r\n", "a".repeat(n));
        let over = MAX_HEAD - pad(0).len();
        assert_eq!(whole(&pad(over)), Ok(Some((200, String::new()))));
        assert!(whole(&pad(over + 1))
            .expect_err("long")
            .contains("a head of more"));
        let endless = vec![b'a'; MAX_HEAD + 1];
        assert!(parse(&endless, false)
            .expect_err("long")
            .contains("a head of more"));
        assert_eq!(parse(&endless[..MAX_HEAD], false), Ok(None));
    }
}
