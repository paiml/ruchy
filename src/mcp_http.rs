//! The streamable HTTP transport of `ruchy serve --http`.
//!
//! One JSON-RPC message is the body of a `POST /mcp`, and its answer is
//! the body of the reply (`200`), or there is none (`202`) when the
//! message is not a request. The server keeps no session and opens no
//! stream of its own: `GET` and `DELETE` are answered `405`, which the
//! protocol allows. Every connection carries one request and is closed.
//!
//! Who may call:
//! - The listener binds a loopback address only (`bind`); this build
//!   has no TLS, so no other address is served.
//! - Every request carries `Authorization: Bearer <token>`; the token
//!   is compared in time that does not depend on where it differs.
//! - `Host`, and `Origin` when a browser sends it, must name a loopback
//!   host, so a page of another site cannot reach the server through a
//!   name that resolves to this machine.
//!
//! Limits: `MAX_HEAD` bytes of request line and headers, a body of
//! `mcp::MAX_MESSAGE` bytes, `Limits::patience` for a whole request to
//! arrive and again for its answer to be taken, `Limits::workers` threads each with an interpreter state of
//! its own, and `Limits::waiting` accepted connections in line; one
//! more is answered `503` at once.

use crate::ir::Module;
use crate::mcp::{Session, Tool, MAX_MESSAGE};
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, TrySendError};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The most bytes of a request line and its headers.
pub const MAX_HEAD: usize = 16 << 10;
/// The fewest bytes of a token.
pub const MIN_TOKEN: usize = 16;
/// The variable a token is read from.
pub const TOKEN_VAR: &str = "RUCHY_MCP_TOKEN";
/// Stack of a worker, as `stack::deep` gives a pass. Only the pages
/// touched are used.
const STACK: usize = 256 << 20;

/// The bounds of a server.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Threads that answer requests.
    pub workers: usize,
    /// Accepted connections that may wait for a thread.
    pub waiting: usize,
    /// The longest a whole request may take to arrive, and the longest
    /// its answer may take to be taken.
    pub patience: Duration,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            workers: 8,
            waiting: 64,
            patience: Duration::from_secs(10),
        }
    }
}

/// A listener on `addr`, which is a loopback address and a port
/// written in numbers. A name is not looked up: what it resolves to is
/// not known here.
pub fn bind(addr: &str) -> Result<TcpListener, String> {
    let Ok(at) = addr.parse::<SocketAddr>() else {
        return Err(format!(
            "`{addr}` is not an address and a port in numbers, as in 127.0.0.1:8080"
        ));
    };
    if !at.ip().is_loopback() {
        return Err(format!(
            "`{addr}` is not a loopback address, and this build serves no other"
        ));
    }
    TcpListener::bind(at).map_err(|e| format!("{addr}: {e}"))
}

/// The token to ask for: the one given, if it is fit to be one, or a
/// new one (and `true`) when none is given.
pub fn token(given: Option<String>) -> Result<(String, bool), String> {
    match given {
        None => fresh().map(|t| (t, true)),
        Some(t) if t.len() < MIN_TOKEN => Err(format!(
            "the token in {TOKEN_VAR} has fewer than {MIN_TOKEN} bytes"
        )),
        Some(t) if !t.bytes().all(|b| b.is_ascii_graphic()) => Err(format!(
            "the token in {TOKEN_VAR} is not visible ASCII without spaces"
        )),
        Some(t) => Ok((t, false)),
    }
}

/// 32 bytes from the system, in hexadecimal.
fn fresh() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    let read = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes));
    if read.is_err() {
        return Err(format!(
            "no token could be made here; set one in {TOKEN_VAR}"
        ));
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Whether `given` is `token`, in time that depends on the length of
/// `given` only. The token is the secret and what a request gives is
/// public: this is `secret.matches` of the language, by the one
/// function that built-in runs. No token is the empty text.
fn same(given: &[u8], token: &[u8]) -> bool {
    !token.is_empty() && crate::io::same(token, given)
}

/// What is sent back for one request.
#[derive(Debug, PartialEq)]
struct Answer {
    status: u16,
    reason: &'static str,
    /// Header lines of this answer alone, each ended.
    extra: std::borrow::Cow<'static, str>,
    json: bool,
    body: String,
}

fn refuse(status: u16, reason: &'static str, why: &str) -> Answer {
    Answer {
        status,
        reason,
        extra: std::borrow::Cow::Borrowed(""),
        json: false,
        body: format!("{why}\n"),
    }
}

impl Answer {
    fn bytes(&self) -> Vec<u8> {
        let kind = if self.json {
            "application/json"
        } else {
            "text/plain; charset=utf-8"
        };
        format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n{}\r\n{}",
            self.status,
            self.reason,
            self.body.len(),
            self.extra,
            self.body
        )
        .into_bytes()
    }
}

/// A request line and its headers.
#[derive(Debug)]
struct Head {
    method: String,
    target: String,
    /// Names in lower case.
    headers: Vec<(String, String)>,
}

impl Head {
    /// The value of the header `name`, which may be there once.
    fn one(&self, name: &str) -> Result<Option<&str>, Answer> {
        let mut found = self.headers.iter().filter(|h| h.0 == name);
        match (found.next(), found.next()) {
            (first, None) => Ok(first.map(|h| h.1.as_str())),
            _ => Err(refuse(
                400,
                "Bad Request",
                &format!("`{name}` is given twice"),
            )),
        }
    }
}

fn bad(why: &str) -> Answer {
    refuse(400, "Bad Request", why)
}

/// The head in `text`, which is all before the empty line.
fn head_of(text: &str) -> Result<Head, Answer> {
    let mut lines = text.split("\r\n");
    let first = lines.next().unwrap_or("");
    let parts: Vec<&str> = first.split(' ').collect();
    let [method, target, version] = parts[..] else {
        return Err(bad(
            "the request line is not a method, a path and a version",
        ));
    };
    if version != "HTTP/1.1" {
        let why = "only HTTP/1.1 is spoken";
        return Err(refuse(505, "HTTP Version Not Supported", why));
    }
    let mut headers = Vec::new();
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            return Err(bad("a header line has no `:`"));
        };
        let named = !name.is_empty() && name.bytes().all(|b| b.is_ascii_graphic());
        if !named {
            return Err(bad("a header name is empty or has a space"));
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
    }
    Ok(Head {
        method: method.to_string(),
        target: target.to_string(),
        headers,
    })
}

/// Whether `host` (a `Host` value, or what follows `//` in an origin)
/// names this machine itself, with or without a port.
fn loopback_host(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        Some(rest) => match rest.split_once(']') {
            Some((inside, port)) if port_ok(port) => inside,
            _ => return false,
        },
        None => match host.split_once(':') {
            Some((name, port)) if port_ok(&format!(":{port}")) => name,
            Some(_) => return false,
            None => host,
        },
    };
    name.eq_ignore_ascii_case("localhost")
        || name
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Whether `port` is empty or `:` and digits.
fn port_ok(port: &str) -> bool {
    match port.strip_prefix(':') {
        None => port.is_empty(),
        Some(digits) => !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()),
    }
}

/// Refuses a request that does not come to this machine by its own
/// name, or comes from a page of another site.
fn from_here(head: &Head) -> Result<(), Answer> {
    let forbidden = |why| refuse(403, "Forbidden", why);
    match head.one("host")? {
        Some(host) if loopback_host(host) => {}
        Some(_) => return Err(forbidden("`Host` is not a loopback host")),
        None => return Err(bad("no `Host`")),
    }
    let Some(origin) = head.one("origin")? else {
        return Ok(());
    };
    let host = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    if host.is_some_and(loopback_host) {
        Ok(())
    } else {
        Err(forbidden("`Origin` is not a loopback host"))
    }
}

/// Refuses a request without the token.
fn allowed(head: &Head, token: &str) -> Result<(), Answer> {
    let given = head.one("authorization")?;
    let given = given.and_then(|v| v.strip_prefix("Bearer "));
    if given.is_some_and(|g| same(g.as_bytes(), token.as_bytes())) {
        return Ok(());
    }
    Err(Answer {
        extra: std::borrow::Cow::Borrowed("WWW-Authenticate: Bearer\r\n"),
        ..refuse(401, "Unauthorized", "a bearer token is needed")
    })
}

/// The length of the body of a request this server answers.
fn length(head: &Head) -> Result<usize, Answer> {
    if head.target != "/mcp" {
        return Err(refuse(404, "Not Found", "the server is at /mcp"));
    }
    if head.method != "POST" {
        return Err(Answer {
            extra: std::borrow::Cow::Borrowed("Allow: POST\r\n"),
            ..refuse(405, "Method Not Allowed", "only POST is answered")
        });
    }
    if head.one("transfer-encoding")?.is_some() {
        let why = "a body is sent whole, with `Content-Length`";
        return Err(refuse(501, "Not Implemented", why));
    }
    let kind = head.one("content-type")?.unwrap_or("");
    let kind = kind.split(';').next().unwrap_or("").trim();
    if !kind.eq_ignore_ascii_case("application/json") {
        let why = "the body is `application/json`";
        return Err(refuse(415, "Unsupported Media Type", why));
    }
    let Some(length) = head.one("content-length")? else {
        return Err(refuse(411, "Length Required", "no `Content-Length`"));
    };
    let digits = !length.is_empty() && length.bytes().all(|b| b.is_ascii_digit());
    match length.parse::<usize>() {
        Ok(n) if digits && n <= MAX_MESSAGE => Ok(n),
        Ok(_) | Err(_) if digits => {
            let why = format!("a body of more than {MAX_MESSAGE} bytes");
            Err(refuse(413, "Content Too Large", &why))
        }
        _ => Err(bad("`Content-Length` is not a number")),
    }
}

/// Where the empty line that ends a head starts.
fn head_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|w| w == b"\r\n\r\n")
}

/// Reads a head from `stream`: its text, and what was read past it.
fn read_head(stream: &mut dyn Read) -> Result<(String, Vec<u8>), Answer> {
    let mut read = Vec::new();
    let mut part = [0u8; 2048];
    let end = loop {
        let end = head_end(&read);
        // The limit is on the head itself, however it was cut into
        // reads: an end found past the limit is past the limit.
        if end.map_or(read.len(), |end| end + 4) > MAX_HEAD {
            let why = format!("more than {MAX_HEAD} bytes before the body");
            return Err(refuse(431, "Request Header Fields Too Large", &why));
        }
        if let Some(end) = end {
            break end;
        }
        match stream.read(&mut part) {
            Ok(0) => return Err(bad("the request ends before its headers do")),
            Ok(n) => read.extend_from_slice(&part[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(refuse(408, "Request Timeout", "the request did not come")),
        }
    };
    let rest = read.split_off(end + 4);
    read.truncate(end);
    match String::from_utf8(read) {
        Ok(text) => Ok((text, rest)),
        Err(_) => Err(bad("the headers are not text")),
    }
}

/// Reads the `length` bytes of a body, of which `rest` is the start.
fn read_body(stream: &mut dyn Read, mut rest: Vec<u8>, length: usize) -> Result<Vec<u8>, Answer> {
    if rest.len() > length {
        return Err(bad("more is sent than `Content-Length` says"));
    }
    let had = rest.len();
    rest.resize(length, 0);
    match stream.read_exact(&mut rest[had..]) {
        Ok(()) => Ok(rest),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
            Err(bad("the body ends before `Content-Length` says"))
        }
        Err(_) => Err(refuse(408, "Request Timeout", "the body did not come")),
    }
}

/// The answer to the request on `stream`.
fn exchange<S: Read + Write>(session: &Session, token: &str, stream: &mut S) -> Answer {
    let asked = || -> Result<Answer, Answer> {
        let (text, rest) = read_head(stream)?;
        let head = head_of(&text)?;
        from_here(&head)?;
        allowed(&head, token)?;
        let length = length(&head)?;
        let waits = head.one("expect")?;
        if waits.is_some_and(|e| e.eq_ignore_ascii_case("100-continue")) {
            // If this is not sent the body does not come, and the read
            // below says so.
            let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        }
        let sid = match head.one("mcp-session-id")? {
            Some(s)
                if !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_graphic()) =>
            {
                s.to_string()
            }
            Some(_) => return Err(bad("`Mcp-Session-Id` is invalid")),
            None => "ruchy-1".to_string(),
        };
        let body = read_body(stream, rest, length)?;
        Ok(match session.answer(&body) {
            Some(body) => Answer {
                status: 200,
                reason: "OK",
                extra: std::borrow::Cow::Owned(format!("Mcp-Session-Id: {sid}\r\n")),
                json: true,
                body,
            },
            None => Answer {
                body: String::new(),
                ..refuse(202, "Accepted", "")
            },
        })
    };
    let mut asked = asked;
    asked().unwrap_or_else(|refused| refused)
}

/// Sends `answer` and ends the connection. A peer that is gone is not
/// an error: there is no one left to tell.
fn send(stream: &mut dyn Write, answer: &Answer) {
    let _ = stream.write_all(&answer.bytes());
    let _ = stream.flush();
}

/// A connection with one length of time for all that is read from it,
/// or all that is written to it, from when this is made. A peer that
/// sends a byte now and then is given up when the time is over; a
/// limit on each read alone would never end for it.
struct Hurried<'s> {
    stream: &'s TcpStream,
    started: Instant,
    patience: Duration,
}

impl<'s> Hurried<'s> {
    fn new(stream: &'s TcpStream, patience: Duration) -> Hurried<'s> {
        Hurried {
            stream,
            started: Instant::now(),
            patience,
        }
    }

    /// The time left, or the error of a read or write that is too late.
    fn left(&self) -> std::io::Result<Duration> {
        let left = self.patience.saturating_sub(self.started.elapsed());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        Ok(left)
    }
}

impl Read for Hurried<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.stream.set_read_timeout(Some(self.left()?))?;
        self.stream.read(buf)
    }
}

impl Write for Hurried<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.stream.set_write_timeout(Some(self.left()?))?;
        self.stream.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.stream.flush()
    }
}

/// Answers connections from `line` until it is closed.
fn worker(
    module: &Module,
    tools: &[Tool],
    token: &str,
    patience: Duration,
    line: &Mutex<Receiver<TcpStream>>,
) {
    let Ok(session) = Session::new(module, tools) else {
        return;
    };
    loop {
        let next = line.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let Ok(stream) = next else {
            return;
        };
        let answer = exchange(&session, token, &mut Hurried::new(&stream, patience));
        send(&mut Hurried::new(&stream, patience), &answer);
        let _ = stream.shutdown(Shutdown::Write);
    }
}

/// Tells a connection there is no room for it.
fn busy(mut stream: TcpStream) {
    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
    let answer = Answer {
        extra: std::borrow::Cow::Borrowed("Retry-After: 1\r\n"),
        ..refuse(503, "Service Unavailable", "every thread is busy")
    };
    send(&mut stream, &answer);
    let _ = stream.shutdown(Shutdown::Write);
}

/// Serves the tools of the module to the connections of `listener`,
/// which `bind` gave, until `stop` is set and one more connection has
/// come. `tools` are those `mcp::tool_of` gave for the module.
pub fn serve(
    module: &Module,
    tools: &[Tool],
    listener: &TcpListener,
    token: &str,
    limits: Limits,
    stop: &AtomicBool,
) -> Result<(), String> {
    // What a worker could not start with is found here, once.
    crate::stack::deep(|| Session::new(module, tools).map(|_| ()))?;
    let (line_in, line_out) = sync_channel::<TcpStream>(limits.waiting);
    let line_out = Mutex::new(line_out);
    std::thread::scope(|scope| {
        let line_in = line_in;
        let mut started = 0;
        for _ in 0..limits.workers {
            let made = std::thread::Builder::new()
                .stack_size(STACK)
                .spawn_scoped(scope, || {
                    worker(module, tools, token, limits.patience, &line_out);
                });
            started += usize::from(made.is_ok());
        }
        if started == 0 {
            return Err("no thread could be started to answer requests".to_string());
        }
        for stream in listener.incoming() {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            match stream.map(|s| line_in.try_send(s)) {
                Ok(Ok(())) => {}
                Ok(Err(TrySendError::Full(stream))) => busy(stream),
                Ok(Err(TrySendError::Disconnected(_))) => break,
                // Out of descriptors, or the peer left: wait, not spin.
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        Ok(())
    })
}
