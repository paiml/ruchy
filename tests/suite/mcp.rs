//! `ruchy serve`: the functions marked `tool`, over MCP on the standard
//! streams. Each test drives the command line as the binary does.

use ruchy::cli::{run_with, FAULTED, OK, REJECTED};
use ruchy::json::{read, Json};
use ruchy::mcp::{BAD_PARAMS, ERR_FIRST, FAULT, INVALID, NO_FORM, NO_METHOD, PARSE};
use std::path::PathBuf;
use std::process::{Command, Stdio};

const TOOLS: &str = "\
type Shape := | Dot | Circle f64 | Rect f64 f64
type Pt := {x : Int, y : Int}
type L := | Nil | Cons Int L
type E := | Empty | Small Int
type Box a := {held : a}
tool def add (a b : Int) : Int := a + b
tool def up (n : Nat) : Nat := n + 1
tool def half (x : f64) : f64 := x / 2.0
tool def narrow (x : f32) : f32 := x
tool def neg (b : Bool) : Bool := !b
tool def greet (s : Str) : Str := s
tool def dot (a b : Vec f64 n) : f64 := sum (a * b)
tool def three (v : Vec Int 3) : Vec Int 3 := v
tool def pair (p : (Int, Str)) : (Int, Str) := p
tool def point (p : Pt) : Pt := p
tool def shape (s : Shape) : Shape := s
tool def list (l : L) : L := l
tool def opt (o : Option Int) : Option Int := o
tool def boxed (b : Box (Vec Nat 2)) : Box (Vec Nat 2) := b
tool def checked (n : Int) : Result Int E :=
  if n == 0 then Err Empty else if n < 10 then Err (Small n) else Ok n
tool def refuse (s : Str) : Result Int Str := Err s
tool def div (a b : Int) : Int := a / b
tool def guarded (b : Int) : Int requires b != 0 := 10 / b
tool def inf (x : f64) : f64 := x / 0.0
tool def say (s : Str) : Result Nat IoError := print s
def hidden (a : Int) : Int := a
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

/// The status, each line of the output as JSON, and the standard error
/// of `ruchy serve` on a program given these bytes to read.
fn served_bytes(name: &str, src: &str, input: &[u8]) -> (u8, Vec<Json>, String) {
    served_file(file(name, src), input)
}

fn served_file(file: String, input: &[u8]) -> (u8, Vec<Json>, String) {
    let args = ["serve".to_string(), file];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = run_with(&args, &mut &input[..], &mut out, &mut err);
    let out = String::from_utf8(out).expect("the output is text");
    let answers = out.lines().map(|l| read(l).expect("an answer is JSON"));
    (
        status,
        answers.collect(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

/// The answers of the tools above to these messages.
fn answers(messages: &[&str]) -> Vec<Json> {
    // Written once: the tests run side by side.
    static FILE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let f = FILE.get_or_init(|| file("tools.ruchy", TOOLS)).clone();
    let (status, answers, err) = served_file(f, messages.join("\n").as_bytes());
    assert_eq!((status, err.as_str()), (OK, ""));
    answers
}

fn request(id: u32, method: &str, params: &str) -> String {
    format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{params}}}"#)
}

/// The one answer to a call of the tool with these arguments.
fn call(tool: &str, arguments: &str) -> Json {
    let params = format!(r#"{{"name":"{tool}","arguments":{arguments}}}"#);
    let mut all = answers(&[&request(7, "tools/call", &params)]);
    assert_eq!(all.len(), 1);
    let answer = all.remove(0);
    assert_eq!(answer.get("id"), Some(&Json::Int(7)));
    assert_eq!(answer.get("jsonrpc").and_then(Json::as_str), Some("2.0"));
    answer
}

/// The result a call gives, as the text of its JSON.
fn gives(tool: &str, arguments: &str) -> String {
    let answer = call(tool, arguments);
    let result = answer
        .get("result")
        .unwrap_or_else(|| panic!("{}", answer.write()));
    assert_eq!(result.get("isError"), Some(&Json::Bool(false)));
    let value = result
        .get("structuredContent")
        .and_then(|s| s.get("result"));
    let value = value.expect("a structured result").write();
    // The last piece of text is the same JSON.
    let Some(Json::Array(content)) = result.get("content") else {
        panic!("no content");
    };
    let last = content
        .last()
        .and_then(|c| c.get("text"))
        .and_then(Json::as_str);
    assert_eq!(last, Some(value.as_str()));
    value
}

/// The code and message of the error a call gives.
fn refused(tool: &str, arguments: &str) -> (i64, String) {
    let answer = call(tool, arguments);
    let error = answer
        .get("error")
        .unwrap_or_else(|| panic!("{}", answer.write()));
    assert_eq!(answer.get("result"), None);
    let Some(Json::Int(code)) = error.get("code") else {
        panic!("no code");
    };
    let message = error
        .get("message")
        .and_then(Json::as_str)
        .expect("a message");
    (*code, message.to_string())
}

#[test]
fn a_value_of_each_kind_of_type_goes_in_and_comes_back() {
    for (tool, arguments, result) in [
        (
            "add",
            r#"{"a":-9223372036854775808,"b":9223372036854775807}"#,
            "-1",
        ),
        (
            "up",
            r#"{"n":18446744073709551614}"#,
            "18446744073709551615",
        ),
        ("up", r#"{"n":0}"#, "1"),
        ("half", r#"{"x":3}"#, "1.5"),
        ("half", r#"{"x":1e300}"#, "5e299"),
        (
            "half",
            r#"{"x":18446744073709551615}"#,
            "9.223372036854776e18",
        ),
        ("narrow", r#"{"x":0.1}"#, "0.10000000149011612"),
        ("neg", r#"{"b":true}"#, "false"),
        (
            "greet",
            r#"{"s":"h\u00e9\n\"\ud83d\ude00"}"#,
            r#""hé\n\"😀""#,
        ),
        ("dot", r#"{"a":[1,2,3],"b":[4.5,5,6]}"#, "32.5"),
        ("dot", r#"{"a":[],"b":[]}"#, "0.0"),
        ("three", r#"{"v":[1,-2,3]}"#, "[1,-2,3]"),
        ("pair", r#"{"p":[1,"one"]}"#, r#"[1,"one"]"#),
        ("point", r#"{"p":{"y":2,"x":1}}"#, r#"{"x":1,"y":2}"#),
        ("shape", r#"{"s":{"tag":"Dot"}}"#, r#"{"tag":"Dot"}"#),
        (
            "shape",
            r#"{"s":{"args":[1,2.5],"tag":"Rect"}}"#,
            r#"{"tag":"Rect","args":[1.0,2.5]}"#,
        ),
        (
            "list",
            r#"{"l":{"tag":"Cons","args":[1,{"tag":"Cons","args":[2,{"tag":"Nil"}]}]}}"#,
            r#"{"tag":"Cons","args":[1,{"tag":"Cons","args":[2,{"tag":"Nil"}]}]}"#,
        ),
        ("opt", r#"{"o":{"tag":"None"}}"#, r#"{"tag":"None"}"#),
        (
            "opt",
            r#"{"o":{"tag":"Some","args":[5]}}"#,
            r#"{"tag":"Some","args":[5]}"#,
        ),
        ("boxed", r#"{"b":{"held":[1,2]}}"#, r#"{"held":[1,2]}"#),
        ("checked", r#"{"n":12}"#, "12"),
    ] {
        assert_eq!(gives(tool, arguments), result, "{tool} {arguments}");
    }
}

#[test]
fn arguments_that_are_not_values_of_the_parameters_are_refused() {
    for (tool, arguments, why) in [
        ("add", r#"{"a":1}"#, "the argument `b` is missing"),
        (
            "add",
            r#"{"a":1,"b":2,"c":3}"#,
            "`add` has no parameter `c`",
        ),
        (
            "add",
            r#"{"a":1.0,"b":2}"#,
            "`a`: expected a whole number in the range of the type",
        ),
        (
            "add",
            r#"{"a":"1","b":2}"#,
            "`a`: expected a whole number in the range of the type",
        ),
        (
            "add",
            r#"{"a":1,"b":9223372036854775808}"#,
            "`b`: a number too large for `Int`",
        ),
        ("add", "[1,2]", "`arguments` is an object"),
        ("up", r#"{"n":-1}"#, "`n`: a `Nat` is not negative"),
        (
            "up",
            r#"{"n":18446744073709551616}"#,
            "`n`: expected a whole number in the range of the type",
        ),
        ("half", r#"{"x":"1"}"#, "`x`: expected a number"),
        (
            "narrow",
            r#"{"x":1e39}"#,
            "`x`: a number too large for `f32`",
        ),
        ("neg", r#"{"b":0}"#, "`b`: expected `true` or `false`"),
        ("greet", r#"{"s":null}"#, "`s`: expected a string"),
        (
            "dot",
            r#"{"a":[1,2],"b":[1,2,3]}"#,
            "`b`: the size `n` is 2 earlier in the arguments and 3 here",
        ),
        (
            "dot",
            r#"{"a":[1,true],"b":[1,2]}"#,
            "`a[1]`: expected a number",
        ),
        ("dot", r#"{"a":1,"b":[1,2]}"#, "`a`: expected an array"),
        ("three", r#"{"v":[1,2]}"#, "`v`: expected 3 items, found 2"),
        ("pair", r#"{"p":[1]}"#, "`p`: expected 2 items, found 1"),
        ("pair", r#"{"p":[1,2]}"#, "`p[1]`: expected a string"),
        ("pair", r#"{"p":{}}"#, "`p`: expected an array"),
        ("point", r#"{"p":{"x":1}}"#, "`p`: `y` is missing"),
        (
            "point",
            r#"{"p":{"x":1,"y":2,"z":3}}"#,
            "`p`: a member that is none of the fields",
        ),
        (
            "point",
            r#"{"p":{"x":1,"y":false}}"#,
            "`p.y`: expected a whole number in the range of the type",
        ),
        ("point", r#"{"p":[1,2]}"#, "`p`: expected an object"),
        (
            "shape",
            r#"{"s":{"tag":"Square"}}"#,
            "`s`: no variant `Square`",
        ),
        (
            "shape",
            r#"{"s":{"kind":"Dot"}}"#,
            "`s`: expected `tag` with the name of a variant",
        ),
        (
            "shape",
            r#"{"s":{"tag":1}}"#,
            "`s`: expected `tag` with the name of a variant",
        ),
        (
            "shape",
            r#"{"s":{"tag":"Dot","args":[]}}"#,
            "`s`: `Dot` is `tag` alone",
        ),
        (
            "shape",
            r#"{"s":{"tag":"Dot","more":1}}"#,
            "`s`: `Dot` is `tag` alone",
        ),
        (
            "shape",
            r#"{"s":{"tag":"Circle"}}"#,
            "`s`: `Circle` is `tag` and `args`, an array",
        ),
        (
            "shape",
            r#"{"s":{"tag":"Circle","args":1}}"#,
            "`s`: `Circle` is `tag` and `args`, an array",
        ),
        (
            "shape",
            r#"{"s":{"tag":"Circle","args":[1],"more":1}}"#,
            "`s`: `Circle` is `tag` and `args`, an array",
        ),
        (
            "shape",
            r#"{"s":{"tag":"Rect","args":[1]}}"#,
            "`s.args`: expected 2 items, found 1",
        ),
        (
            "shape",
            r#"{"s":{"tag":"Rect","args":[1,"2"]}}"#,
            "`s.args[1]`: expected a number",
        ),
        (
            "boxed",
            r#"{"b":{"held":[1,-2]}}"#,
            "`b.held[1]`: a `Nat` is not negative",
        ),
        ("hidden", r#"{"a":1}"#, "no tool `hidden`"),
        ("nothing", "{}", "no tool `nothing`"),
    ] {
        assert_eq!(
            refused(tool, arguments),
            (BAD_PARAMS, why.to_string()),
            "{tool} {arguments}"
        );
    }
}

#[test]
fn a_fault_and_an_err_are_errors_with_their_own_codes() {
    for (tool, arguments, code, message) in [
        ("div", r#"{"a":1,"b":0}"#, FAULT, "fault: division by zero"),
        (
            "add",
            r#"{"a":9223372036854775807,"b":1}"#,
            FAULT,
            "fault: the result of integer arithmetic does not fit",
        ),
        (
            "guarded",
            r#"{"b":0}"#,
            FAULT,
            "fault: a `requires` of `guarded` does not hold",
        ),
        ("checked", r#"{"n":0}"#, ERR_FIRST, "Empty"),
        ("checked", r#"{"n":3}"#, ERR_FIRST - 1, "Small"),
        (
            "refuse",
            r#"{"s":"no"}"#,
            ERR_FIRST,
            "the tool gave an error",
        ),
        (
            "inf",
            r#"{"x":1}"#,
            NO_FORM,
            "the result has no JSON form: a number that is not finite",
        ),
    ] {
        assert_eq!(
            refused(tool, arguments),
            (code, message.to_string()),
            "{tool} {arguments}"
        );
    }
    assert_eq!(gives("guarded", r#"{"b":5}"#), "2");
    // The value of the error comes with it.
    let data = |tool, arguments| {
        let answer = call(tool, arguments);
        let data = answer
            .get("error")
            .and_then(|e| e.get("data"))
            .expect("data");
        data.write()
    };
    assert_eq!(
        data("checked", r#"{"n":3}"#),
        r#"{"error":{"tag":"Small","args":[3]}}"#
    );
    assert_eq!(
        data("checked", r#"{"n":0}"#),
        r#"{"error":{"tag":"Empty"}}"#
    );
    assert_eq!(data("refuse", r#"{"s":"no"}"#), r#"{"error":"no"}"#);
    let fault = call("div", r#"{"a":1,"b":0}"#);
    assert_eq!(fault.get("error").and_then(|e| e.get("data")), None);
}

#[test]
fn what_a_tool_prints_comes_back_as_text_and_not_on_the_stream() {
    let answer = call("say", r#"{"s":"hello"}"#);
    let want = concat!(
        r#"{"content":[{"type":"text","text":"hello\n"},{"type":"text","text":"6"}],"#,
        r#""structuredContent":{"result":6},"isError":false}"#
    );
    assert_eq!(
        answer.get("result").map(Json::write),
        Some(want.to_string())
    );
}

#[test]
fn every_call_runs_from_a_fresh_start_and_answers_come_in_order() {
    let call = |id, a| {
        request(
            id,
            "tools/call",
            &format!(r#"{{"name":"add","arguments":{{"a":{a},"b":1}}}}"#),
        )
    };
    let fault = request(
        2,
        "tools/call",
        r#"{"name":"div","arguments":{"a":1,"b":0}}"#,
    );
    let all = answers(&[&call(1, 1), &fault, &call(3, 3), "", "  ", &call(4, 4)]);
    let seen: Vec<String> = all
        .iter()
        .map(|a| {
            let value = a.get("result").and_then(|r| r.get("structuredContent"));
            let id = a.get("id").map(Json::write).unwrap_or_default();
            format!("{id}:{}", value.map_or("error".to_string(), Json::write))
        })
        .collect();
    assert_eq!(
        seen,
        [
            "1:{\"result\":2}",
            "2:error",
            "3:{\"result\":4}",
            "4:{\"result\":5}"
        ]
    );
}

#[test]
fn the_server_says_what_it_is_and_what_it_cannot_do() {
    let all = answers(&[
        &request(
            1,
            "initialize",
            r#"{"protocolVersion":"2025-03-26","capabilities":{}}"#,
        ),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        &request(2, "initialize", r#"{"protocolVersion":"1999-01-01"}"#),
        r#"{"jsonrpc":"2.0","id":"three","method":"ping"}"#,
        &request(4, "resources/list", "{}"),
        r#"{"jsonrpc":"2.0","method":"no/such/notification"}"#,
        r#"{"jsonrpc":"2.0","id":5,"result":{}}"#,
        r#"{"jsonrpc":"2.0","id":5,"error":{"code":1,"message":"m"}}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"ping","params":[]}"#,
    ]);
    let version = env!("CARGO_PKG_VERSION");
    let hello = |asked: &str| {
        format!(
            r#"{{"protocolVersion":"{asked}","capabilities":{{"tools":{{}}}},"serverInfo":{{"name":"ruchy","version":"{version}"}}}}"#
        )
    };
    let want = [
        format!(
            r#"{{"jsonrpc":"2.0","id":1,"result":{}}}"#,
            hello("2025-03-26")
        ),
        format!(
            r#"{{"jsonrpc":"2.0","id":2,"result":{}}}"#,
            hello("2025-06-18")
        ),
        r#"{"jsonrpc":"2.0","id":"three","result":{}}"#.to_string(),
        format!(
            r#"{{"jsonrpc":"2.0","id":4,"error":{{"code":{NO_METHOD},"message":"no method `resources/list`"}}}}"#
        ),
        format!(
            r#"{{"jsonrpc":"2.0","id":6,"error":{{"code":{BAD_PARAMS},"message":"`params` is an object"}}}}"#
        ),
    ];
    let got: Vec<String> = all.iter().map(Json::write).collect();
    assert_eq!(got, want);
}

/// `-0` is a whole number, and its sign is kept only for a float.
#[test]
fn a_zero_with_a_sign_is_an_id() {
    let answer = &answers(&[r#"{"jsonrpc":"2.0","id":-0,"method":"ping"}"#])[0];
    assert_eq!(answer.get("id").and_then(Json::int), Some(0));
    assert!(answer.get("error").is_none(), "{answer:?}");
}

#[test]
fn a_message_that_is_not_a_request_is_refused_with_the_id_it_gave() {
    for (message, code, why) in [
        ("{", PARSE, "not JSON: byte 1: "),
        ("nul", PARSE, "not JSON: byte 0: "),
        (r#"{"a":1,"a":2}"#, PARSE, "not JSON: byte "),
        (
            "[]",
            INVALID,
            "a message is one JSON object; a batch is not taken",
        ),
        (
            r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#,
            INVALID,
            "a message is one JSON object; a batch is not taken",
        ),
        (
            "7",
            INVALID,
            "a message is one JSON object; a batch is not taken",
        ),
        (
            r#"{"id":1,"method":"ping"}"#,
            INVALID,
            "expected `\"jsonrpc\": \"2.0\"`",
        ),
        (
            r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#,
            INVALID,
            "expected `\"jsonrpc\": \"2.0\"`",
        ),
        (
            r#"{"jsonrpc":"2.0","id":1.5,"method":"ping"}"#,
            INVALID,
            "an `id` is a string or a whole number",
        ),
        (
            r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#,
            INVALID,
            "an `id` is a string or a whole number",
        ),
        (
            r#"{"jsonrpc":"2.0","id":[1],"method":"ping"}"#,
            INVALID,
            "an `id` is a string or a whole number",
        ),
        (
            r#"{"jsonrpc":"2.0","id":1}"#,
            INVALID,
            "expected `method`, a string",
        ),
        (
            r#"{"jsonrpc":"2.0","id":1,"method":7}"#,
            INVALID,
            "expected `method`, a string",
        ),
    ] {
        let all = answers(&[message]);
        assert_eq!(all.len(), 1, "{message}");
        // The `id` of the message comes back when the message is an
        // object that is JSON and its `id` is one; else `null`.
        let read = message.starts_with('{') && code != PARSE;
        let back = if read && (message.contains(r#""id":1,"#) || message.contains(r#""id":1}"#)) {
            Json::Int(1)
        } else {
            Json::Null
        };
        assert_eq!(all[0].get("id"), Some(&back), "{message}");
        let error = all[0].get("error").expect("an error");
        assert_eq!(error.get("code"), Some(&Json::Int(code)), "{message}");
        let said = error
            .get("message")
            .and_then(Json::as_str)
            .unwrap_or_default();
        assert!(said.starts_with(why), "{message}: {said}");
    }
    let (code, why) = {
        let all = answers(&[&request(7, "tools/call", r#"{"arguments":{}}"#)]);
        let error = all[0].get("error").expect("an error").clone();
        (
            error.get("code").cloned(),
            error.get("message").map(Json::write),
        )
    };
    assert_eq!(code, Some(Json::Int(BAD_PARAMS)));
    assert_eq!(why.as_deref(), Some(r#""expected `name`, a string""#));
}

#[test]
fn bytes_that_are_not_text_and_a_message_too_long_are_answered() {
    let mut input = b"\xff\xfe\n".to_vec();
    input.extend(vec![b' '; ruchy::mcp::MAX_MESSAGE + 1]);
    input.extend_from_slice(b"\n");
    input.extend_from_slice(request(1, "ping", "{}").as_bytes());
    let (status, all, err) = served_bytes("long.ruchy", "tool def one : Int := 1\n", &input);
    assert_eq!((status, err.as_str()), (OK, ""));
    let got: Vec<String> = all.iter().map(Json::write).collect();
    let want = [
        format!(
            r#"{{"jsonrpc":"2.0","id":null,"error":{{"code":{PARSE},"message":"not UTF-8"}}}}"#
        ),
        format!(
            r#"{{"jsonrpc":"2.0","id":null,"error":{{"code":{PARSE},"message":"a message of more than 4194304 bytes"}}}}"#
        ),
        r#"{"jsonrpc":"2.0","id":1,"result":{}}"#.to_string(),
    ];
    assert_eq!(got, want);
}

#[test]
fn a_result_nested_too_deep_to_read_back_has_no_json_form() {
    let src = "\
type L := | Nil | Cons Int L
def build (n : Int) (l : L) : L := if n == 0 then l else build (n - 1) (Cons n l)
tool def chain (n : Int) : L := build n Nil
";
    let call = |n: u32| {
        let params = format!(r#"{{"name":"chain","arguments":{{"n":{n}}}}}"#);
        let input = request(1, "tools/call", &params);
        let (status, mut all, _) = served_bytes("deep.ruchy", src, input.as_bytes());
        assert_eq!(status, OK);
        all.remove(0)
    };
    // What is sent can be read back: no deeper than the reader goes.
    let fits = call(20);
    assert!(fits.get("result").is_some(), "{}", fits.write());
    assert!(read(&fits.write()).is_ok());
    let deep = call(40);
    let error = deep.get("error").expect("an error");
    assert_eq!(error.get("code"), Some(&Json::Int(NO_FORM)));
    assert_eq!(
        error.get("message").and_then(Json::as_str),
        Some("the result has no JSON form: nested deeper than 64 arrays and objects")
    );
    // The deepest that fits, and one more.
    let mut most = 0;
    for n in 20..40 {
        let answer = call(n);
        if answer.get("result").is_none() {
            break;
        }
        assert!(read(&answer.write()).is_ok(), "{n}");
        most = n;
    }
    // Each `Cons` is an object and an array, inside the three objects
    // of the answer, and `Nil` is one object more.
    assert_eq!(most, 30);
}

#[test]
fn the_list_gives_a_schema_for_each_tool() {
    let all = answers(&[&request(1, "tools/list", "{}")]);
    let Some(Json::Array(tools)) = all[0].get("result").and_then(|r| r.get("tools")) else {
        panic!("no tools");
    };
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|t| t.get("name")?.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "add", "up", "half", "narrow", "neg", "greet", "dot", "three", "pair", "point",
            "shape", "list", "opt", "boxed", "checked", "refuse", "div", "guarded", "inf", "say"
        ]
    );
    let of = |name: &str, part: &str| {
        let tool = tools
            .iter()
            .find(|t| t.get("name").and_then(Json::as_str) == Some(name));
        tool.and_then(|t| t.get(part))
            .expect("a tool and its part")
            .write()
    };
    let int = r#"{"type":"integer","minimum":-9223372036854775808,"maximum":9223372036854775807}"#;
    let nat = r#"{"type":"integer","minimum":0,"maximum":18446744073709551615}"#;
    let object = |props: &str, required: &str| {
        format!(
            r#"{{"type":"object","properties":{{{props}}},"required":[{required}],"additionalProperties":false"#
        )
    };
    assert_eq!(
        of("add", "description"),
        r#""add (a : Int) (b : Int) : Int""#
    );
    assert_eq!(
        of("add", "inputSchema"),
        object(&format!(r#""a":{int},"b":{int}"#), r#""a","b""#) + "}"
    );
    assert_eq!(
        of("add", "outputSchema"),
        object(&format!(r#""result":{int}"#), r#""result""#) + "}"
    );
    assert_eq!(
        of("up", "outputSchema"),
        object(&format!(r#""result":{nat}"#), r#""result""#) + "}"
    );
    for (name, schema) in [
        ("half", r#""x":{"type":"number"}"#),
        ("narrow", r#""x":{"type":"number"}"#),
        ("neg", r#""b":{"type":"boolean"}"#),
        ("greet", r#""s":{"type":"string"}"#),
    ] {
        let param = &schema[1..2];
        assert_eq!(
            of(name, "inputSchema"),
            object(schema, &format!(r#""{param}""#)) + "}"
        );
    }
    let floats = r#"{"type":"array","items":{"type":"number"}}"#;
    assert_eq!(
        of("dot", "inputSchema"),
        object(&format!(r#""a":{floats},"b":{floats}"#), r#""a","b""#) + "}"
    );
    assert_eq!(
        of("three", "inputSchema"),
        object(
            &format!(r#""v":{{"type":"array","items":{int},"minItems":3,"maxItems":3}}"#),
            r#""v""#
        ) + "}"
    );
    let tuple = |items: &str, n: u32| {
        format!(
            r#"{{"type":"array","prefixItems":[{items}],"items":false,"minItems":{n},"maxItems":{n}}}"#
        )
    };
    let pair = tuple(&format!(r#"{int},{{"type":"string"}}"#), 2);
    assert_eq!(
        of("pair", "inputSchema"),
        object(&format!(r#""p":{pair}"#), r#""p""#) + "}"
    );
    let pt = object(&format!(r#""x":{int},"y":{int}"#), r#""x","y""#) + "}";
    assert_eq!(
        of("point", "inputSchema"),
        object(r##""p":{"$ref":"#/$defs/Pt"}"##, r#""p""#)
            + &format!(r#","$defs":{{"Pt":{pt}}}}}"#)
    );
    let variant = |tag: &str, args: Option<String>| match args {
        None => object(&format!(r#""tag":{{"const":"{tag}"}}"#), r#""tag""#) + "}",
        Some(args) => {
            object(
                &format!(r#""tag":{{"const":"{tag}"}},"args":{args}"#),
                r#""tag","args""#,
            ) + "}"
        }
    };
    let number = r#"{"type":"number"}"#;
    let shape = format!(
        r#"{{"oneOf":[{},{},{}]}}"#,
        variant("Dot", None),
        variant("Circle", Some(tuple(number, 1))),
        variant("Rect", Some(tuple(&format!("{number},{number}"), 2)))
    );
    assert_eq!(
        of("shape", "outputSchema"),
        object(r##""result":{"$ref":"#/$defs/Shape"}"##, r#""result""#)
            + &format!(r#","$defs":{{"Shape":{shape}}}}}"#)
    );
    // A type that names itself refers to itself.
    let list = format!(
        r#"{{"oneOf":[{},{}]}}"#,
        variant("Nil", None),
        variant(
            "Cons",
            Some(tuple(&format!(r##"{int},{{"$ref":"#/$defs/L"}}"##), 2))
        )
    );
    assert_eq!(
        of("list", "inputSchema"),
        object(r##""l":{"$ref":"#/$defs/L"}"##, r#""l""#)
            + &format!(r#","$defs":{{"L":{list}}}}}"#)
    );
    // A declared type with arguments is named with them.
    assert!(of("opt", "inputSchema").contains(r##"{"$ref":"#/$defs/Option%20Int"}"##));
    assert!(of("opt", "inputSchema").contains(r#""$defs":{"Option Int":{"oneOf":["#));
    assert!(of("boxed", "inputSchema").contains(r#""$defs":{"Box (Vec Nat 2)":{"type":"object""#));
    // A `Result` gives the schema of what is in its `Ok`.
    assert_eq!(of("checked", "outputSchema"), of("add", "outputSchema"));
    assert_eq!(of("say", "outputSchema"), of("up", "outputSchema"));
    assert_eq!(
        of("say", "description"),
        r#""say (s : Str) : Result Nat IoError""#
    );
}

#[test]
fn a_program_with_no_tool_or_a_tool_of_a_type_json_cannot_carry_is_rejected() {
    let serve = |name: &str, src: &str| {
        let (status, all, err) = served_bytes(name, src, b"");
        assert!(all.is_empty());
        (status, err)
    };
    let (status, err) = serve("none.ruchy", "def main : Int := 1\n");
    assert_eq!(status, REJECTED);
    assert!(
        err.ends_with("none.ruchy: no function is marked `tool`\n"),
        "{err}"
    );
    for (src, why) in [
        (
            "tool def f (g : Int -> Int) : Int := g 1\n",
            "`f` is a `tool`, and a function cannot be an argument of a tool",
        ),
        (
            "type H := {run : Int -> Int}\ntool def f (n : Int) : Option H := None\n",
            "`f` is a `tool`, and a function cannot be the result of a tool",
        ),
    ] {
        let (status, err) = serve("bad.ruchy", src);
        assert_eq!(status, REJECTED, "{src}");
        assert!(err.contains(why), "{src}: {err}");
    }
    // The checker says so too, whatever the command.
    let f = file(
        "bad-check.ruchy",
        "tool def f (g : Int -> Int) : Int := g 1\n",
    );
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = ruchy::cli::run(&["check".to_string(), f], &mut out, &mut err);
    assert_eq!(status, REJECTED);
    assert!(String::from_utf8_lossy(&err).contains("a function cannot be an argument of a tool"));
}

#[test]
fn an_empty_input_ends_the_server_at_once() {
    let (status, all, err) = served_bytes("end.ruchy", "tool def one : Int := 1\n", b"");
    assert_eq!((status, all.len(), err.as_str()), (OK, 0, ""));
    let _ = FAULTED;
}

#[test]
fn the_binary_serves_on_its_standard_streams() {
    use std::io::Write;
    let f = file("binary.ruchy", "tool def add (a b : Int) : Int := a + b\n");
    let mut child = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .args(["serve", &f])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let mut stdin = child.stdin.take().expect("a pipe");
    let calls = [
        request(1, "initialize", "{}"),
        request(
            2,
            "tools/call",
            r#"{"name":"add","arguments":{"a":40,"b":2}}"#,
        ),
    ];
    stdin
        .write_all((calls.join("\n") + "\n").as_bytes())
        .expect("written");
    drop(stdin);
    let o = child.wait_with_output().expect("the binary ends");
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&o.stderr), "");
    let out = String::from_utf8_lossy(&o.stdout);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2);
    let second = read(lines[1]).expect("JSON");
    let value = second
        .get("result")
        .and_then(|r| r.get("structuredContent"));
    assert_eq!(value.map(Json::write).as_deref(), Some(r#"{"result":42}"#));
}
