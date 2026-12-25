//! EXHAUSTIVE 7,010+ SIMS PARSE & TYPE-CHECK GATE (v5.1100.0):
//! Parses and type-checks EVERY `.ruchy` simulation in `examples/wasm/` so no
//! built-in shadowing or syntax/type regression can ever sneak into the ecosystem.

#[test]
fn wave1100_all_7010_flagship_sims_parse_and_typecheck_cleanly() {
    let mut files: Vec<_> = std::fs::read_dir("examples/wasm")
        .expect("read examples/wasm")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("ruchy"))
        .collect();
    files.sort();
    assert!(
        files.len() >= 7000,
        "expected >= 7000 flagship sims, got {}",
        files.len()
    );
    for path in &files {
        let src = std::fs::read_to_string(path).expect("read sim");
        let ast = ruchy::parse::parse(&src)
            .unwrap_or_else(|e| panic!("{}: parse failed: {e}", path.display()));
        ruchy::check::check(&ast)
            .unwrap_or_else(|e| panic!("{}: check failed: {e}", path.display()));
    }
}
