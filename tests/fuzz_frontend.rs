//! M3 (#454): Deterministic, zero-dependency in-tree fuzzers for the
//! front end (`parse`), YAML skin (`yaml::parse`), controlled English
//! skin (`english::parse`), JSON reader (`json::read`), and MCP stdio
//! dispatcher (`mcp::serve`). Zero panics allowed.

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[(self.next() as usize) % xs.len()]
    }
}

#[test]
fn fuzz_terse_yaml_english_and_json_never_panic() {
    let mut rng = Rng(0x5EED_CAFE_5002);
    let terse_toks = [
        "def",
        "main",
        "Int",
        "Nat",
        "f64",
        "Bool",
        "Str",
        "Vec",
        "Fin",
        ":=",
        ":",
        "(",
        ")",
        "[",
        "]",
        "{",
        "}",
        "+",
        "-",
        "*",
        "/",
        "%",
        "if",
        "then",
        "else",
        "for",
        "in",
        "0..10",
        "do",
        "while",
        "let",
        "mut",
        "requires",
        "ensures",
        "total",
        "pure",
        "io",
        "secret",
        "match",
        "|",
        "=>",
        "0",
        "1",
        "99999999999999999999",
        "\"abc\"",
        "\n",
        "  ",
        "\t",
        "-- comment\n",
        "x",
        "y",
    ];
    let yaml_toks = [
        "def: ",
        "args: ",
        "returns: ",
        "body: ",
        "requires: ",
        "ensures: ",
        "---",
        "\n",
        "  ",
        "{",
        "}",
        "[",
        "]",
        ":",
        "Int",
        "main",
        "x",
        "\"",
        "'",
        "|",
        ">",
        "&a",
        "*a",
        "\t",
        "0",
        "if a then b else c",
    ];
    let en_toks = [
        "define", "main", "taking", "of", "giving", "as", "if", "is", "less", "than", "then",
        "else", "plus", "minus", "times", "one", "two", "twenty", "billion", "let", "be", "end",
        "\n", "  ", "foo",
    ];
    let json_toks = [
        "{", "}", "[", "]", ":", ",", "\"", "a", "b", "true", "false", "null", "0", "-1", "1e999",
        "\\uD800", "\\n", "\\\"", " ", "\x00",
    ];

    // 2,500 structured-mutation inputs per parser = 10,000 inputs in fast CI
    for _ in 0..2500 {
        let n = (rng.next() % 24) + 1;
        let s: String = (0..n)
            .map(|_| *rng.pick(&terse_toks))
            .collect::<Vec<_>>()
            .join(" ");
        let _ = ruchy::parse::parse(&s);

        let s: String = (0..n).map(|_| *rng.pick(&yaml_toks)).collect();
        let _ = ruchy::yaml::parse(&s);

        let s: String = (0..n)
            .map(|_| *rng.pick(&en_toks))
            .collect::<Vec<_>>()
            .join(" ");
        let _ = ruchy::english::parse(&s);

        let s: String = (0..n).map(|_| *rng.pick(&json_toks)).collect();
        let _ = ruchy::json::read(&s);
    }
}

#[test]
fn fuzz_mcp_stdio_never_panics_on_malformed_lines() {
    let src = "tool def add (a : Int) (b : Int) : Int := a + b\ndef main : Int := 0\n";
    let prog = ruchy::parse::parse(src).expect("parse");
    let checked = ruchy::check::check(&prog).expect("check");
    let module = ruchy::lower::lower(&checked);
    let tools: Vec<_> = checked
        .fns
        .iter()
        .filter(|f| f.tool)
        .map(|f| ruchy::mcp::tool_of(f, &checked.types).expect("tool"))
        .collect();

    let mut rng = Rng(0xABCD_1234_5678);
    let frags = [
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"add\",\"arguments\":{\"a\":1,\"b\":2}}}",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}",
        "{\"jsonrpc\":\"2.0\",\"id\":null,\"method\":\"unknown\"}",
        "{}",
        "[]",
        "not json",
        "{\"a\":1,\"a\":2}",
        "",
    ];
    let mut payload = String::new();
    for _ in 0..200 {
        let line: &&str = rng.pick(&frags);
        payload.push_str(line);
        payload.push('\n');
    }
    let mut input = std::io::Cursor::new(payload.into_bytes());
    let mut out = Vec::new();
    let _ = ruchy::mcp::serve(&module, &tools, &mut input, &mut out);
}
