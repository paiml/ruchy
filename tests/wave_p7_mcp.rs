//! Wave v5.7.0 Pillar 7: MCP Tool Annotations (`readOnlyHint`/`idempotentHint`),
//! Streamable HTTP `Mcp-Session-Id` header, and strict JSON-RPC `id` matching.

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::mcp;
use ruchy::mcp_http;
use ruchy::parse::parse;
use std::io::{Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

fn tools_of(c: &ruchy::typed::Checked) -> Vec<mcp::Tool> {
    c.fns
        .iter()
        .filter(|f| f.tool)
        .map(|f| mcp::tool_of(f, &c.types).unwrap())
        .collect()
}

#[test]
fn pure_tools_emit_readonly_and_idempotent_annotations_effectful_tools_do_not() {
    let src = r#"
tool def add (a : Int) (b : Int) : Int := a + b
tool def noisy (s : Str) : Result Nat IoError := print s
def main : Int := add 1 2
"#;
    let p = parse(src).unwrap();
    let c = check(&p).unwrap();
    let m = lower(&c);
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        "\n"
    );
    let mut reader = Cursor::new(input.as_bytes());
    let mut out = Vec::new();
    mcp::serve(&m, &tools_of(&c), &mut reader, &mut out).expect("serve");
    let reply = String::from_utf8(out).unwrap();
    assert!(
        reply.contains(r#""name":"add""#)
            && reply.contains(r#""readOnlyHint":true"#)
            && reply.contains(r#""idempotentHint":true"#),
        "pure tool `add` must emit MCP annotations: {reply}"
    );
    let noisy_part = reply.split(r#""name":"noisy""#).nth(1).expect("noisy tool");
    assert!(
        !noisy_part.contains("readOnlyHint"),
        "effectful tool `noisy` must NOT emit readOnlyHint: {noisy_part}"
    );
}

#[test]
fn mcp_client_rejects_mismatched_jsonrpc_response_id() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 4096];
        let _ = stream.read(&mut buf);
        let body = r#"{"jsonrpc":"2.0","id":999,"result":{"structuredContent":{"result":42}}}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(resp.as_bytes());
    });

    let src = format!(
        r#"
tool def remote (x : Int) : Result Int McpError := tool "http://{addr}/mcp"
def main : Result Int McpError := remote 1
"#
    );
    let p = parse(&src).unwrap();
    let c = check(&p).unwrap();
    let m = lower(&c);
    let out = ruchy::vm::run_with(&m, &mut Vec::new(), ruchy::vm::Engine::Interpreter).unwrap();
    server.join().unwrap();
    assert!(
        out.contains("BadReply") && out.contains("id"),
        "mismatched JSON-RPC response id must fail with BadReply, got: {out}"
    );
}

#[test]
fn mcp_http_emits_and_echoes_mcp_session_id_header() {
    let src = r#"
tool def inc (x : Int) : Int := x + 1
def main : Int := inc 1
"#;
    let p = parse(src).unwrap();
    let c = check(&p).unwrap();
    let m = lower(&c);
    let tools = tools_of(&c);
    let listener = mcp_http::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = Arc::clone(&stop);
    let handle = thread::spawn(move || {
        let _ = mcp_http::serve(
            &m,
            &tools,
            &listener,
            "tok-p7",
            mcp_http::Limits::default(),
            &stop2,
        );
    });

    let post = |extra_hdr: &str, body: &str| -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        let req = format!(
            "POST /mcp HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer tok-p7\r\nContent-Type: application/json\r\n{extra_hdr}Content-Length: {}\r\n\r\n{body}",
            body.len()
        );
        s.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        resp
    };

    let init_resp = post(
        "",
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
    );
    assert!(
        init_resp.contains("Mcp-Session-Id: ruchy-1\r\n"),
        "expected default Mcp-Session-Id header, got:\n{init_resp}"
    );

    let echo_resp = post(
        "Mcp-Session-Id: sess-42\r\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
    );
    assert!(
        echo_resp.contains("Mcp-Session-Id: sess-42\r\n"),
        "expected echoed Mcp-Session-Id header, got:\n{echo_resp}"
    );

    stop.store(true, Ordering::Relaxed);
    let _ = TcpStream::connect(addr);
    handle.join().unwrap();
}
