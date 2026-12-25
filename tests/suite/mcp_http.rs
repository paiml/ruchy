//! `ruchy serve --http`: the tools over HTTP on a loopback address,
//! with a token. Spec R8: list, call, refusal without a token and with
//! a wrong one, refusal of an address that is not loopback, and 32
//! requests at once.

use ruchy::cli::{serve_on, REJECTED};
use ruchy::json::{read, Json};
use ruchy::mcp::PARSE;
use ruchy::mcp_http::{bind, token, Limits, MAX_HEAD, MIN_TOKEN};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

const TOOLS: &str = "\
tool def add (a b : Int) : Int := a + b
tool def greet (s : Str) : Str := s
";
const TOKEN: &str = "a-token-of-these-tests";

/// The file of the tools, written once by each process.
fn tools() -> &'static str {
    static FILE: OnceLock<String> = OnceLock::new();
    FILE.get_or_init(|| {
        let name = format!("http-tools-{}.ruchy", std::process::id());
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        std::fs::write(&path, TOOLS).unwrap_or_else(|e| panic!("{e}"));
        path.to_string_lossy().into_owned()
    })
}

/// A server of the tools on a thread, stopped when dropped.
struct Server {
    at: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<bool>>,
}

/// The limits of a server of these tests. Each thread of a server
/// reserves a 256 MB stack, and the tests run side by side under a
/// limit on address space, so a test asks for no more than it uses.
fn few(workers: usize) -> Limits {
    Limits {
        workers,
        ..Limits::default()
    }
}

fn server(limits: Limits) -> Server {
    let listener = bind("127.0.0.1:0").expect("a loopback port");
    let at = listener.local_addr().expect("its address");
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let thread = std::thread::spawn(move || {
        let ended = serve_on(tools(), &listener, TOKEN, limits, &flag, |_| {});
        // Said here, since a test that fails for want of a server
        // fails far from the reason.
        if let Err(why) = &ended {
            eprintln!("the server ended: {why:?}");
        }
        ended.is_ok()
    });
    Server {
        at,
        stop,
        thread: Some(thread),
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // One more connection lets the server see the flag.
        drop(TcpStream::connect(self.at));
        let ended = self.thread.take().map(JoinHandle::join);
        if !std::thread::panicking() {
            assert!(matches!(ended, Some(Ok(true))), "the server ends well");
        }
    }
}

/// What the server sends back for these bytes: all of it, as text.
fn raw(at: SocketAddr, request: &[u8]) -> String {
    let mut stream = TcpStream::connect(at).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .expect("a timeout");
    // A refusal can come before all is written; that is not a failure.
    let _ = stream.write_all(request);
    let mut back = Vec::new();
    let _ = stream.read_to_end(&mut back);
    String::from_utf8(back).expect("the reply is text")
}

/// The status and the body of a reply.
fn parts(reply: &str) -> (u16, &str) {
    let (head, body) = reply.split_once("\r\n\r\n").expect("a head and a body");
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok());
    (status.expect("a status"), body)
}

/// A request with these header lines after the request line.
fn request(line: &str, headers: &[&str], body: &str) -> Vec<u8> {
    let mut text = format!("{line}\r\n");
    for h in headers {
        text.push_str(h);
        text.push_str("\r\n");
    }
    text.push_str("\r\n");
    text.push_str(body);
    text.into_bytes()
}

fn auth() -> String {
    format!("Authorization: Bearer {TOKEN}")
}

/// A well-formed `POST /mcp` of `body` with this `Authorization` line,
/// if any.
fn post_as(at: SocketAddr, authorization: Option<&str>, body: &str) -> (u16, String) {
    let length = format!("Content-Length: {}", body.len());
    let mut headers = vec!["Host: 127.0.0.1", "Content-Type: application/json", &length];
    headers.extend(authorization);
    let reply = raw(at, &request("POST /mcp HTTP/1.1", &headers, body));
    let (status, body) = parts(&reply);
    (status, body.to_string())
}

/// The JSON answer to a message sent with the token.
fn post(at: SocketAddr, body: &str) -> Json {
    let (status, back) = post_as(at, Some(&auth()), body);
    assert_eq!(status, 200, "{back}");
    read(&back).expect("the answer is JSON")
}

fn call(id: usize, a: i64, b: i64) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"add","arguments":{{"a":{a},"b":{b}}}}}}}"#
    )
}

/// The `structuredContent.result` of an answer to a call.
fn result(answer: &Json) -> Option<&Json> {
    answer
        .get("result")?
        .get("structuredContent")?
        .get("result")
}

#[test]
fn the_tools_are_listed_and_one_is_called() {
    let s = server(few(2));
    let hello = post(
        s.at,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#,
    );
    let version = hello.get("result").and_then(|r| r.get("protocolVersion"));
    assert_eq!(version.and_then(Json::as_str), Some("2025-06-18"));
    let list = post(s.at, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
    let Some(Json::Array(listed)) = list.get("result").and_then(|r| r.get("tools")) else {
        panic!("no list of tools: {}", list.write());
    };
    let names: Vec<_> = listed
        .iter()
        .map(|t| t.get("name").and_then(Json::as_str))
        .collect();
    assert_eq!(names, [Some("add"), Some("greet")]);
    let sum = post(s.at, &call(3, 40, 2));
    assert_eq!(result(&sum), Some(&Json::Int(42)));
    assert_eq!(sum.get("id"), Some(&Json::Int(3)));
}

#[test]
fn a_request_without_the_token_is_refused_and_no_tool_runs() {
    let s = server(few(2));
    let wrong = "Authorization: Bearer a-token-of-these-testz";
    let short = format!("Authorization: Bearer {}", &TOKEN[..TOKEN.len() - 1]);
    let long = format!("Authorization: Bearer {TOKEN}x");
    let twice_it = format!("Authorization: Bearer {TOKEN}{TOKEN}");
    let basic = format!("Authorization: Basic {TOKEN}");
    let lower = format!("Authorization: bearer {TOKEN}");
    let bare = format!("Authorization: {TOKEN}");
    let spaced = format!("Authorization: Bearer  {TOKEN}");
    for authorization in [
        None,
        Some(wrong),
        Some(short.as_str()),
        Some(long.as_str()),
        Some(twice_it.as_str()),
        Some(basic.as_str()),
        Some(lower.as_str()),
        Some(bare.as_str()),
        Some(spaced.as_str()),
        Some("Authorization: Bearer "),
        Some("Authorization:"),
    ] {
        let (status, body) = post_as(s.at, authorization, &call(1, 1, 2));
        assert_eq!(status, 401, "{authorization:?}");
        assert_eq!(body, "a bearer token is needed\n", "{authorization:?}");
    }
    // The refusal says how to ask, and says so before the path, the
    // method or the body is looked at.
    let length = "Content-Length: 0";
    let reply = raw(
        s.at,
        &request("GET /other HTTP/1.1", &["Host: 127.0.0.1", length], ""),
    );
    assert!(
        reply.starts_with("HTTP/1.1 401 Unauthorized\r\n"),
        "{reply}"
    );
    assert!(
        reply.contains("\r\nWWW-Authenticate: Bearer\r\n"),
        "{reply}"
    );
    // The token given twice is not the token given.
    let both = [
        "Host: 127.0.0.1",
        &auth(),
        &auth(),
        "Content-Type: application/json",
        "Content-Length: 2",
    ];
    let reply = raw(s.at, &request("POST /mcp HTTP/1.1", &both, "{}"));
    assert_eq!(parts(&reply), (400, "`authorization` is given twice\n"));
    // And with it the same request is answered.
    assert_eq!(result(&post(s.at, &call(1, 1, 2))), Some(&Json::Int(3)));
}

#[test]
fn an_address_that_is_not_loopback_is_refused() {
    for addr in ["0.0.0.0:0", "192.0.2.1:8080", "[::]:0", "[2001:db8::1]:80"] {
        let refused = bind(addr).expect_err(addr);
        let want = format!("`{addr}` is not a loopback address, and this build serves no other");
        assert_eq!(refused, want);
    }
    // A name is not looked up, so it cannot turn out to be elsewhere.
    for addr in ["localhost:0", "example.com:80", "127.0.0.1", "", ":80"] {
        let refused = bind(addr).expect_err(addr);
        let want =
            format!("`{addr}` is not an address and a port in numbers, as in 127.0.0.1:8080");
        assert_eq!(refused, want);
    }
    let bound = bind("127.0.0.1:0").expect("loopback is served");
    assert!(bound.local_addr().expect("an address").ip().is_loopback());
    assert!(bind("127.8.9.10:0").is_ok(), "all of 127/8 is loopback");
}

#[test]
fn thirty_two_requests_at_once_are_each_answered() {
    let s = server(few(4));
    let at = s.at;
    let asked: Vec<_> = (0..32i64)
        .map(|i| {
            std::thread::spawn(move || {
                let id = usize::try_from(i).expect("an id");
                let answer = post(at, &call(id, i * 1000, i));
                (i, answer)
            })
        })
        .collect();
    for thread in asked {
        let (i, answer) = thread.join().expect("a request");
        assert_eq!(result(&answer), Some(&Json::Int(i * 1001)), "request {i}");
        assert_eq!(answer.get("id"), Some(&Json::Int(i)), "request {i}");
    }
}

#[test]
fn a_request_that_is_not_a_post_of_json_to_mcp_is_refused() {
    let s = server(few(2));
    let a = auth();
    let host = "Host: 127.0.0.1";
    let json = "Content-Type: application/json";
    let two = "Content-Length: 2";
    let huge = "Content-Length: 4194305";
    let past = "Content-Length: 99999999999999999999999999";
    let many = format!("X-Pad: {}", "x".repeat(MAX_HEAD));
    let cases: Vec<(&str, Vec<&str>, &str, u16, &str)> = vec![
        (
            "GET /mcp HTTP/1.1",
            vec![host, &a],
            "",
            405,
            "only POST is answered\n",
        ),
        (
            "DELETE /mcp HTTP/1.1",
            vec![host, &a],
            "",
            405,
            "only POST is answered\n",
        ),
        (
            "POST / HTTP/1.1",
            vec![host, &a, json, two],
            "{}",
            404,
            "the server is at /mcp\n",
        ),
        (
            "POST /mcp/ HTTP/1.1",
            vec![host, &a, json, two],
            "{}",
            404,
            "the server is at /mcp\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, &a, two],
            "{}",
            415,
            "the body is `application/json`\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, &a, "Content-Type: text/plain", two],
            "{}",
            415,
            "the body is `application/json`\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, &a, json],
            "",
            411,
            "no `Content-Length`\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, &a, json, huge],
            "",
            413,
            "a body of more than 4194304 bytes\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, &a, json, past],
            "",
            413,
            "a body of more than 4194304 bytes\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, &a, json, "Content-Length: +2"],
            "{}",
            400,
            "`Content-Length` is not a number\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, &a, json, "Content-Length:"],
            "",
            400,
            "`Content-Length` is not a number\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, &a, json, two, two],
            "{}",
            400,
            "`content-length` is given twice\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, &a, json, "Transfer-Encoding: chunked"],
            "2\r\n{}\r\n0\r\n\r\n",
            501,
            "a body is sent whole, with `Content-Length`\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, &a, json, "Content-Length: 1"],
            "{}",
            400,
            "more is sent than `Content-Length` says\n",
        ),
        (
            "POST /mcp HTTP/1.0",
            vec![host, &a, json, two],
            "{}",
            505,
            "only HTTP/1.1 is spoken\n",
        ),
        (
            "POST /mcp",
            vec![host, &a],
            "",
            400,
            "the request line is not a method, a path and a version\n",
        ),
        (
            "POST  /mcp HTTP/1.1",
            vec![host, &a],
            "",
            400,
            "the request line is not a method, a path and a version\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, "no colon here"],
            "",
            400,
            "a header line has no `:`\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, "Bad Name: x"],
            "",
            400,
            "a header name is empty or has a space\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, ": x"],
            "",
            400,
            "a header name is empty or has a space\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![&a, json, two],
            "{}",
            400,
            "no `Host`\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, host, &a],
            "",
            400,
            "`host` is given twice\n",
        ),
        (
            "POST /mcp HTTP/1.1",
            vec![host, &a, &many],
            "",
            431,
            "more than 16384 bytes before the body\n",
        ),
    ];
    for (line, headers, body, status, why) in cases {
        let reply = raw(s.at, &request(line, &headers, body));
        assert_eq!(parts(&reply), (status, why), "{line} {headers:?}");
        assert!(reply.contains("\r\nConnection: close\r\n"), "{reply}");
    }
    let reply = raw(s.at, &request("GET /mcp HTTP/1.1", &[host, &a], ""));
    assert!(reply.contains("\r\nAllow: POST\r\n"), "{reply}");
    // Headers that are not text, and a request that ends early.
    let mut bytes = b"POST /mcp HTTP/1.1\r\nHost: \xff\r\n\r\n".to_vec();
    assert_eq!(
        parts(&raw(s.at, &bytes)),
        (400, "the headers are not text\n")
    );
    bytes.truncate(12);
    let mut stream = TcpStream::connect(s.at).expect("connect");
    stream.write_all(&bytes).expect("write");
    stream
        .shutdown(Shutdown::Write)
        .expect("the end of the request");
    let mut back = String::new();
    stream.read_to_string(&mut back).expect("a reply");
    assert_eq!(
        parts(&back),
        (400, "the request ends before its headers do\n")
    );
    // A body shorter than it says.
    let short = request(
        "POST /mcp HTTP/1.1",
        &[host, &a, json, "Content-Length: 9"],
        "{}",
    );
    let mut stream = TcpStream::connect(s.at).expect("connect");
    stream.write_all(&short).expect("write");
    stream
        .shutdown(Shutdown::Write)
        .expect("the end of the request");
    let mut back = String::new();
    stream.read_to_string(&mut back).expect("a reply");
    assert_eq!(
        parts(&back),
        (400, "the body ends before `Content-Length` says\n")
    );
}

#[test]
fn a_request_for_another_host_or_from_another_site_is_refused() {
    let s = server(few(2));
    let a = auth();
    let json = "Content-Type: application/json";
    let body = call(1, 1, 1);
    let length = format!("Content-Length: {}", body.len());
    let asked = |host: &str, origin: Option<&str>| {
        let mut headers = vec![host, &a, json, &length];
        headers.extend(origin);
        let reply = raw(s.at, &request("POST /mcp HTTP/1.1", &headers, &body));
        let (status, back) = parts(&reply);
        (status, back.to_string())
    };
    for host in [
        "Host: 127.0.0.1",
        "Host: 127.0.0.1:8080",
        "Host: localhost",
        "Host: LOCALHOST:1",
        "Host: [::1]",
        "Host: [::1]:8080",
        "Host: 127.1.2.3",
    ] {
        assert_eq!(asked(host, None).0, 200, "{host}");
    }
    for host in [
        "Host: example.com",
        "Host: example.com:80",
        "Host: 192.0.2.1",
        "Host: localhost.example.com",
        "Host: 127.0.0.1.example.com",
        "Host: localhost:",
        "Host: localhost:80a",
        "Host: [::1]x",
        "Host: [::1",
        "Host: [::2]",
        "Host: ::1",
        "Host:",
    ] {
        let want = (403, "`Host` is not a loopback host\n".to_string());
        assert_eq!(asked(host, None), want, "{host}");
    }
    let host = "Host: 127.0.0.1";
    for origin in [
        "Origin: http://localhost",
        "Origin: http://127.0.0.1:3000",
        "Origin: https://localhost:8443",
        "Origin: http://[::1]:1",
    ] {
        assert_eq!(asked(host, Some(origin)).0, 200, "{origin}");
    }
    for origin in [
        "Origin: http://example.com",
        "Origin: https://localhost.example.com",
        "Origin: null",
        "Origin: localhost",
        "Origin: file://localhost",
        "Origin: http://localhost/path",
        "Origin:",
    ] {
        let want = (403, "`Origin` is not a loopback host\n".to_string());
        assert_eq!(asked(host, Some(origin)), want, "{origin}");
    }
}

#[test]
fn a_message_that_is_not_a_request_and_a_body_that_is_not_text_are_answered() {
    let s = server(few(2));
    let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    assert_eq!(post_as(s.at, Some(&auth()), note), (202, String::new()));
    // What is wrong with a message is told as JSON-RPC tells it.
    let bad = post(s.at, "{");
    let code = bad.get("error").and_then(|e| e.get("code"));
    assert_eq!(code, Some(&Json::Int(PARSE)));
    let a = auth();
    let headers = [
        "Host: 127.0.0.1",
        a.as_str(),
        "Content-Type: application/json; charset=utf-8",
        "Content-Length: 2",
    ];
    let mut bytes = request("POST /mcp HTTP/1.1", &headers, "");
    bytes.extend_from_slice(b"\xff\xfe");
    let reply = raw(s.at, &bytes);
    let (status, body) = parts(&reply);
    assert_eq!(status, 200);
    let answer = read(body).expect("JSON");
    let message = answer.get("error").and_then(|e| e.get("message"));
    assert_eq!(message.and_then(Json::as_str), Some("not UTF-8"));
    assert!(
        reply.contains("\r\nContent-Type: application/json\r\n"),
        "{reply}"
    );
}

#[test]
fn a_body_may_come_after_its_head_and_after_being_waited_for() {
    let s = server(few(2));
    let body = call(7, 20, 22);
    let a = auth();
    let length = format!("Content-Length: {}", body.len());
    let headers = [
        "Host: 127.0.0.1",
        a.as_str(),
        "Content-Type: application/json",
        length.as_str(),
        "Expect: 100-continue",
    ];
    let mut stream = TcpStream::connect(s.at).expect("connect");
    let head = request("POST /mcp HTTP/1.1", &headers, "");
    stream.write_all(&head).expect("the head");
    let mut go = [0u8; 25];
    stream.read_exact(&mut go).expect("told to go on");
    assert_eq!(&go, b"HTTP/1.1 100 Continue\r\n\r\n");
    let (first, second) = body.as_bytes().split_at(10);
    stream.write_all(first).expect("a part");
    std::thread::sleep(Duration::from_millis(50));
    stream.write_all(second).expect("the rest");
    let mut back = String::new();
    stream.read_to_string(&mut back).expect("a reply");
    let (status, answer) = parts(&back);
    assert_eq!(status, 200);
    assert_eq!(result(&read(answer).expect("JSON")), Some(&Json::Int(42)));
}

#[test]
fn a_request_that_does_not_come_is_given_up() {
    let limits = Limits {
        patience: Duration::from_millis(200),
        ..few(2)
    };
    let s = server(limits);
    let mut stream = TcpStream::connect(s.at).expect("connect");
    stream.write_all(b"POST /mcp HTT").expect("a part");
    let mut back = String::new();
    stream.read_to_string(&mut back).expect("a reply");
    assert_eq!(parts(&back), (408, "the request did not come\n"));
    // The same for a body.
    let a = auth();
    let headers = [
        "Host: 127.0.0.1",
        a.as_str(),
        "Content-Type: application/json",
        "Content-Length: 5",
    ];
    let mut stream = TcpStream::connect(s.at).expect("connect");
    let head = request("POST /mcp HTTP/1.1", &headers, "{");
    stream.write_all(&head).expect("the head");
    let mut back = String::new();
    stream.read_to_string(&mut back).expect("a reply");
    assert_eq!(parts(&back), (408, "the body did not come\n"));
}

/// Sends `first`, then a byte of `more` every 20 ms for up to 10
/// seconds, and gives the reply and how long it took to come.
fn trickled(at: SocketAddr, first: &[u8], more: u8) -> (String, Duration) {
    let started = std::time::Instant::now();
    let mut stream = TcpStream::connect(at).expect("connect");
    // A server that never replies fails the test; it does not hang it.
    let wait = Some(Duration::from_secs(30));
    stream.set_read_timeout(wait).expect("a limit");
    stream.write_all(first).expect("the start");
    let mut sender = stream.try_clone().expect("a second handle");
    let sending = std::thread::spawn(move || {
        for _ in 0..500 {
            std::thread::sleep(Duration::from_millis(20));
            if sender.write_all(&[more]).is_err() {
                return;
            }
        }
    });
    // What came is kept even if the connection is then reset by a
    // byte sent after the server closed it.
    let mut back = Vec::new();
    let mut part = [0u8; 1024];
    while let Ok(n @ 1..) = stream.read(&mut part) {
        back.extend_from_slice(&part[..n]);
    }
    let took = started.elapsed();
    sending.join().expect("the sender");
    (String::from_utf8(back).expect("text"), took)
}

#[test]
fn a_request_sent_a_byte_at_a_time_is_given_up_when_its_time_is_over() {
    let limits = Limits {
        patience: Duration::from_millis(300),
        ..few(2)
    };
    let s = server(limits);
    // Each byte comes well inside the limit; the whole does not. With
    // the limit on each read alone, the reply comes after 10 seconds.
    let (back, took) = trickled(s.at, b"POST /mcp HTTP/1.1\r\nX-Slow: ", b'a');
    assert_eq!(parts(&back), (408, "the request did not come\n"));
    assert!(took < Duration::from_secs(5), "{took:?}");
    // The same for a body.
    let a = auth();
    let headers = [
        "Host: 127.0.0.1",
        a.as_str(),
        "Content-Type: application/json",
        "Content-Length: 100000",
    ];
    let head = request("POST /mcp HTTP/1.1", &headers, "");
    let (back, took) = trickled(s.at, &head, b' ');
    assert_eq!(parts(&back), (408, "the body did not come\n"));
    assert!(took < Duration::from_secs(5), "{took:?}");
    // The server still answers.
    assert_eq!(result(&post(s.at, &call(1, 2, 3))), Some(&Json::Int(5)));
}

#[test]
fn with_no_room_left_a_connection_is_told_so_at_once() {
    let limits = Limits {
        workers: 1,
        waiting: 1,
        patience: Duration::from_secs(20),
    };
    let s = server(limits);
    // The first connection holds the one thread: it is told to go on
    // with a body, which shows the thread has it, and sends none.
    let a = auth();
    let headers = [
        "Host: 127.0.0.1",
        a.as_str(),
        "Content-Type: application/json",
        "Content-Length: 2",
        "Expect: 100-continue",
    ];
    let mut first = TcpStream::connect(s.at).expect("connect");
    let head = request("POST /mcp HTTP/1.1", &headers, "");
    first.write_all(&head).expect("the head");
    let mut go = [0u8; 25];
    first.read_exact(&mut go).expect("told to go on");
    // The second waits, and the third has no room.
    let mut second = TcpStream::connect(s.at).expect("connect");
    let mut third = TcpStream::connect(s.at).expect("connect");
    let mut back = String::new();
    third.read_to_string(&mut back).expect("a reply");
    assert_eq!(parts(&back), (503, "every thread is busy\n"));
    assert!(back.contains("\r\nRetry-After: 1\r\n"), "{back}");
    // The one that waited is answered once the thread is free.
    first.write_all(b"{}").expect("the body");
    let mut back = String::new();
    first.read_to_string(&mut back).expect("a reply");
    assert_eq!(parts(&back).0, 200, "{back}");
    let body = call(1, 2, 2);
    let length = format!("Content-Length: {}", body.len());
    let headers = [
        "Host: 127.0.0.1",
        a.as_str(),
        "Content-Type: application/json",
        &length,
    ];
    let asked = request("POST /mcp HTTP/1.1", &headers, &body);
    second.write_all(&asked).expect("a request");
    let mut back = String::new();
    second.read_to_string(&mut back).expect("a reply");
    let (status, answer) = parts(&back);
    assert_eq!(status, 200, "{back}");
    assert_eq!(result(&read(answer).expect("JSON")), Some(&Json::Int(4)));
}

#[test]
fn a_token_is_long_enough_and_plain_or_is_made() {
    assert_eq!(MIN_TOKEN, 16);
    let fit = "0123456789abcdef".to_string();
    assert_eq!(token(Some(fit.clone())), Ok((fit, false)));
    assert_eq!(
        token(Some("0123456789abcde".to_string())),
        Err("the token in RUCHY_MCP_TOKEN has fewer than 16 bytes".to_string())
    );
    assert!(token(Some(String::new())).is_err());
    for unfit in ["0123456789 abcdef", "0123456789abcdef\n", "0123456789abcdé"] {
        assert_eq!(
            token(Some(unfit.to_string())),
            Err("the token in RUCHY_MCP_TOKEN is not visible ASCII without spaces".to_string()),
            "{unfit:?}"
        );
    }
    let (made, new) = token(None).expect("a token is made");
    let (again, _) = token(None).expect("a token is made");
    assert!(new);
    assert_eq!(made.len(), 64);
    assert!(made.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_ne!(made, again);
}

#[test]
fn a_program_that_cannot_be_served_is_rejected_before_anyone_is_told() {
    let listener = bind("127.0.0.1:0").expect("a port");
    let stop = AtomicBool::new(false);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let none = dir.join("http-none.ruchy");
    std::fs::write(&none, "def main : Int := 1\n").expect("a file");
    let wrong = dir.join("http-wrong.ruchy");
    std::fs::write(&wrong, "tool def f (a : Int) : Int := a + true\n").expect("a file");
    let absent = dir.join("http-absent.ruchy");
    for (file, starts) in [
        (&none, "no function is marked `tool`\n"),
        (&wrong, ""),
        (&absent, ""),
    ] {
        let file = file.to_string_lossy();
        let told = |_| panic!("no one is told of a server that is not there");
        let refused = serve_on(&file, &listener, TOKEN, Limits::default(), &stop, told);
        let (Err(why), status) = refused.expect_err("rejected") else {
            panic!("a reason");
        };
        assert_eq!(status, REJECTED);
        assert!(why.starts_with(&*file) && why.ends_with(starts), "{why}");
    }
}

/// The binary serving the tools at a free port, killed when dropped.
struct Child(std::process::Child);

impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn binary(addr: &str, token: Option<&str>) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ruchy"));
    command
        .args(["serve", "--http", addr, tools()])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("RUCHY_MCP_TOKEN");
    if let Some(token) = token {
        command.env("RUCHY_MCP_TOKEN", token);
    }
    command
}

#[test]
fn the_binary_says_where_it_serves_and_makes_a_token_when_given_none() {
    for given in [Some(TOKEN), None] {
        let mut child = Child(binary("127.0.0.1:0", given).spawn().expect("the binary"));
        let mut said = BufReader::new(child.0.stderr.take().expect("its standard error"));
        let mut line = String::new();
        said.read_line(&mut line).expect("where it serves");
        let at = line
            .strip_prefix("ruchy: serving at http://")
            .and_then(|l| l.strip_suffix("/mcp\n"))
            .unwrap_or_else(|| panic!("{line:?}"));
        let at: SocketAddr = at.parse().expect("an address");
        assert!(at.ip().is_loopback() && at.port() != 0);
        let token = match given {
            Some(token) => token.to_string(),
            None => {
                let mut line = String::new();
                said.read_line(&mut line).expect("the token");
                let made = line
                    .strip_prefix("ruchy: token ")
                    .and_then(|l| l.strip_suffix('\n'));
                made.unwrap_or_else(|| panic!("{line:?}")).to_string()
            }
        };
        let with = format!("Authorization: Bearer {token}");
        let (status, body) = post_as(at, Some(&with), &call(1, 2, 3));
        assert_eq!(status, 200, "{body}");
        assert_eq!(result(&read(&body).expect("JSON")), Some(&Json::Int(5)));
        assert_eq!(post_as(at, None, &call(1, 2, 3)).0, 401);
        let other = "Authorization: Bearer 0000000000000000000000000000000000000000000000000000000000000000";
        assert_eq!(post_as(at, Some(other), &call(1, 2, 3)).0, 401);
    }
}

#[test]
fn the_binary_rejects_an_address_or_a_token_it_will_not_serve_with() {
    let file = tools();
    for (addr, token, why) in [
        (
            "0.0.0.0:0",
            Some(TOKEN),
            "`0.0.0.0:0` is not a loopback address, and this build serves no other",
        ),
        (
            "localhost:8080",
            Some(TOKEN),
            "`localhost:8080` is not an address and a port in numbers, as in 127.0.0.1:8080",
        ),
        (
            "127.0.0.1:0",
            Some("short"),
            "the token in RUCHY_MCP_TOKEN has fewer than 16 bytes",
        ),
    ] {
        let ended = binary(addr, token).output().expect("the binary");
        assert_eq!(ended.status.code(), Some(i32::from(REJECTED)), "{addr}");
        let said = String::from_utf8(ended.stderr).expect("text");
        assert_eq!(said, format!("{file}: {why}\n"));
        assert!(ended.stdout.is_empty());
    }
}

/// A token that is no text is refused, as one that is too short is: without
/// it the server would make a token of its own, and say nothing.
#[cfg(unix)]
#[test]
fn a_token_that_is_no_text_is_refused() {
    use std::os::unix::ffi::OsStrExt;
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("http-token.ruchy");
    std::fs::write(&path, "tool def one : Int := 1\n").expect("a file");
    let mut serve = std::process::Command::new(env!("CARGO_BIN_EXE_ruchy"));
    serve.args(["serve", "--http", "127.0.0.1:0"]).arg(&path);
    let token = std::ffi::OsStr::from_bytes(b"0123456789abcdef\xff");
    let out = serve
        .env("RUCHY_MCP_TOKEN", token)
        .output()
        .expect("ruchy runs");
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    let said = "the token in RUCHY_MCP_TOKEN is not visible ASCII without spaces";
    assert!(err.contains(said), "{err}");
}
