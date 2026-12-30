//! VM + compiled-Rust differential parity tests for the pure `json_get` built-in.

use std::fmt::Write as _;
use std::process::Command;

/// Encodes a Rust string as a Ruchy string literal (matching `src/lex.rs`).
fn ruchy_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Formats an expected `Ok(s)` using the exact quoting of `ruchy::value::show`.
fn ok_shown(s: &str) -> String {
    let mut out = String::from("Ok \"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_ascii_control() => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[test]
fn json_get_vm_and_compiled_rust_parity_across_paths_escapes_and_errors() {
    let doc = r#"{"number":42,"state":"OPEN","author":{"login":"bot"},"labels":[{"name":"p0"}],"ok":true,"empty":null}"#;
    let esc_doc = r#"{"s":"\"\\\/\b\f\n\r\t\u0001\u00e9\ud83d\ude00é😀"}"#;
    let depth_64 = format!("{}{}", "[".repeat(64), "]".repeat(64));
    let depth_65 = format!("{}{}", "[".repeat(65), "]".repeat(65));
    let obj_depth_65 = format!(
        "{}{}",
        r#"{"a":"#.repeat(65),
        "1".to_string() + &"}".repeat(65)
    );

    let cases: Vec<(&str, &str, &str, String)> = vec![
        // Basic object, nested, array, dot-prefix, and root paths
        ("state", doc, "state", ok_shown("OPEN")),
        ("dot_state", doc, ".state", ok_shown("OPEN")),
        ("number", doc, "number", ok_shown("42")),
        ("author_login", doc, "author.login", ok_shown("bot")),
        ("dot_author_login", doc, ".author.login", ok_shown("bot")),
        ("labels_0_name", doc, "labels.0.name", ok_shown("p0")),
        ("bool", doc, "ok", ok_shown("true")),
        ("null", doc, "empty", ok_shown("null")),
        ("obj_val", doc, "author", ok_shown(r#"{"login":"bot"}"#)),
        ("arr_val", doc, "labels", ok_shown(r#"[{"name":"p0"}]"#)),
        ("root_empty", doc, "", ok_shown(doc)),
        ("root_dot", doc, ".", ok_shown(doc)),
        ("arr_root", r#"[{"number":7}]"#, ".0.number", ok_shown("7")),
        // Escapes, Unicode, surrogate pairs, and control-char re-serialization (\b, \f, \u0001)
        (
            "esc_leaf",
            esc_doc,
            "s",
            ok_shown("\"\\/\u{8}\u{c}\n\r\t\u{1}é😀é😀"),
        ),
        (
            "esc_roundtrip",
            esc_doc,
            "",
            ok_shown(r#"{"s":"\"\\/\u0008\u000c\n\r\t\u0001é😀é😀"}"#),
        ),
        // Numbers: -0, -0.0, 0, i64 bounds, u64::MAX, floats
        ("neg_zero", "-0", "", ok_shown("-0.0")),
        ("neg_zero_f", "-0.0", "", ok_shown("-0.0")),
        ("zero", "0", "", ok_shown("0")),
        (
            "i64_max",
            "9223372036854775807",
            "",
            ok_shown("9223372036854775807"),
        ),
        (
            "i64_min",
            "-9223372036854775808",
            "",
            ok_shown("-9223372036854775808"),
        ),
        (
            "u64_max",
            "18446744073709551615",
            "",
            ok_shown("18446744073709551615"),
        ),
        ("float_exp", "1.5e2", "", ok_shown("150.0")),
        // Depth limit: 64 accepted, 65 refused
        ("depth_64", &depth_64, "", ok_shown(&depth_64)),
        ("depth_65", &depth_65, "", "Err NotText".to_string()),
        ("obj_depth_65", &obj_depth_65, "", "Err NotText".to_string()),
        // Malformed JSON -> Err NotText
        ("malformed_brace", "{", "state", "Err NotText".to_string()),
        ("empty_input", "", "", "Err NotText".to_string()),
        ("spaces_only", "   ", "", "Err NotText".to_string()),
        (
            "trailing_garbage",
            r#"{"a":1} 2"#,
            "a",
            "Err NotText".to_string(),
        ),
        (
            "duplicate_keys",
            r#"{"a":1,"a":2}"#,
            "a",
            "Err NotText".to_string(),
        ),
        ("leading_zero", "01", "", "Err NotText".to_string()),
        (
            "lone_high_surrogate",
            r#""\ud83d""#,
            "",
            "Err NotText".to_string(),
        ),
        (
            "lone_low_surrogate",
            r#""\ude00""#,
            "",
            "Err NotText".to_string(),
        ),
        (
            "bad_surrogate_pair",
            r#""\ud83d\u0041""#,
            "",
            "Err NotText".to_string(),
        ),
        ("raw_tab_in_str", "\"a\tb\"", "", "Err NotText".to_string()),
        ("raw_nul_in_str", "\"a\0b\"", "", "Err NotText".to_string()),
        // Missing keys and invalid/out-of-bounds indices -> Err NotFound
        ("missing_key", doc, "missing", "Err NotFound".to_string()),
        (
            "oob_index",
            doc,
            "labels.1.name",
            "Err NotFound".to_string(),
        ),
        ("non_num_index", doc, "labels.x", "Err NotFound".to_string()),
        ("signed_index", doc, "labels.+0", "Err NotFound".to_string()),
        (
            "scalar_descent",
            doc,
            "state.sub",
            "Err NotFound".to_string(),
        ),
    ];

    // Build a single pure Ruchy program returning all results in a Vec.
    let items: Vec<String> = cases
        .iter()
        .map(|(_, json, path, _)| format!("json_get {} {}", ruchy_str(json), ruchy_str(path)))
        .collect();
    let src = format!(
        "def main : Vec (Result Str IoError) ? := [{}]\n",
        items.join(", ")
    );

    let ast = ruchy::parse::parse(&src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);

    // 1. Run in the interpreter (VM).
    let vm_text = ruchy::vm::run(&module).expect("vm run");

    // 2. Transpile to Rust, verify on-demand runtime isolation, compile with rustc, and run.
    let rs = ruchy::rust::emit(&module, "json_get_parity.ruchy").expect("rust emit");
    assert!(
        rs.contains("fn json_get("),
        "expected RUNTIME_JSON in output"
    );
    assert!(
        !rs.contains("fn read_file("),
        "pure json_get program should not pull in RUNTIME_IO"
    );

    let dir = std::env::temp_dir().join(format!("ruchy-json-get-parity-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rs_path = dir.join("json_get_parity.rs");
    let bin_path = dir.join("json_get_parity_bin");
    std::fs::write(&rs_path, &rs).unwrap();

    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let built = Command::new(rustc)
        .args(["--edition", "2021", "-o"])
        .arg(&bin_path)
        .arg(&rs_path)
        .output()
        .expect("run rustc");
    assert!(
        built.status.success(),
        "rustc failed:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let ran = Command::new(&bin_path).output().expect("run compiled bin");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        ran.status.success(),
        "compiled binary failed:\n{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let rust_text = String::from_utf8(ran.stdout)
        .expect("utf8 stdout")
        .trim_end_matches('\n')
        .to_string();

    // Exact byte-for-byte parity between VM and compiled Rust.
    assert_eq!(vm_text, rust_text, "VM vs compiled Rust mismatch");

    // Verify against expected formatted list.
    let expected = format!(
        "[{}]",
        cases
            .iter()
            .map(|(_, _, _, want)| want.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    assert_eq!(vm_text, expected, "unexpected json_get results");
}
