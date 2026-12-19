//! The benchmark programs of `corpus/`: each gives its recorded result
//! on the interpreter and on the JIT.

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::vm::{run_with, Engine};
use std::path::PathBuf;

/// The names of the programs, in order.
fn names() -> Vec<String> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus");
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir).expect("the corpus") {
        let path = entry.expect("an entry").path();
        if path.extension().is_some_and(|e| e == "ruchy") {
            let stem = path.file_stem().and_then(|s| s.to_str());
            names.push(stem.expect("a name").to_string());
        }
    }
    names.sort();
    names
}

fn text(name: &str, extension: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus");
    let path = dir.join(format!("{name}.{extension}"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn the_corpus_is_the_programs_the_specification_measures() {
    assert_eq!(
        names(),
        ["calls", "cholesky", "float", "fold", "list", "loop", "record", "vector"]
    );
    // Each but `cholesky` has a reference in hand-written Rust.
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus");
    for name in names().iter().filter(|name| *name != "cholesky") {
        assert!(dir.join(format!("{name}.rs")).is_file(), "{name}");
    }
}

#[test]
fn each_program_gives_its_recorded_result_on_both_engines() {
    for name in names() {
        let parsed = parse(&text(&name, "ruchy")).unwrap_or_else(|e| panic!("{name}: {e}"));
        let module = lower(&check(&parsed).unwrap_or_else(|e| panic!("{name}: {e}")));
        let want = text(&name, "out");
        for engine in [Engine::Interpreter, Engine::Jit] {
            let mut printed = Vec::new();
            let value = run_with(&module, &mut printed, engine);
            let value = value.unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(printed.is_empty(), "{name} prints");
            assert_eq!(format!("{value}\n"), want, "{name}");
        }
    }
}
