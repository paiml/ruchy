//! One program through every engine: what most tests of the repository ask.
#![allow(dead_code)]

use ruchy::vm::{run_with, Engine};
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

/// What an engine gives for a program.
pub fn by(engine: Engine, src: &str) -> String {
    let out = run_with(&lowered(src), &mut Vec::new(), engine);
    out.unwrap_or_else(|e| panic!("{engine:?}: {e}\n{src}"))
        .trim()
        .to_string()
}

/// What the Rust written for a program gives.
pub fn by_rust(src: &str) -> String {
    let dir = fresh("rust");
    let (text, program) = (dir.join("main.rs"), dir.join("main"));
    let module = lowered(src);
    let main_is_result = module
        .fns
        .iter()
        .find(|f| f.name == "main")
        .is_some_and(|f| {
            matches!(
                &f.ret,
                ruchy::types::Ty::Named(name, args) if name == "Result" && args.len() == 2
            )
        });
    let rust = ruchy::rust::emit(&module, "main.ruchy").expect("Rust");
    std::fs::write(&text, &rust).expect("write");
    let mut rustc = Command::new("rustc");
    let made = rustc
        .args(["-O", "--edition=2021", "-o"])
        .args([&program, &text]);
    let made = made.output().expect("rustc starts");
    let err = String::from_utf8_lossy(&made.stderr);
    assert!(made.status.success(), "rustc: {err}\n{rust}");
    let out = Command::new(&program).output().expect("the program starts");
    std::fs::remove_dir_all(&dir).expect("remove");
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let want_code = if main_is_result
        && stdout
            .lines()
            .last()
            .is_some_and(|line| line.starts_with("Err "))
    {
        1
    } else {
        0
    };
    assert_eq!(out.status.code(), Some(want_code), "the program: {out:?}");
    stdout
}

/// Interpreter, machine code and direct WASM of less than 4 KiB give the same:
/// that.
pub fn engines(src: &str) -> String {
    let vm = by(Engine::Interpreter, src);
    assert_eq!(
        by(Engine::Jit, src),
        vm,
        "machine code, then interpreter\n{src}"
    );
    let wasm = direct(src);
    assert!(wasm.len() < 4096, "{} bytes of WASM\n{src}", wasm.len());
    if let Some(wasm) = in_wasmtime(&wasm) {
        // wasmtime writes the float 20.0 as 20.
        let bits = |text: &str| text.parse::<f64>().map(f64::to_bits).ok();
        let same = wasm == vm || (vm.contains('.') && bits(&wasm) == bits(&vm));
        assert!(same, "WASM {wasm}, interpreter {vm}\n{src}");
    }
    vm
}

/// The interpreter gives `value`, every obligation is proven, and what is known
/// at the last one of the first function holds one of these.
pub fn simplified(src: &str, value: &str, known: &[&str]) {
    let module = lowered(src);
    assert_eq!(by(Engine::Interpreter, src), value, "{src}");
    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(known.iter().any(|k| last.contains(k)), "{last}\n{src}");
    proven(src);
}

/// The engines give this value, and a loop that is never reached costs less
/// than 32 bytes: the second program is the first without it.
pub fn pruned(src: &str, without: &str, value: &str) {
    assert_eq!(engines(src), value, "{src}");
    let (with, without) = (direct(src).len(), direct(without).len());
    assert!(with < without + 32, "{with} bytes, and {without}\n{src}");
}

/// Every engine gives `value`, and the WASM is smaller than that of a program
/// that hides from the compiler what `src` shows.
pub fn smaller(src: &str, hidden: &str, value: &str) {
    assert_eq!(engines(src), value, "{src}");
    let (small, large) = (direct(src).len(), direct(hidden).len());
    assert!(small < large, "{small} bytes, not less than {large}\n{src}");
}

/// Where there is a Lean, it proves every obligation of the program.
pub fn proven(src: &str) {
    if let Some(said) = proof(src) {
        assert!(said.status.success(), "not all proven:\n{said:?}\n{src}");
        let text = String::from_utf8_lossy(&said.stdout);
        let some = text.lines().any(|l| l.ends_with(": proven"));
        assert!(some, "nothing to prove:\n{text}\n{src}");
    }
}

/// Where there is a Lean, this is a line of what `ruchy prove` says.
pub fn proof_says(src: &str, line: &str) {
    if let Some(said) = proof(src) {
        let text = String::from_utf8_lossy(&said.stdout);
        assert!(text.lines().any(|l| l == line), "{text}\n{src}");
    }
}

/// What `ruchy prove --strict` says, where there is a Lean.
fn proof(src: &str) -> Option<Output> {
    std::env::var_os("RUCHY_LEAN")?;
    let dir = fresh("proof");
    let file = dir.join("main.ruchy");
    std::fs::write(&file, src).expect("write");
    let said = ruchy(&["prove", "--strict", file.to_str().expect("UTF-8")]);
    std::fs::remove_dir_all(&dir).expect("remove");
    Some(said)
}

/// The Rust written for a program gives what the interpreter gives.
pub fn rust_agrees(src: &str) {
    assert_eq!(by_rust(src), by(Engine::Interpreter, src), "{src}");
}

/// The obligations of a module, each marked with what this Lean says of it.
pub fn marked(module: &ruchy::ir::Module, lean: &str) -> Vec<ruchy::oblige::Obligation> {
    let mut all = ruchy::oblige::all(module, &[]);
    let file = fresh("lean").join("main.lean");
    std::fs::write(&file, ruchy::vc::file(module, &all)).expect("write");
    let out = Command::new(lean).arg(&file).output().expect("Lean starts");
    std::fs::remove_dir_all(file.parent().expect("its directory")).expect("remove");
    ruchy::vc::mark(module, &mut all, &String::from_utf8_lossy(&out.stdout)).expect("mark");
    all
}

/// The command line inside this process: its status, and what it writes to
/// both outputs.
pub fn run_cli(args: &[&str]) -> (u8, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = ruchy::cli::run(&args, &mut out, &mut err);
    let text = |bytes| String::from_utf8(bytes).expect("UTF-8");
    (status, text(out), text(err))
}
