//! `ruchy wasm`: the module it writes prints what `ruchy run` prints.
//!
//! The tests that run a module are ignored unless asked for: they need
//! the runtime built by `wasm/build.sh`, named by `RUCHY_WASM_RUNTIME`,
//! and the binary pinned in `wasm/runtime.pin`, named by
//! `RUCHY_WASMTIME` (see `wasm/README.md`).

use std::path::PathBuf;
use std::process::{Command, Output};

/// A file holding `src`, in a directory of this test run.
fn file(name: &str, src: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, src).unwrap_or_else(|e| panic!("{e}"));
    path
}

fn ruchy() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ruchy"))
}

fn done(c: &mut Command) -> (i32, String, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = c.output().unwrap_or_else(|e| panic!("{e}"));
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap_or_default();
    (status.code().unwrap_or(-1), text(stdout), text(stderr))
}

fn var(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name}; see wasm/README.md"))
}

/// The pinned binary, about to run a module. It gives the module 4 MiB
/// of its own stack: the 512 KiB it gives by default is too little for
/// the deepest program the parser takes (see `wasm/README.md`).
fn wasmtime() -> Command {
    let mut c = Command::new(var("RUCHY_WASMTIME"));
    c.args(["run", "-W", "max-wasm-stack=4194304"]);
    c
}

/// Packs `src`, runs the module, and checks that it prints and ends as
/// `ruchy run` does. Gives what was printed.
fn same(name: &str, src: &str) -> String {
    let f = file(&format!("{name}.ruchy"), src);
    let native = done(ruchy().arg("run").arg(&f));
    let packed = done(ruchy().arg("wasm").arg(&f));
    let module = f.with_extension("wasm");
    assert_eq!(
        packed,
        (0, format!("{}\n", module.display()), String::new()),
        "{src}"
    );
    let ran = done(wasmtime().arg(&module));
    assert_eq!((ran.0, &ran.1), (native.0, &native.1), "{src}");
    // The file is `program` to the module.
    let told = native.2.replace(&f.display().to_string(), "program");
    assert_eq!(ran.2, told, "{src}");
    native.1
}

const PROGRAMS: [&str; 16] = [
    "def main : Int := 6 * 7",
    "def fib (n : Int) : Int := if n < 2 then n else fib (n - 1) + fib (n - 2)\n\
     def main : Int := fib 20",
    "def main : Int := 9223372036854775807 + 1",
    "def main : Int := 1 / 0",
    "def main : f64 := 0.1 + 0.2",
    "def main : f64 := 0.0 / 0.0",
    "def main : f64 := 0.0 * (0.0 - 1.0)",
    "def main : f64 := 1.0 / 3.0 * 1e-320",
    "def main : f32 := f64_to_f32 (1.0 / 3.0)",
    "def main : f64 := sum (map (fun x => x * x) [1.5, 2.5, 3.5])",
    "def main : Vec Int ? := map (fun x => x + 1) [1, 2, 3]",
    "def main : Result (Vec f64 ?) SolveError := cholesky [4.0, 2.0, 2.0, 5.0] 2",
    "def main : Result (Vec f64 ?) SolveError := cholesky [1.0, 2.0, 2.0, 1.0] 2",
    "def main : Result (Vec f32 ?) SolveError := lu_solve [2.0, 5.0, 4.0, 6.0] 2 [12.0, 16.0]",
    "def main : Result (Vec f32 ?) SolveError := \
     syrk [1.0, 2.0, 3.0, 4.0] 2 2 2.0 3.0 [1.0, 1.0, 1.0, 1.0]",
    "def down (n : Int) : Int := if n == 0 then 0 else 1 + down (n - 1)\n\
     def main : Int := down 100000000",
];

#[test]
#[ignore = "needs RUCHY_WASM_RUNTIME and RUCHY_WASMTIME; see wasm/README.md"]
fn a_module_prints_and_ends_as_run_does() {
    let mut printed = Vec::new();
    for (i, src) in PROGRAMS.iter().enumerate() {
        printed.push(same(&format!("same{i}"), &format!("{src}\n")));
    }
    // The programs did run: these are what three of them give.
    assert_eq!(printed[0], "42\n");
    assert_eq!(printed[1], "6765\n");
    assert_eq!(printed[5], "NaN\n");
}

#[test]
#[ignore = "needs RUCHY_WASM_RUNTIME and RUCHY_WASMTIME; see wasm/README.md"]
fn the_runtime_alone_is_the_command_line() {
    let runtime = var("RUCHY_WASM_RUNTIME");
    let (status, out, _) = done(
        Command::new(var("RUCHY_WASMTIME"))
            .arg("run")
            .arg(runtime)
            .arg("--version"),
    );
    assert_eq!(
        (status, out),
        (0, format!("ruchy {}\n", env!("CARGO_PKG_VERSION")))
    );
}

#[test]
fn a_program_that_is_not_pure_is_refused() {
    let f = file(
        "wasm_io.ruchy",
        "def main : Result Nat IoError := print \"a\"\n",
    );
    let (status, out, err) = done(ruchy().arg("wasm").arg(&f));
    assert_eq!((status, out.as_str()), (1, ""));
    assert_eq!(
        err,
        format!(
            "{}: only a `pure` program compiles to WASM, and `main` here is `io`\n",
            f.display()
        )
    );
    assert!(!f.with_extension("wasm").exists());
}

#[test]
fn a_program_with_no_main_to_run_is_refused() {
    let none = file("wasm_none.ruchy", "def f : Int := 1\n");
    let (status, _, err) = done(ruchy().arg("wasm").arg(&none));
    assert_eq!(status, 1);
    assert_eq!(
        err,
        format!("{}: the program has no `main`\n", none.display())
    );
    let takes = file("wasm_takes.ruchy", "def main (n : Int) : Int := n\n");
    let (status, _, err) = done(ruchy().arg("wasm").arg(&takes));
    assert_eq!(status, 1);
    assert_eq!(
        err,
        format!("{}: `main` takes parameters\n", takes.display())
    );
    let wrong = file("wasm_wrong.ruchy", "def main : Int := true\n");
    let (status, _, err) = done(ruchy().arg("wasm").arg(&wrong));
    assert_eq!(status, 1);
    assert!(err.starts_with(&format!("{}:1:", wrong.display())), "{err}");
}

#[test]
fn the_runtime_is_named_by_a_variable_and_must_be_one() {
    let f = file("wasm_var.ruchy", "def main : Int := 1\n");
    let (status, out, err) = done(ruchy().arg("wasm").arg(&f).env_remove("RUCHY_WASM_RUNTIME"));
    assert_eq!((status, out.as_str()), (1, ""));
    assert!(
        err.contains("RUCHY_WASM_RUNTIME does not name the runtime to pack"),
        "{err}"
    );
    assert!(err.contains("wasm/build.sh"), "{err}");
    let absent = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("no-such-runtime");
    let (status, _, err) = done(
        ruchy()
            .arg("wasm")
            .arg(&f)
            .env("RUCHY_WASM_RUNTIME", &absent),
    );
    assert_eq!(status, 1);
    assert!(
        err.starts_with(&format!(
            "{}: the runtime {}: ",
            f.display(),
            absent.display()
        )),
        "{err}"
    );
    let text = file("wasm_not_a_runtime", "text");
    let (status, _, err) = done(ruchy().arg("wasm").arg(&f).env("RUCHY_WASM_RUNTIME", &text));
    assert_eq!(status, 1);
    assert_eq!(
        err,
        format!("{}: the runtime is not a WebAssembly module\n", f.display())
    );
    assert!(!f.with_extension("wasm").exists());
}

#[test]
#[ignore = "needs RUCHY_WASM_RUNTIME and RUCHY_WASMTIME; see wasm/README.md"]
fn a_deep_program_has_room() {
    // A sum of 999 terms, inside 60 `if`s.
    let mut body = vec!["1"; 999].join(" + ");
    for _ in 0..60 {
        body = format!("(if true then {body} else 0)");
    }
    let printed = same("deep", &format!("def main : Int := {body}\n"));
    assert_eq!(printed, "999\n");
}

#[test]
fn the_module_is_not_written_over_the_program_or_the_runtime() {
    let src = "def main : Int := 1\n";
    let named = file("wasm_named.wasm", src);
    let (status, out, err) = done(ruchy().arg("wasm").arg(&named));
    assert_eq!((status, out.as_str()), (1, ""));
    assert_eq!(
        err,
        format!(
            "{}: the module would be written over the program\n",
            named.display()
        )
    );
    assert_eq!(std::fs::read_to_string(&named).unwrap_or_default(), src);

    let f = file("wasm_over.ruchy", src);
    let runtime = file("wasm_over.wasm", "the runtime");
    // Named another way, it is the same file.
    let other = runtime.with_file_name(".").join("wasm_over.wasm");
    for name in [&runtime, &other] {
        let (status, out, err) = done(ruchy().arg("wasm").arg(&f).env("RUCHY_WASM_RUNTIME", name));
        assert_eq!((status, out.as_str()), (1, ""));
        assert_eq!(
            err,
            format!(
                "{}: the module would be written over the runtime\n",
                f.display()
            )
        );
    }
    assert_eq!(
        std::fs::read_to_string(&runtime).unwrap_or_default(),
        "the runtime"
    );
}

/// A minimal module that `ruchy wasm` takes for a runtime: one global,
/// exported under the name of the block, and an empty data section.
const RUNTIME: [u8; 38] = [
    0, b'a', b's', b'm', 1, 0, 0, 0, // header
    6, 6, 1, 0x7f, 0, 0x41, 8, 0x0b, // one global: i32, constant 8
    7, 17, 1, 13, b'r', b'u', b'c', b'h', b'y', b'_', b'p', b'r', b'o', b'g', b'r', b'a', b'm', 3,
    0, // exported as `ruchy_program`
    11, 1, 0, // no data segments
];

/// A program in YAML, in the English form or as a spoken transcript is
/// packed with its form beside its length.
#[test]
fn the_form_of_a_program_is_packed_with_it() {
    let runtime = file("wasm_form_runtime", "");
    std::fs::write(&runtime, RUNTIME).unwrap_or_else(|e| panic!("{e}"));
    let forms = [
        ("wasm_form.ruchy", "def main : Int := 1\n", 0),
        ("wasm_form_y.yaml", "def: main\nreturns: Int\nbody: 1\n", 1),
        ("wasm_form_e.en", "define main giving Int as 1\n", 2),
        ("wasm_form_v.voice", "define main giving Int as one\n", 2),
    ];
    for (name, src, form) in forms {
        let f = file(name, src);
        let module = f.with_extension("wasm");
        let ran = done(
            ruchy()
                .arg("wasm")
                .arg(&f)
                .env("RUCHY_WASM_RUNTIME", &runtime),
        );
        assert_eq!(ran, (0, format!("{}\n", module.display()), String::new()));
        let made = std::fs::read(&module).unwrap_or_default();
        let mut tail = vec![src.len() as u8, 0, 0, form];
        tail.extend(src.as_bytes());
        assert!(made.ends_with(&tail), "{name}");
    }
}

/// Each benchmark program, packed from each of its forms, prints what
/// `ruchy run` prints of the terse form.
#[test]
#[ignore = "needs RUCHY_WASM_RUNTIME and RUCHY_WASMTIME; see wasm/README.md"]
fn a_module_of_any_form_prints_what_the_terse_form_prints() {
    let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus");
    let read = |name: &str, ext: &str| {
        let from = corpus.join(format!("{name}.{ext}"));
        std::fs::read_to_string(&from).unwrap_or_else(|e| panic!("{}: {e}", from.display()))
    };
    let form = |ext: &str| {
        let mut count = 0;
        for name in [
            "calls", "cholesky", "float", "fold", "list", "loop", "record", "vector",
        ] {
            let f = file(&format!("forms_{ext}_{name}.{ext}"), &read(name, ext));
            let module = f.with_extension("wasm");
            let packed = done(ruchy().arg("wasm").arg(&f));
            assert_eq!(
                packed,
                (0, format!("{}\n", module.display()), String::new())
            );
            // What is new in each module is the program. The code around it is
            // that of the tests above, which have wasmtime's usual compiler;
            // this one takes a fifth of the time for it.
            let ran = done(wasmtime().args(["-C", "compiler=winch"]).arg(&module));
            let want = read(name, "out");
            assert_eq!(ran, (0, want, String::new()), "{name}.{ext}");
            count += 1;
        }
        count
    };
    let count: i32 = std::thread::scope(|s| {
        let all = ["ruchy", "yaml", "en", "voice"].map(|ext| s.spawn(move || form(ext)));
        all.map(|one| one.join().expect("a form")).iter().sum()
    });
    assert_eq!(count, 32);
}

#[cfg(unix)]
#[test]
fn a_link_with_the_name_of_the_module_is_replaced_not_written_through() {
    let src = "def main : Int := 1\n";
    let runtime = file("wasm_link_runtime", "");
    std::fs::write(&runtime, RUNTIME).unwrap_or_else(|e| panic!("{e}"));
    for (name, hard) in [("wasm_soft", false), ("wasm_hard", true)] {
        let f = file(&format!("{name}.ruchy"), src);
        let module = f.with_extension("wasm");
        let _ = std::fs::remove_file(&module);
        let linked = if hard {
            std::fs::hard_link(&f, &module)
        } else {
            std::os::unix::fs::symlink(&f, &module)
        };
        linked.unwrap_or_else(|e| panic!("{e}"));
        let (status, out, err) = done(
            ruchy()
                .arg("wasm")
                .arg(&f)
                .env("RUCHY_WASM_RUNTIME", &runtime),
        );
        assert_eq!(
            (status, out, err),
            (0, format!("{}\n", module.display()), String::new())
        );
        // The program is as it was, and the module is a file of its own.
        assert_eq!(std::fs::read_to_string(&f).unwrap_or_default(), src);
        let made = std::fs::read(&module).unwrap_or_default();
        assert!(made.starts_with(b"\0asm"));
        let kind = std::fs::symlink_metadata(&module).map(|m| m.file_type().is_file());
        assert_eq!(kind.ok(), Some(true));
        // Nothing else is left beside it.
        let dir = std::fs::read_dir(env!("CARGO_TARGET_TMPDIR")).unwrap_or_else(|e| panic!("{e}"));
        let left = dir
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with(name))
            .count();
        assert_eq!(left, 2);
    }
}
