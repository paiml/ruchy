//! The Rust of a program, built and compared with the interpreter.

use ruchy::oblige::{all, Status};
use std::path::Path;
use std::process::Command;

/// The Rust of `src`, with every check proven or none.
pub fn rust(src: &str, proven: bool) -> String {
    let parsed = ruchy::parse::parse(src).unwrap_or_else(|e| panic!("{e:?}\n{src}"));
    let typed = ruchy::check::check(&parsed).unwrap_or_else(|e| panic!("{e:?}\n{src}"));
    let module = ruchy::lower::lower(&typed);
    let mut found = all(&module, &[]);
    for o in &mut found {
        o.status = Status::Proven;
    }
    if proven {
        ruchy::rust::emit_proven(&module, "t.ruchy", &found).unwrap()
    } else {
        ruchy::rust::emit(&module, "t.ruchy").unwrap()
    }
}

/// Builds the Rust of `src` and compares what it prints and how it ends
/// with the interpreter. Gives the Rust and what was printed.
pub fn both(name: &str, src: &str, proven: bool) -> (String, String) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("emitted-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.ruchy"), src).unwrap();
    let text = rust(src, proven);
    std::fs::write(dir.join("t.rs"), &text).unwrap();
    let flags = ["--edition", "2021", "-O", "-C", "debug-assertions=on"];
    let built = Command::new("rustc")
        .args(flags)
        .args(["-o", "t", "t.rs"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(built.status.success(), "{name}: {built:?}");
    let native = Command::new(dir.join("t")).output().unwrap();
    let spec = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .args(["run", "--engine", "vm", "t.ruchy"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let words = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let (out, want) = (words(&native.stdout), words(&spec.stdout));
    assert_eq!(out, want, "{name}: {}", words(&native.stderr));
    assert_eq!(native.status.code(), spec.status.code(), "{name}");
    (text, out)
}
