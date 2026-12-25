//! One program through every engine: what most tests of the repository ask.

use std::path::PathBuf;
use std::process::{Command, Output};

/// The `ruchy` of this build.
pub fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

/// The same, run with these arguments.
pub fn ruchy(args: &[&str]) -> Output {
    let mut command = Command::new(bin());
    command.args(args).output().expect("ruchy starts")
}

/// The same, where it has to end well: its output.
pub fn ruchy_says(args: &[&str]) -> String {
    let out = ruchy(args);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "ruchy {args:?}: {err}");
    String::from_utf8(out.stdout).expect("UTF-8")
}

pub fn lowered(src: &str) -> ruchy::ir::Module {
    let ast = ruchy::parse::parse(src).unwrap_or_else(|e| panic!("parse: {e:?}\n{src}"));
    let typed = ruchy::check::check(&ast).unwrap_or_else(|e| panic!("check: {e:?}\n{src}"));
    ruchy::lower::lower(&typed)
}

/// Direct WASM of a program.
pub fn direct(src: &str) -> Vec<u8> {
    ruchy::wasm::emit::emit_direct(&lowered(src), &[]).expect("direct WASM")
}

/// The wasmtime to test with. None is an error where `RUCHY_REQUIRE_WASMTIME` is 1.
pub fn wasmtime() -> Option<PathBuf> {
    let path = std::env::var_os("RUCHY_WASMTIME").map(PathBuf::from);
    let found = path.filter(|p| p.exists());
    let required = std::env::var("RUCHY_REQUIRE_WASMTIME").is_ok_and(|v| v == "1");
    assert!(found.is_some() || !required, "RUCHY_WASMTIME names no file");
    found
}

/// What `main` of a module gives in wasmtime; `None` without a wasmtime.
pub fn in_wasmtime(wasm: &[u8]) -> Option<String> {
    let wasmtime = wasmtime()?;
    let file = fresh("wasm").join("main.wasm");
    std::fs::write(&file, wasm).expect("write");
    let mut run = Command::new(wasmtime);
    let out = run.args(["--invoke", "main"]).arg(&file).output();
    let out = out.expect("wasmtime starts");
    std::fs::remove_dir_all(file.parent().expect("its directory")).expect("remove");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "wasmtime: {err}");
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// A new, empty directory. No two calls get the same one.
pub fn fresh(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let (id, n) = (std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let dir = std::env::temp_dir().join(format!("ruchy-{name}-{id}-{n}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a new directory");
    dir
}
