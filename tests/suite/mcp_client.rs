//! A ruchy program calls an MCP tool as a function: a `tool def` whose
//! body is `tool "<address>"`. Each test runs the binary, since the
//! token is read from the environment; the server is `ruchy serve
//! --http` on a thread, or a listener that sends back fixed bytes.

use ruchy::cli::{run, serve_on, OK, REJECTED};
use ruchy::json::{read, Json};
use ruchy::mcp::{peer, BAD_PARAMS, ERR_FIRST, FAULT};
use ruchy::mcp_http::{bind, Limits};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

const TOKEN: &str = "a-token-of-these-tests";

const TYPES: &str = "\
type Shape := | Dot | Circle f64 | Rect f64 f64
type Pt := {x : Int, y : Int}
type E := | Empty | Small Int
";

/// What the server runs.
const SERVED: &str = "\
tool def add (a b : Int) : Int := a + b
tool def up (n : Nat) : Nat := n + 1
tool def half (x : f64) : f64 := x / 2.0
tool def neg (b : Bool) : Bool := !b
tool def greet (s : Str) : Str := s
tool def dot (a b : Vec f64 n) : f64 := sum (a * b)
tool def three (v : Vec Int 3) : Vec Int 3 := v
tool def pair (p : (Int, Str)) : (Int, Str) := p
tool def point (p : Pt) : Pt := p
tool def shape (s : Shape) : Shape := s
tool def opt (o : Option Int) : Option Int := o
tool def seven : Int := 7
tool def checked (n : Int) : Result Int E :=
  if n == 0 then Err Empty else if n < 10 then Err (Small n) else Ok n
tool def div (a b : Int) : Int := a / b
tool def wide (a : Int) : Str := \"text\"
";

/// A file holding `src`, in a directory of this process: a runner may give each test its own.
fn file(name: &str, src: &str) -> String {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("mcp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    let path = dir.join(name);
    std::fs::write(&path, src).unwrap_or_else(|e| panic!("{e}"));
    path.to_string_lossy().into_owned()
}

/// A server of `SERVED` on a thread, stopped when dropped.
struct Server {
    at: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<bool>>,
}

fn server() -> Server {
    let listener = bind("127.0.0.1:0").expect("a loopback port");
    let at = listener.local_addr().expect("its address");
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let served = file(
        &format!("served-{}.ruchy", at.port()),
        &format!("{TYPES}{SERVED}"),
    );
    // Each worker reserves a large stack, and the tests run side by
    // side under a limit on address space.
    let limits = Limits {
        workers: 2,
        ..Limits::default()
    };
    let thread = std::thread::spawn(move || {
        let ended = serve_on(&served, &listener, TOKEN, limits, &flag, |_| {});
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

/// The status, the output and the standard error of `ruchy <command>`
/// on this file, with this token in the environment, if any.
fn ruchy(command: &str, file: &str, token: Option<&str>) -> (u8, String, String) {
    let mut binary = Command::new(env!("CARGO_BIN_EXE_ruchy"));
    binary.args([command, file]).env_remove("RUCHY_MCP_TOKEN");
    if let Some(token) = token {
        binary.env("RUCHY_MCP_TOKEN", token);
    }
    let ran = binary.output().expect("the binary runs");
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).expect("text");
    let status = ran.status.code().expect("a status");
    (status as u8, text(ran.stdout), text(ran.stderr))
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// What `ruchy run` prints for this program, which must run.
fn gives_as(src: &str, token: Option<&str>) -> String {
    let name = format!("client-{}.ruchy", NEXT.fetch_add(1, Ordering::SeqCst));
    let (status, out, err) = ruchy("run", &file(&name, src), token);
    let trimmed = out.trim_end().to_string();
    let expected_status = if trimmed
        .lines()
        .last()
        .is_some_and(|line| line.starts_with("Err "))
    {
        REJECTED
    } else {
        OK
    };
    assert_eq!((status, err.as_str()), (expected_status, ""), "{src}");
    trimmed
}

fn gives(src: &str) -> String {
    gives_as(src, Some(TOKEN))
}

/// The declaration of a tool at `at` with this signature.
fn tool(at: SocketAddr, signature: &str) -> String {
    format!("tool def {signature} McpError := tool \"http://{at}/mcp\"\n")
}

/// The first compile-time error of a program, by the command line.
fn rejected(name: &str, src: &str) -> String {
    let args = ["check".to_string(), file(name, src)];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert_eq!(run(&args, &mut out, &mut err), REJECTED, "{src}");
    String::from_utf8(err).expect("text")
}

#[test]
fn a_program_calls_a_tool_as_a_function() {
    let server = server();
    let add = tool(server.at, "add (a b : Int) : Result Int");
    let main = "def main : Result Int McpError := Ok ((add 2 3)? + (add 10 20)?)\n";
    assert_eq!(gives(&format!("{add}{main}")), "Ok 35");
    // It is a function like another: passed, and called in a loop.
    let main = "\
def twice (f : Int -> Int -> Result Int McpError) (n : Int) : Result Int McpError := f ((f n n)?) 1
def main : Result Int McpError :=
  let mut acc := 0
  for i in 0..4 do acc := acc + (twice add i)?
  Ok acc
";
    assert_eq!(gives(&format!("{add}{main}")), "Ok 16");
}

#[test]
fn a_program_in_yaml_calls_a_tool_too() {
    let server = server();
    let src = format!(
        "def: add\ntool: true\nargs: {{a: Int, b: Int}}\nreturns: Result Int McpError\n\
         at: http://{}/mcp\n---\ndef: main\nreturns: Result Int McpError\nbody: add 20 22\n",
        server.at
    );
    let (status, out, err) = ruchy("run", &file("client.yaml", &src), Some(TOKEN));
    assert_eq!((status, out.as_str(), err.as_str()), (OK, "Ok 42\n", ""));
    let plain = src.replace("tool: true\n", "");
    assert!(rejected("at-plain.yaml", &plain).contains("`at:` is for a function marked `tool`"));
    let both = src.replace("at: ", "body: a\nat: ");
    assert!(rejected("at-both.yaml", &both).contains("`at:` or `body:`, not both"));
}

#[test]
fn a_value_of_each_kind_of_type_goes_out_and_comes_back() {
    let server = server();
    let at = server.at;
    for (signature, call, result) in [
        ("up (n : Nat) : Result Nat", "up 41", "Ok 42"),
        ("half (x : f64) : Result f64", "half 3.0", "Ok 1.5"),
        ("neg (b : Bool) : Result Bool", "neg false", "Ok true"),
        (
            "greet (s : Str) : Result Str",
            "greet \"h\\\"i\\n\"",
            "Ok \"h\\\"i\\n\"",
        ),
        (
            "dot (a b : Vec f64 n) : Result f64",
            "dot [1.0, 2.0] [3.0, 4.0]",
            "Ok 11.0",
        ),
        (
            "three (v : Vec Int 3) : Result (Vec Int 3)",
            "three [1, -2, 3]",
            "Ok [1, -2, 3]",
        ),
        (
            "pair (p : (Int, Str)) : Result (Int, Str)",
            "pair (1, \"a\")",
            "Ok (1, \"a\")",
        ),
        (
            "point (p : Pt) : Result Pt",
            "point {x := 1, y := 2}",
            "Ok {x := 1, y := 2}",
        ),
        (
            "shape (s : Shape) : Result Shape",
            "shape (Rect 1.0 2.0)",
            "Ok (Rect 1.0 2.0)",
        ),
        ("shape (s : Shape) : Result Shape", "shape Dot", "Ok Dot"),
        (
            "opt (o : Option Int) : Result (Option Int)",
            "opt (Some 3)",
            "Ok (Some 3)",
        ),
        (
            "opt (o : Option Int) : Result (Option Int)",
            "opt None",
            "Ok None",
        ),
        ("seven : Result Int", "seven", "Ok 7"),
    ] {
        let ret = signature.rsplit_once(" : ").expect("a return type").1;
        let src = format!(
            "{TYPES}{}def main : {ret} McpError := {call}\n",
            tool(at, signature)
        );
        assert_eq!(gives(&src), result, "{signature}");
    }
}

#[test]
fn without_the_token_a_call_is_refused() {
    let server = server();
    let src = format!(
        "{}def main : Result Int McpError := add 2 3\n",
        tool(server.at, "add (a b : Int) : Result Int")
    );
    assert_eq!(gives_as(&src, Some(TOKEN)), "Ok 5");
    assert_eq!(gives_as(&src, None), "Err Unauthorized");
    assert_eq!(
        gives_as(&src, Some("another-token-of-the-tests")),
        "Err Unauthorized"
    );
    // A token that cannot be a header value is sent nowhere: nothing
    // listens at this address, and the answer is not `Unreachable`.
    let gone = TcpListener::bind("127.0.0.1:0").expect("a port");
    let nowhere = gone.local_addr().expect("its address");
    drop(gone);
    let src = format!(
        "{}def main : Result Int McpError := add 2 3\n",
        tool(nowhere, "add (a b : Int) : Result Int")
    );
    assert_eq!(gives_as(&src, Some("two words")), "Err Unauthorized");
    assert_eq!(gives_as(&src, Some("")), "Err Unauthorized");
    assert_eq!(gives_as(&src, Some(TOKEN)), "Err Unreachable");
    assert_eq!(gives_as(&src, None), "Err Unreachable");
}

#[test]
fn an_address_that_is_not_loopback_does_not_compile() {
    for (address, why) in [
        ("http://10.0.0.1:80/mcp", "is not a loopback address"),
        ("http://192.168.1.1:8080/mcp", "is not a loopback address"),
        ("http://0.0.0.0:8080/mcp", "is not a loopback address"),
        (
            "http://[::ffff:127.0.0.1]:8080/mcp",
            "is not a loopback address",
        ),
        ("http://[2001:db8::1]:8080/mcp", "is not a loopback address"),
        (
            "http://localhost:8080/mcp",
            "an address and a port in numbers",
        ),
        ("http://example.com/mcp", "an address and a port in numbers"),
        ("http://127.0.0.1/mcp", "an address and a port in numbers"),
        (
            "http://127.0.0.1:8080@example.com:80/mcp",
            "an address and a port in numbers",
        ),
        ("http://127.0.0.1:8080", "has no path"),
        (
            "https://127.0.0.1:8080/mcp",
            "does not start with `http://`",
        ),
        ("127.0.0.1:8080/mcp", "does not start with `http://`"),
        ("", "does not start with `http://`"),
        (
            "http://127.0.0.1:8080/a b",
            "a path with a space or another byte that is not a visible ASCII character",
        ),
        (
            "http://127.0.0.1:8080/a\\nX: y",
            "a path with a space or another byte that is not a visible ASCII character",
        ),
    ] {
        let src = format!("tool def add (a b : Int) : Result Int McpError := tool \"{address}\"\n");
        let said = rejected("far.ruchy", &src);
        assert!(said.contains(why), "{address}: {said}");
        assert!(said.contains("far.ruchy:1:56: "), "{said}");
    }
    for address in [
        "http://127.0.0.1:8080/mcp",
        "http://127.9.9.9:1/",
        "http://[::1]:8080/a/b?c=d",
    ] {
        let (addr, path) = peer(address).expect(address);
        assert!(addr.ip().is_loopback() && path.starts_with('/'));
    }
}

#[test]
fn a_remote_tool_is_declared_in_one_way_only() {
    let at = "\"http://127.0.0.1:8080/mcp\"";
    for (src, why) in [
        // Only a function marked `tool`.
        (
            format!("def add (a : Int) : Result Int McpError := tool {at}\n"),
            "found `tool`",
        ),
        // The address is a string, written there.
        (
            "tool def add (a : Int) : Result Int McpError := tool a\n".to_string(),
            "the address of the tool, a string",
        ),
        // No program can name the built-in.
        (
            format!("def f (a : Int) : Result Int McpError := tool {at} \"f\" \"a\" a\n"),
            "found `tool`",
        ),
        (
            format!("tool def add (a : Int) : Result Int McpError := (tool {at})\n"),
            "found `tool`",
        ),
        // The result is a `Result` whose error is `McpError`.
        (
            format!("tool def add (a : Int) : Int := tool {at}\n"),
            "Result",
        ),
        (
            format!("tool def add (a : Int) : Result Int IoError := tool {at}\n"),
            "McpError",
        ),
        // What a tool cannot take, this one cannot either.
        (
            format!("tool def add (f : Int -> Int) : Result Int McpError := tool {at}\n"),
            "cannot be an argument of a tool",
        ),
        // No secret is sent: not plain, and not inside a type.
        (
            format!("tool def tell (s : secret Str) : Result Int McpError := tool {at}\n"),
            "a tool cannot take or return a `secret` value",
        ),
        (
            format!(
                "type Held := {{key : secret Str, n : Int}}\n\
                 tool def tell (h : Vec Held 2) : Result Int McpError := tool {at}\n"
            ),
            "a tool cannot take or return a `secret` value",
        ),
        (
            format!("tool def tell (n : Int) : Result (secret Int) McpError := tool {at}\n"),
            "a tool cannot take or return a `secret` value",
        ),
        // A contract is `pure`, and a call of a tool is not.
        (
            format!(
                "tool def add (a : Int) : Result Int McpError := tool {at}\n\
                     def f (a : Int) : Int requires add a == Ok 1 := a\n"
            ),
            "must be `pure`, and this one is `mcp`",
        ),
    ] {
        let said = rejected("shape.ruchy", &src);
        assert!(said.contains(why), "{src}: {said}");
    }
}

#[test]
fn a_program_that_calls_a_tool_is_mcp_and_runs_by_run_only() {
    let src =
        "tool def add (a b : Int) : Result Int McpError := tool \"http://127.0.0.1:8080/mcp\"\n\
               def main : Result Int McpError := add 2 3\n";
    let path = file("effects.ruchy", src);
    let (status, out, _) = ruchy("ir", &path, None);
    assert_eq!(status, OK);
    assert!(
        out.contains("tool fn add(r0: Int, r1: Int) -> Result Int McpError [mcp]"),
        "{out}"
    );
    assert!(
        out.contains("fn main() -> Result Int McpError [mcp]"),
        "{out}"
    );
    let (status, _, err) = ruchy("transpile", &path, None);
    assert_eq!(status, REJECTED);
    assert!(err.contains("not yet written as Rust: `tool`"), "{err}");
    let (status, _, err) = ruchy("wasm", &path, None);
    assert_eq!(status, REJECTED);
    assert!(err.contains("`main` here is `mcp`"), "{err}");
}

#[test]
fn what_the_server_refuses_is_an_error_of_the_call() {
    let server = server();
    let at = server.at;
    let one = |signature: &str, call: &str| {
        let src = format!(
            "{}def first (v : Vec Int 2) : Int := v[0]\ndef main : Result Int McpError := {call}\n",
            tool(at, signature)
        );
        gives(&src)
    };
    // An `Err` of the tool: the code of its variant.
    let checked = "checked (n : Int) : Result Int";
    assert_eq!(one(checked, "checked 12"), "Ok 12");
    let said = one(checked, "checked 0");
    assert!(
        said.starts_with(&format!("Err (ToolFailed ({ERR_FIRST}) ")),
        "{said}"
    );
    let said = one(checked, "checked 5");
    assert!(
        said.starts_with(&format!("Err (ToolFailed ({}) ", ERR_FIRST - 1)),
        "{said}"
    );
    // A fault of the tool.
    let said = one("div (a b : Int) : Result Int", "div 1 0");
    assert!(
        said.starts_with(&format!("Err (ToolFailed ({FAULT}) \"fault: ")),
        "{said}"
    );
    // A tool the server does not have, and arguments it does not take.
    let said = one("absent (a : Int) : Result Int", "absent 1");
    assert_eq!(
        said,
        format!("Err (ToolFailed ({BAD_PARAMS}) \"no tool `absent`\")")
    );
    let said = one("add (a : Int) : Result Int", "add 1");
    assert!(
        said.starts_with(&format!("Err (ToolFailed ({BAD_PARAMS}) ")),
        "{said}"
    );
    // A result of another type than the one declared here.
    let said = one("wide (a : Int) : Result Int", "wide 1");
    assert!(said.starts_with("Err (BadReply \"`the result`: "), "{said}");
    let said = one(
        "three (v : Vec Int 3) : Result (Vec Int 2)",
        "Ok (first (three [1, 2, 3])?)",
    );
    assert!(
        said.starts_with("Err (BadReply \"`the result`: expected 2 items"),
        "{said}"
    );
}

#[test]
fn an_argument_with_no_json_form_is_not_sent() {
    // Nothing listens here; the call ends before it would connect.
    let gone = TcpListener::bind("127.0.0.1:0").expect("a port");
    let nowhere = gone.local_addr().expect("its address");
    drop(gone);
    let src = format!(
        "{}def main : Result f64 McpError := half (1.0 / 0.0)\n",
        tool(nowhere, "half (x : f64) : Result f64")
    );
    let said = gives(&src);
    assert!(said.starts_with("Err (BadArgument \"`x`: "), "{said}");
}

/// A listener that answers one connection with `reply`, and gives the
/// request it read.
fn fixed(reply: &'static [u8]) -> (SocketAddr, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let at = listener.local_addr().expect("its address");
    let thread = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a connection");
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .expect("a timeout");
        let mut request = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let text = String::from_utf8_lossy(&request).into_owned();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let length = head
                    .lines()
                    .find_map(|l| l.strip_prefix("Content-Length: "))
                    .and_then(|n| n.parse::<usize>().ok());
                if length.is_some_and(|n| body.len() >= n) {
                    break;
                }
            }
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => request.extend_from_slice(&buf[..n]),
            }
        }
        stream.write_all(reply).expect("the reply is sent");
        String::from_utf8(request).expect("the request is text")
    });
    (at, thread)
}

/// What a call of `add 2 3` gives when the server sends back `reply`,
/// and the request the server read.
fn told(reply: &'static [u8]) -> (String, String) {
    let (at, thread) = fixed(reply);
    let src = format!(
        "{}def main : Result Int McpError := add 2 3\n",
        tool(at, "add (a b : Int) : Result Int")
    );
    let said = gives(&src);
    (said, thread.join().expect("the listener ends"))
}

#[test]
fn the_request_is_one_post_of_the_call_with_the_token() {
    let reply = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 68\r\n\r\n\
        {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"structuredContent\":{\"result\":5}}}";
    let (said, request) = told(reply);
    assert_eq!(said, "Ok 5");
    let (head, body) = request.split_once("\r\n\r\n").expect("a head and a body");
    let mut lines = head.split("\r\n");
    assert_eq!(lines.next(), Some("POST /mcp HTTP/1.1"));
    let lines: Vec<&str> = lines.collect();
    assert!(
        lines.iter().any(|l| l.starts_with("Host: 127.0.0.1:")),
        "{head}"
    );
    for line in [
        "Content-Type: application/json",
        "Connection: close",
        &format!("Content-Length: {}", body.len()),
        &format!("Authorization: Bearer {TOKEN}"),
    ] {
        assert_eq!(
            lines.iter().filter(|l| **l == line).count(),
            1,
            "{line}: {head}"
        );
    }
    let sent = read(body).expect("the body is JSON");
    assert_eq!(
        sent.get("method").and_then(Json::as_str),
        Some("tools/call")
    );
    let params = sent.get("params").expect("params");
    assert_eq!(params.get("name").and_then(Json::as_str), Some("add"));
    let arguments = params.get("arguments").expect("arguments");
    assert_eq!(arguments.write(), r#"{"a":2,"b":3}"#);
}

/// A program that declassifies `token`, an expression of type
/// `secret Str`, and then calls `add 2 3` at `at`.
fn declassifies(at: SocketAddr, token: &str) -> String {
    format!(
        "{}def main : Result Int McpError :=\n  \
           let _ := (declassify authorization {token})?\n  \
           add 2 3\n",
        tool(at, "add (a b : Int) : Result Int")
    )
}

#[test]
fn a_declassified_token_is_the_one_a_call_sends() {
    let reply = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 68\r\n\r\n\
        {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"structuredContent\":{\"result\":5}}}";
    // With a token in the environment, and with none.
    for set in [Some(TOKEN), None] {
        let (at, thread) = fixed(reply);
        let said = gives_as(&declassifies(at, "\"the-token-of-the-program\""), set);
        assert_eq!(said, "Ok 5");
        let request = thread.join().expect("the listener ends");
        let sent: Vec<&str> = request
            .split("\r\n")
            .filter(|l| l.starts_with("Authorization"))
            .collect();
        assert_eq!(sent, ["Authorization: Bearer the-token-of-the-program"]);
    }
    // The server of the tests takes the token read from the
    // environment as a secret, and not another.
    let server = server();
    let read = |name: &str| {
        format!(
            "{}def call (k : secret Str) : Result Int McpError :=\n  \
               let _ := (declassify authorization k)?\n  \
               add 2 3\n\
             def main : Result Int McpError :=\n  \
               match secret_env \"{name}\"\n  \
               | Ok k => call k\n  \
               | Err _ => call \"no-such-variable\"\n",
            tool(server.at, "add (a b : Int) : Result Int")
        )
    };
    assert_eq!(gives(&read("RUCHY_MCP_TOKEN")), "Ok 5");
    assert_eq!(
        gives(&read("RUCHY_TEST_NO_SUCH_VARIABLE")),
        "Err Unauthorized"
    );
    // A token that cannot be a header value is sent nowhere, whatever
    // the environment holds: nothing listens at this address.
    let gone = TcpListener::bind("127.0.0.1:0").expect("a port");
    let nowhere = gone.local_addr().expect("its address");
    drop(gone);
    for bad in ["\"two words\"", "\"\"", "\"a\\nb\""] {
        assert_eq!(
            gives(&declassifies(nowhere, bad)),
            "Err Unauthorized",
            "{bad}"
        );
    }
    assert_eq!(
        gives(&declassifies(nowhere, "\"a-good-token\"")),
        "Err Unreachable"
    );
}

#[test]
fn a_reply_that_is_no_answer_to_the_call_is_an_error_of_it() {
    for (reply, result) in [
        (&b""[..], "Err Unreachable"),
        (b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n{}", "Err (BadReply \"it ended early\")"),
        (b"HTTP/1.1 500 Oops\r\nContent-Length: 0\r\n\r\n", "Err (BadReply \"the status 500\")"),
        (b"HTTP/1.1 401 No\r\nContent-Length: 0\r\n\r\n", "Err Unauthorized"),
        (b"SSH-2.0-other\r\n\r\n", "Err (BadReply \"a first line that is not a status of HTTP/1\")"),
        (
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{}\r\n0\r\n\r\n",
            "Err (BadReply \"neither a `result` nor an `error`\")",
        ),
        (
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 2\r\n\r\n2\r\n{}\r\n0\r\n\r\n",
            "Err (BadReply \"both `Transfer-Encoding: chunked` and `Content-Length`\")",
        ),
        (
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n34\r\n{\"id\":1,\"result\":{\"structuredContent\":{\"result\":7}}}\r\n0\r\n\r\n",
            "Ok 7",
        ),
        (
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\nevent: message\r\ndata: {\"id\":1,\"result\":{\"structuredContent\":{\"result\":9}}}\r\n\r\n",
            "Ok 9",
        ),
        (
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\ndata: {}\n\n",
            "Err (BadReply \"neither a `result` nor an `error`\")",
        ),
        (b"HTTP/1.1 200 OK\r\n\r\n{}", "Err (BadReply \"neither a `result` nor an `error`\")"),
        (
            b"HTTP/1.1 200 OK\r\n\r\n{\"id\":1,\"result\":{}}",
            "Err (BadReply \"a `result` with no `structuredContent.result`\")",
        ),
        (
            b"HTTP/1.1 200 OK\r\n\r\n{\"result\":{\"structuredContent\":{\"result\":7}}}",
            "Err (BadReply \"a `result` with no `id`\")",
        ),
        (
            b"HTTP/1.1 200 OK\r\n\r\n{\"id\":2,\"result\":{\"structuredContent\":{\"result\":7}}}",
            "Err (BadReply \"a reply whose `id` does not match the request\")",
        ),
        // What is behind a body of a stated length is not waited for.
        (
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: 7\r\n\r\ndata:{}  and more",
            "Err (BadReply \"neither a `result` nor an `error`\")",
        ),
        (b"HTTP/1.1 200 OK\r\n\r\n{\"error\":{}}", "Err (BadReply \"an `error` with no `code`\")"),
        (b"HTTP/1.1 200 OK\r\n\r\n{\"error\":{\"code\":-7}}", "Err (ToolFailed (-7) \"\")"),
        (
            b"HTTP/1.1 200 OK\r\n\r\n{\"id\":1,\"result\":{\"isError\":true,\"content\":[{\"type\":\"text\",\"text\":\"no\"}]}}",
            "Err (ToolFailed 0 \"no\")",
        ),
        (b"HTTP/1.1 200 OK\r\n\r\n{\"id\":1,\"result\":{\"isError\":true}}", "Err (ToolFailed 0 \"\")"),
        (
            b"HTTP/1.1 200 OK\r\n\r\n{\"id\":null,\"result\":{\"isError\":true}}",
            "Err (BadReply \"a `result` with no `id`\")",
        ),
        // A server that cannot read a request gives back no `id`.
        (
            b"HTTP/1.1 200 OK\r\n\r\n{\"id\":null,\"error\":{\"code\":-32700,\"message\":\"no\"}}",
            "Err (ToolFailed (-32700) \"no\")",
        ),
        (b"HTTP/1.1 200 OK\r\n\r\n{\"error\":{\"code\":-0}}", "Err (ToolFailed 0 \"\")"),
        (
            b"HTTP/1.1 200 OK\r\n\r\n{\"id\":1,\"result\":{\"structuredContent\":{\"result\":\"5\"}}}",
            "Err (BadReply \"`the result`: expected a whole number in the range of the type\")",
        ),
    ] {
        let (said, _) = told(reply);
        assert_eq!(said, result, "{}", String::from_utf8_lossy(reply));
    }
    // What frames a body is a part of it: a line that never ends, and what
    // follows the last chunk.
    for framed in ["2;", "0\r\nT: "] {
        let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
        let reply = format!("{head}{framed}{}", "e".repeat((4 << 20) + 1));
        let (said, _) = told(Box::leak(reply.into_boxed_str()).as_bytes());
        assert_eq!(said, "Err (BadReply \"a body of more than 4194304 bytes\")");
    }
    let (said, _) = told(b"HTTP/1.1 200 OK\r\n\r\nnot json");
    assert!(said.starts_with("Err (BadReply \"not JSON: "), "{said}");
}

/// A size name cannot be in the result of a tool, so no reply can give
/// a vector of another length than the arguments fixed.
#[test]
fn a_size_name_in_the_result_of_a_tool_does_not_compile() {
    let at: SocketAddr = "127.0.0.1:9".parse().expect("an address");
    let src = format!(
        "{}def main : Result (Vec Int 2) McpError := same [1, 2]\n",
        tool(at, "same (v : Vec Int n) : Result (Vec Int n)")
    );
    let said = rejected("size", &src);
    assert!(
        said.contains("`same` is a `tool`, and a size name inside a declared type cannot be the result of a tool"),
        "{said}"
    );
}

/// A line end in the address would start a header line of the request.
#[test]
fn a_line_end_in_the_address_does_not_compile() {
    for end in ["\\n", "\\r\\n", "\\r"] {
        let src = format!(
            "tool def add (a b : Int) : Result Int McpError := tool \"http://127.0.0.1:8080/a{end}X:y\"\n\
             def main : Result Int McpError := add 1 2\n"
        );
        let said = rejected("line-end", &src);
        assert!(
            said.contains(
                "has a path with a space or another byte that is not a visible ASCII character"
            ),
            "{end:?}: {said}"
        );
        // The line end is shown as written, so the message stays on its line.
        assert!(
            said.contains(&format!("`http://127.0.0.1:8080/a{end}X:y`")),
            "{said}"
        );
    }
}

/// A tool with no parameters is called with no arguments.
#[test]
fn a_tool_with_no_parameters_is_called() {
    let (at, thread) = fixed(
        b"HTTP/1.1 200 OK\r\n\r\n{\"id\":1,\"result\":{\"structuredContent\":{\"result\":7}}}",
    );
    let src = format!(
        "{}def main : Result Int McpError := seven\n",
        tool(at, "seven : Result Int")
    );
    assert_eq!(gives(&src), "Ok 7");
    let request = thread.join().expect("the listener ends");
    assert!(
        request.contains("\"name\":\"seven\",\"arguments\":{}"),
        "{request}"
    );
}

#[test]
fn a_token_that_does_not_fit_is_refused_and_the_one_before_it_stays() {
    // What `declassify` itself says, with no call after it.
    let says = |token: &str| {
        gives(&format!(
            "def main : Result () McpError := declassify authorization {token}\n"
        ))
    };
    assert_eq!(says("\"a-good-token\""), "Ok ()");
    for bad in ["\"two words\"", "\"\"", "\"a\\nb\"", "\"caf\u{e9}\""] {
        assert_eq!(says(bad), "Err Unauthorized", "{bad}");
    }
    // A refused token does not take the place of the one before it.
    let reply = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 68\r\n\r\n\
        {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"structuredContent\":{\"result\":5}}}";
    let (at, thread) = fixed(reply);
    let src = format!(
        "{}def main : Result Int McpError :=\n  \
           let _ := (declassify authorization \"the-first-token\")?\n  \
           match declassify authorization \"two words\"\n  \
           | Ok _ => Ok 0\n  \
           | Err _ => add 2 3\n",
        tool(at, "add (a b : Int) : Result Int")
    );
    assert_eq!(gives_as(&src, None), "Ok 5");
    let request = thread.join().expect("the listener ends");
    assert!(
        request.contains("\r\nAuthorization: Bearer the-first-token\r\n"),
        "{request}"
    );
    assert!(!request.contains("two words"), "{request}");
}
