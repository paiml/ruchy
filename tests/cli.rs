//! The command line, through `cli::run` and through the binary itself.

use ruchy::cli::{run, run_os, FAULTED, OK, REJECTED, USAGE};
use std::path::PathBuf;
use std::process::Command;

/// A file holding `src`, in a directory of this test run.
fn file(name: &str, src: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join(name);
    std::fs::write(&path, src).unwrap_or_else(|e| panic!("{e}"));
    path.to_string_lossy().into_owned()
}

/// The exit status, standard output and standard error of a command.
fn ruchy(args: &[&str]) -> (u8, String, String) {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = run(&args, &mut out, &mut err);
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap_or_default();
    (status, text(out), text(err))
}

/// The same through the binary, as it is for a user who has no Lean.
fn without_lean(args: &[&str]) -> (u8, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ruchy"));
    let o = command.args(args).env_remove("RUCHY_LEAN").output();
    let o = o.expect("the binary runs");
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap_or_default();
    let status = o.status.code().and_then(|n| u8::try_from(n).ok());
    (status.expect("a status"), text(o.stdout), text(o.stderr))
}

#[test]
fn run_prints_what_main_gives() {
    let f = file("ok.ruchy", "def main : Int := 6 * 7\n");
    assert_eq!(ruchy(&["run", &f]), (OK, "42\n".to_string(), String::new()));
}

#[test]
fn a_fault_is_reported_with_its_own_status() {
    let f = file("fault.ruchy", "def main : Int := 1 / 0\n");
    let (status, out, err) = ruchy(&["run", &f]);
    assert_eq!((status, out.as_str()), (FAULTED, ""));
    assert_eq!(err, format!("{f}: fault: division by zero\n"));
}

#[test]
fn a_compile_error_names_the_file_line_and_column() {
    let syntax = file("syntax.ruchy", "def main : Int := (\n");
    let (status, out, err) = ruchy(&["run", &syntax]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    assert!(err.starts_with(&format!("{syntax}:1:")), "{err}");

    let types = file("types.ruchy", "def main : Int :=\n  true\n");
    let (status, _, err) = ruchy(&["check", &types]);
    assert_eq!(status, REJECTED);
    assert!(err.starts_with(&format!("{types}:2:3: ")), "{err}");
}

#[test]
fn check_does_not_run_the_program() {
    let f = file("good.ruchy", "def main : Int := 1 / 0\n");
    assert_eq!(ruchy(&["check", &f]), (OK, String::new(), String::new()));
}

#[test]
fn ir_prints_the_dump() {
    let f = file("ir.ruchy", "def main : Int := 1\n");
    let (status, out, err) = ruchy(&["ir", &f]);
    assert_eq!((status, err.as_str()), (OK, ""));
    assert!(
        out.ends_with("fn main() -> Int\n body\n  r0: Int = const 1\n  ret r0\n"),
        "{out}"
    );
}

#[test]
fn a_file_that_cannot_be_read_is_rejected() {
    let (status, out, err) = ruchy(&["run", "/nowhere/at/all.ruchy"]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    assert!(err.starts_with("/nowhere/at/all.ruchy: "), "{err}");
}

#[test]
fn a_program_without_a_main_to_run_is_rejected() {
    let none = file("none.ruchy", "def f : Int := 1\n");
    let (status, out, err) = ruchy(&["run", &none]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    assert_eq!(err, format!("{none}: the program has no `main`\n"));
    let params = file("params.ruchy", "def main (x : Int) : Int := x\n");
    let (status, _, err) = ruchy(&["run", &params]);
    assert_eq!(status, REJECTED);
    assert_eq!(err, format!("{params}: `main` takes parameters\n"));
    // `check` accepts both: a file of definitions is a good program.
    assert_eq!(ruchy(&["check", &none]).0, OK);
}

#[cfg(unix)]
#[test]
fn an_argument_that_is_not_unicode_is_a_bad_command_line() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let bad = OsString::from_vec(vec![b'a', 0xff]);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args = [OsString::from("run"), bad.clone()];
    assert_eq!(run_os(args.into_iter(), &mut out, &mut err), USAGE);
    assert!(out.is_empty());
    assert!(String::from_utf8_lossy(&err).starts_with("ruchy: "));
    // And through the binary: no panic, the same status.
    let o = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .arg("run")
        .arg(&bad)
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn run_os_is_run_on_unicode_arguments() {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args = [std::ffi::OsString::from("--version")];
    assert_eq!(run_os(args.into_iter(), &mut out, &mut err), OK);
    assert!(out.starts_with(b"ruchy "));
}

#[test]
fn version_and_help() {
    let version = format!("ruchy {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(ruchy(&["--version"]), (OK, version, String::new()));
    let (status, out, err) = ruchy(&["--help"]);
    assert_eq!((status, err.as_str()), (OK, ""));
    assert!(out.starts_with("usage: ruchy <command> [--strict] <file>\n"));
}

#[test]
fn a_bad_command_line_prints_the_usage() {
    for args in [
        &[][..],
        &["run"],
        &["fly", "x"],
        &["run", "a", "b"],
        &["--nope"],
    ] {
        let (status, out, err) = ruchy(args);
        assert_eq!((status, out.as_str()), (USAGE, ""), "{args:?}");
        assert!(err.starts_with("ruchy: "), "{err}");
        assert!(
            err.contains("usage: ruchy <command> [--strict] <file>"),
            "{err}"
        );
    }
    assert!(ruchy(&["fly", "x"])
        .2
        .starts_with("ruchy: unknown command `fly`\n"));
}

#[test]
fn a_closed_stream_does_not_change_the_status() {
    struct Closed;
    impl std::io::Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    assert!(std::io::Write::flush(&mut Closed).is_ok());
    assert_eq!(
        run(&["--version".to_string()], &mut Closed, &mut Closed),
        OK
    );
    assert_eq!(run(&[], &mut Closed, &mut Closed), USAGE);
}

#[test]
fn the_binary_is_the_same_command() {
    let f = file("bin.ruchy", "def main : Int := 6 * 7\n");
    let run = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_ruchy"))
            .args(args)
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        (
            o.status.code(),
            String::from_utf8_lossy(&o.stdout).into_owned(),
        )
    };
    assert_eq!(run(&["run", &f]), (Some(0), "42\n".to_string()));
    assert_eq!(run(&[]), (Some(2), String::new()));
}

#[test]
fn check_notes_a_total_function_that_is_not_proven() {
    let src = "total def spin (n : Nat) : Nat := spin n\ndef main : Int := 1\n";
    let f = file("spin.ruchy", src);
    let note = "1:35: note: `spin` is not proven to end: \
                no parameter gets smaller at every call to itself\n";
    assert_eq!(
        ruchy(&["check", &f]),
        (OK, String::new(), format!("{f}:{note}"))
    );
    // Without `--strict` the program runs, and `run` and `ir` say nothing.
    assert_eq!(ruchy(&["run", &f]), (OK, "1\n".to_string(), String::new()));
    let (status, out, err) = ruchy(&["ir", &f]);
    assert_eq!((status, err.as_str()), (OK, ""));
    assert!(out.contains("\nfn spin(r0: Nat) -> Nat\n"), "{out}");
}

#[test]
fn strict_rejects_a_total_function_that_is_not_proven() {
    let src = "total def spin (n : Nat) : Nat := spin n\ndef main : Int := 1\n";
    let f = file("strict.ruchy", src);
    let problem = format!(
        "{f}:1:35: `spin` is not proven to end: \
         no parameter gets smaller at every call to itself\n"
    );
    for command in ["run", "check", "ir"] {
        let got = ruchy(&[command, "--strict", &f]);
        assert_eq!(got, (REJECTED, String::new(), problem.clone()));
    }
}

#[test]
fn strict_changes_nothing_for_a_proven_program() {
    let src = "total def twice (n : Int) : Int := n * 2\ndef main : Int := twice 21\n";
    let f = file("proven.ruchy", src);
    assert_eq!(
        ruchy(&["run", "--strict", &f]),
        (OK, "42\n".to_string(), String::new())
    );
    assert_eq!(
        ruchy(&["check", "--strict", &f]),
        (OK, String::new(), String::new())
    );
    let (status, out, _) = ruchy(&["ir", "--strict", &f]);
    assert_eq!(status, OK);
    assert!(out.contains("total fn twice"), "{out}");
}

#[test]
fn a_flag_other_than_strict_and_an_unknown_command_are_bad_command_lines() {
    let f = file("flag.ruchy", "def main : Int := 1\n");
    assert_eq!(ruchy(&["run", "--fast", &f]).0, USAGE);
    assert_eq!(ruchy(&["nonexistent", "--strict", &f]).0, USAGE);
    assert_eq!(ruchy(&["run", &f, "--strict"]).0, USAGE);
}

#[test]
fn run_prints_what_the_program_prints_and_then_what_main_gives() {
    let f = file(
        "print.ruchy",
        "def main : Result Nat IoError := print \"hello\"\n",
    );
    assert_eq!(
        ruchy(&["run", &f]),
        (OK, "hello\nOk 6\n".to_string(), String::new())
    );
    let o = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .args(["run", &f])
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(String::from_utf8_lossy(&o.stdout), "hello\nOk 6\n");
    let (status, out, _) = ruchy(&["ir", &f]);
    assert_eq!(status, OK);
    assert!(
        out.contains("fn main() -> Result Nat IoError [io]"),
        "{out}"
    );
}

#[test]
fn prove_prints_the_obligation_report() {
    let f = file(
        "prove.ruchy",
        "total def down (n : Nat) : Nat := n - 1\n\
         total def spin (n : Nat) : Nat := spin (n + 1)\n\
         def div (a : Nat) (b : Nat) : Nat requires b != 0 ensures result * b <= a := a / b\n\
         def main : Nat := div (down 3) 2\n",
    );
    let want = "\
down#0 the function ends: proven\n\
down#1 the result of a `-` fits: checked at run time\n\
spin#0 the function ends: checked at run time\n\
spin#1 the result of a `+` fits: checked at run time\n\
div#0 `requires` 1 holds at each call: checked at run time\n\
div#1 `ensures` 1 holds at each return: checked at run time\n\
div#2 the divisor of a `/` is not zero, and the result fits: checked at run time\n\
div#3 the result of a `*` fits: checked at run time\n\
8 obligations: 1 proven, 7 checked at run time\n\
taken as given: the reading of the source into IR, and no built-in\n\
hint: set RUCHY_LEAN=/path/to/lean-4.37.1 to discharge obligations with Lean 4.37.1\n";
    assert_eq!(
        without_lean(&["prove", &f]),
        (OK, want.to_string(), String::new())
    );
    assert_eq!(
        without_lean(&["prove", "--strict", &f]),
        (REJECTED, want.to_string(), String::new())
    );

    let all = file(
        "prove-all.ruchy",
        "total def id (n : Nat) : Nat := n\ndef main : Nat := id 1\n",
    );
    let want = "id#0 the function ends: proven\n1 obligations: 1 proven, 0 checked at run time\n\
                taken as given: the reading of the source into IR, and no built-in\n";
    for flags in [&["prove"][..], &["prove", "--strict"]] {
        let mut args = flags.to_vec();
        args.push(&all);
        assert_eq!(without_lean(&args), (OK, want.to_string(), String::new()));
    }
}

#[test]
fn transpile_prints_rust_that_names_the_file() {
    let f = file("rust.ruchy", "def main : Int := 6 * 7\n");
    let (status, out, err) = ruchy(&["transpile", &f]);
    assert_eq!((status, err.as_str()), (OK, ""));
    assert!(out.starts_with("// Written by `ruchy transpile`.\n#![forbid(unsafe_code)]"));
    assert!(out.contains(&format!("const FILE: &str = {f:?};")), "{out}");
    assert!(!out.contains("unsafe {"));
}

#[test]
fn transpile_refuses_a_built_in_it_does_not_write() {
    // All 45 `aprender` scientific built-ins are now transpiled (Wave 3 Pillar 4);
    // MCP-only built-ins (`declassify.authorization` / `tool`) remain refused.
    let src = "def main : Result () McpError :=\n  let r := secret_env \"TOKEN\"\n  match r\n  | Ok t => declassify authorization t\n  | Err _ => Ok ()\n";
    let f = file("rust-read.ruchy", src);
    let (status, out, err) = ruchy(&["transpile", &f]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    let why = ruchy::rust::NOT_YET;
    assert_eq!(err, format!("{f}: {why} `declassify.authorization`\n"));
    assert!(ruchy::rust::PRIMS.contains(&"print"));
    assert!(!ruchy::rust::PRIMS.contains(&"declassify.authorization"));
}

#[test]
fn transpile_needs_a_main_without_parameters() {
    let none = file("rust-none.ruchy", "def f : Int := 1\n");
    let (status, _, err) = ruchy(&["transpile", &none]);
    assert_eq!(status, REJECTED);
    assert_eq!(err, format!("{none}: the program has no `main`\n"));
    let takes = file("rust-takes.ruchy", "def main (x : Int) : Int := x\n");
    let (status, _, err) = ruchy(&["transpile", &takes]);
    assert_eq!(status, REJECTED);
    assert_eq!(err, format!("{takes}: `main` takes parameters\n"));
}

#[test]
fn prove_names_each_built_in_the_verdict_takes_as_given() {
    let one = file("given-one.ruchy", "def main : f64 := sum [1.0, 2.0]\n");
    let (status, out, _) = ruchy(&["prove", &one]);
    assert_eq!(status, OK);
    let given = "taken as given: the reading of the source into IR, and ";
    assert!(
        out.ends_with(&format!("{given}the contract of the built-in `sum`\n")),
        "{out}"
    );

    // Used as a value, inside a loop and a branch, and in a contract:
    // each is named once, in the order of the names.
    let src = "def f (v : Vec f64 2) : f64 requires sum v >= 0.0 :=\n  \
                 let mut t := 0.0\n  \
                 for i in 0..2 do\n    \
                   t := t + (if t < 1.0 then fold (fun a b => a + b) 0.0 (map f32_to_f64 (map f64_to_f32 v)) else 0.0)\n  \
                 t\n\
               def main : f64 := f [1.0, 2.0]\n";
    let more = file("given-more.ruchy", src);
    let (status, out, err) = ruchy(&["prove", &more]);
    assert_eq!((status, err.as_str()), (OK, ""));
    let names = "`f32_to_f64`, `f64_to_f32`, `fold`, `map`, `sum`";
    assert!(
        out.contains(&format!("{given}the contracts of the built-ins {names}\n")),
        "{out}"
    );
}

#[test]
fn a_file_named_as_yaml_is_read_as_the_yaml_skin() {
    let terse = file("skin.ruchy", "def main : Int := 6 * 7\n");
    let yaml = file("skin.yaml", "def: main\nreturns: Int\nbody: 6 * 7\n");
    assert_eq!(
        ruchy(&["run", &yaml]),
        (OK, "42\n".to_string(), String::new())
    );
    for command in ["ir", "transpile", "prove"] {
        let (a, b) = (ruchy(&[command, &terse]), ruchy(&[command, &yaml]));
        assert_eq!((a.0, a.2), (OK, String::new()), "{command}");
        assert_eq!(
            a.1.replace(&terse, "F"),
            b.1.replace(&yaml, "F"),
            "{command}"
        );
    }
    let wrong = file("wrong.yml", "def: main\nreturns: Int\nbody: |\n  true\n");
    let (status, _, err) = ruchy(&["check", &wrong]);
    assert_eq!(status, REJECTED);
    assert!(err.starts_with(&format!("{wrong}:4:3: ")), "{err}");
}

#[test]
fn a_packed_program_is_read_in_the_form_it_was_packed_in() {
    use ruchy::wasm::{ENGLISH, TERSE, YAML};
    let forms = [
        (TERSE, "def main : Int := 6 * 7\n"),
        (YAML, "def: main\nreturns: Int\nbody: 6 * 7\n"),
        (ENGLISH, "define main giving Int as six times seven\n"),
    ];
    for (form, src) in forms {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = ruchy::cli::run_packed(src, form, &mut out, &mut err);
        let (out, err) = (String::from_utf8_lossy(&out), String::from_utf8_lossy(&err));
        assert_eq!((status, &*out, &*err), (OK, "42\n", ""), "{src}");
    }
    // Read in another form, the text is refused, and named `program`.
    for (form, src) in [
        (YAML, forms[0].1),
        (ENGLISH, forms[1].1),
        (TERSE, forms[2].1),
    ] {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = ruchy::cli::run_packed(src, form, &mut out, &mut err);
        let err = String::from_utf8_lossy(&err);
        assert_eq!((status, out.len()), (REJECTED, 0), "{src}");
        assert!(err.starts_with("program:"), "{err}");
    }
}

const TESTS: &str = "\
def double (x : Int) : Int := x * 2
def test_double : Bool := double 21 == 42
def test_wrong : Bool := double 2 == 5
def test_fault : Bool := 1 / 0 == 0
def test_prints : Result Bool IoError :=
  match print \"seen\" | Ok _ => Ok true | Err e => Err e
def test_not : Result Bool Str := Ok false
def test_err : Result Bool Str := Err \"no\"
";

#[test]
fn test_runs_each_test_from_a_fresh_start_and_counts() {
    let f = file("tests.ruchy", TESTS);
    let (status, out, err) = ruchy(&["test", &f]);
    assert_eq!((status, err.as_str()), (FAULTED, ""));
    assert_eq!(
        out,
        "seen\nok test_double\nFAILED test_wrong: gave false\n\
         FAILED test_fault: fault: division by zero\nok test_prints\n\
         FAILED test_not: gave Ok false\nFAILED test_err: gave Err \"no\"\n2 passed, 4 failed\n"
    );
    // A fault in one test is not seen by the next: both orders agree.
    let passing = file(
        "passing.ruchy",
        "def test_a : Bool := true\ndef test_b : Bool := 2 + 2 == 4\n",
    );
    let all = "ok test_a\nok test_b\n2 passed, 0 failed\n".to_string();
    assert_eq!(ruchy(&["test", &passing]), (OK, all, String::new()));
}

/// What the tests print is a member of the document, and not in front of it.
#[test]
fn test_gives_one_json_document_whatever_is_printed() {
    let f = file("tests-json.ruchy", TESTS);
    let (status, out, err) = ruchy(&["test", "--format", "json", &f]);
    assert_eq!((status, err.as_str()), (FAULTED, ""));
    let doc = ruchy::json::read(out.trim_end()).unwrap_or_else(|e| panic!("{e:?}\n{out}"));
    let stdout = doc.get("stdout").and_then(ruchy::json::Json::as_str);
    assert_eq!(stdout, Some("seen\n"));
    assert_eq!(doc.get("passed"), Some(&ruchy::json::Json::Int(2)));
}

/// The answer is a document also when there is nothing to run.
#[test]
fn a_file_without_a_right_test_gets_a_json_document() {
    let none = file("no-tests.ruchy", "def main : Int := 1\n");
    let shape = file("shape.ruchy", "def test_a (n : Int) : Bool := n == 1\n");
    let wrong = "the test `test_a` must take no parameters and give a `Bool` or a `Result Bool e`";
    for (args, error) in [
        (
            vec![&*none],
            "no function has a name that starts with `test_`",
        ),
        (
            vec!["--only", "test_b", &none],
            "no `test_*` function matches `--only test_b`",
        ),
        (vec![&*shape], wrong),
    ] {
        let (status, out, err) = ruchy(&[&["test", "--format", "json"], &args[..]].concat());
        assert_eq!((status, err.as_str()), (REJECTED, ""));
        let doc = ruchy::json::read(out.trim_end()).unwrap_or_else(|e| panic!("{e:?}\n{out}"));
        assert_eq!(
            doc.get("error"),
            Some(&ruchy::json::Json::Str(error.into()))
        );
    }
}

/// A check that reads a secret and is not proven would tell of it. Every
/// command that gives something out for the program refuses it, also where
/// `main` does not call the function.
#[test]
fn a_check_that_could_tell_a_secret_is_refused_by_each_command() {
    let src = "def blind (k : secret Int) (x : Int) : secret Int := k + x\n\
               def twice (x : f64) : f64 := x * 2.0\ndef main : f64 := twice 1.0\n";
    let f = file("secret-each.ruchy", src);
    let html = file("secret-each.html", "");
    let rust = file("secret-each.rs", "pub fn twice(x: f64) -> f64 { x + x }\n");
    let (def, target) = (format!("{f}:twice"), format!("{rust}:twice"));
    let policy = ruchy::policy::AprPolicy::new(4, 1.0, &["vm", "jit"]);
    let policy = file("secret-each.apr", &policy.to_apr_text());
    for args in [
        &["run", &f][..],
        &["run", "--policy", &policy, &f],
        &["bake", "--html", &html, &f],
        &["transpile", &f],
        &["wasm", "--direct", &f],
        &["replace", "--dry-run", "--allow-tie", &def, &target],
    ] {
        let (status, out, err) = without_lean(args);
        assert_ne!(status, OK, "{args:?}: {out}");
        assert!(err.contains("secret"), "{args:?}: {err}");
    }
}

/// `fin` given to a function is called where nobody sees with what: the check
/// it makes is on the list, and not proven.
#[test]
fn fin_as_a_value_has_an_obligation() {
    let src = "def at (g : Vec Int 3 -> Nat -> Fin 3) (v : Vec Int 3) : Fin 3 := g v 7\n\
               def main : Nat := nat (at fin [1, 2, 3])\n";
    let f = file("fin-value.ruchy", src);
    let (status, _, err) = ruchy(&["run", &f]);
    assert_eq!(status, FAULTED, "{err}");
    let (status, out, err) = without_lean(&["prove", "--strict", &f]);
    assert_eq!(status, REJECTED, "{out}{err}");
    let line = "main#0 an index is inside its vector: checked at run time\n";
    assert!(out.starts_with(line), "{out}");
}

#[test]
fn test_needs_no_main_and_reads_the_yaml_skin() {
    let f = file(
        "tests.yaml",
        "def: test_sum\nreturns: Bool\nbody: 1 + 1 == 2\n",
    );
    let passed = "ok test_sum\n1 passed, 0 failed\n".to_string();
    assert_eq!(ruchy(&["test", &f]), (OK, passed, String::new()));
}

#[test]
fn test_rejects_a_file_with_no_tests_or_a_test_of_another_shape() {
    let none = file(
        "none.ruchy",
        "def main : Int := 1\ndef testing : Bool := true\n",
    );
    let (status, out, err) = ruchy(&["test", &none]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    assert_eq!(
        err,
        format!("{none}: no function has a name that starts with `test_`\n")
    );
    for (name, src) in [
        ("takes.ruchy", "def test_takes (x : Int) : Bool := x == 1\n"),
        ("gives.ruchy", "def test_gives : Int := 1\n"),
        ("other.ruchy", "def test_other : Result Int Str := Ok 1\n"),
    ] {
        let f = file(name, &format!("def test_fine : Bool := true\n{src}"));
        let (status, out, err) = ruchy(&["test", &f]);
        assert_eq!((status, out.as_str()), (REJECTED, ""), "{name}");
        assert!(
            err.contains("must take no parameters and give a `Bool` or a `Result Bool e`"),
            "{err}"
        );
    }
    let wrong = file("untyped.ruchy", "def test_x : Bool := 1\n");
    assert_eq!(ruchy(&["test", &wrong]).0, REJECTED);
}

/// A directory of this test run that does not yet exist.
fn fresh(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

const THREE: &str = "total def at (v : Vec Int 3) (i : Nat) : Int requires i < 3 := v[i]\n\
                     def main : Int := at [1, 2, 3] 1 + [4, 5, 6][fin [4, 5, 6] 2]\n";

/// The ids of the contract `text` and whether each is proven.
fn ids(text: &str) -> Vec<(String, bool)> {
    let mut all = Vec::new();
    for line in text.lines() {
        if let Some(id) = line.strip_prefix("- id: ob_") {
            all.push((format!("ob_{id}"), false));
        } else if line == "  status: proven" {
            all.last_mut().expect("an id before a status").1 = true;
        }
    }
    all
}

/// The names the Rust `text` gives after `PROOF:`.
fn cited(text: &str) -> Vec<String> {
    let parts = text.split("PROOF: ").skip(1);
    parts
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect()
        })
        .collect()
}

#[test]
fn transpile_out_writes_the_rust_the_lean_file_and_the_contract() {
    let f = file("three.ruchy", THREE);
    let dir = fresh("three-out").join("deeper");
    let d = dir.to_string_lossy().into_owned();
    let (status, out, err) = ruchy(&["transpile", "--out", &d, &f]);
    assert_eq!((status, err.as_str()), (OK, ""), "{out}");
    let name = |e: &str| {
        dir.join(format!("three.{e}"))
            .to_string_lossy()
            .into_owned()
    };
    let names = format!(
        "{}\n{}\n{}\n",
        name("rs"),
        name("lean"),
        name("contract.yaml")
    );
    assert_eq!(out, names);
    let read = |e: &str| std::fs::read_to_string(name(e)).expect("written");
    // The Rust and the Lean file are those of the commands that print them.
    assert_eq!(read("rs"), ruchy(&["transpile", &f]).1);
    assert_eq!(read("lean"), ruchy(&["lean", &f]).1);
    // The contract lists what `prove` lists, in its order.
    let contract = read("contract.yaml");
    let proved = ruchy(&["prove", &f]).1;
    let ids = ids(&contract);
    // After the obligations `prove` counts them.
    let lines: Vec<&str> = proved.lines().take(ids.len()).collect();
    assert!(
        proved.contains(&format!("\n{} obligations: ", ids.len())),
        "{contract}\n{proved}"
    );
    for ((id, proven), line) in ids.iter().zip(lines) {
        assert_eq!(*proven, line.ends_with(": proven"), "{id}: {line}");
    }
    // Each theorem of the Lean file is the id of one entry.
    for line in read("lean").lines() {
        if let Some(rest) = line.strip_prefix("theorem ") {
            let theorem: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
            assert_eq!(
                ids.iter().filter(|(id, _)| *id == theorem).count(),
                1,
                "{theorem}"
            );
        }
    }
    // What the Rust cites as a proof is a proven entry. Without Lean
    // it cites none: the test that needs Lean and the unit test of the
    // contract are where a citation is checked.
    for name in cited(&read("rs")) {
        assert!(ids.contains(&(name.clone(), true)), "{name}\n{contract}");
    }
}

#[test]
fn transpile_out_writes_nothing_for_a_program_that_does_not_compile() {
    let f = file("bad-out.ruchy", "def main : Int := true\n");
    let dir = fresh("bad-out");
    let d = dir.to_string_lossy().into_owned();
    let (status, out, err) = ruchy(&["transpile", "--out", &d, &f]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    assert!(err.starts_with(&format!("{f}:1:")), "{err}");
    assert!(!dir.exists());
}

#[test]
fn transpile_out_does_not_write_over_the_program() {
    let dir = fresh("over-out");
    std::fs::create_dir_all(&dir).expect("a directory");
    let f = file("over-out/over.lean", "def main : Int := 1\n");
    let d = dir.to_string_lossy().into_owned();
    let (status, out, err) = ruchy(&["transpile", "--out", &d, &f]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    assert!(
        err.ends_with("would be written over the program\n"),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(&f).expect("kept"),
        "def main : Int := 1\n"
    );
    assert!(!dir.join("over.rs").exists());
}

#[test]
fn transpile_out_reports_a_directory_it_cannot_make() {
    let f = file("nodir.ruchy", "def main : Int := 1\n");
    let under = format!("{f}/under");
    let (status, out, err) = ruchy(&["transpile", "--out", &under, &f]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    assert!(err.starts_with(&format!("{f}: {under}: ")), "{err}");
}

/// pv takes the contract as valid, Lean checks the file written, and
/// with Lean an `unsafe` of the Rust cites a proven entry. Needs
/// `RUCHY_LEAN` and `RUCHY_PV` to name the two binaries.
#[test]
#[ignore = "needs RUCHY_LEAN and RUCHY_PV to name the binaries of Lean and pv"]
fn pv_and_lean_take_what_transpile_out_writes() {
    let lean = std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN");
    let pv = std::env::var_os("RUCHY_PV").expect("RUCHY_PV");
    let f = file("taken.ruchy", THREE);
    let dir = fresh("taken-out");
    let d = dir.to_string_lossy().into_owned();
    let (status, _, err) = ruchy(&["transpile", "--out", &d, &f]);
    assert_eq!((status, err.as_str()), (OK, ""));
    let contract = dir.join("taken.contract.yaml");
    // The pinned pv, and not one that a cache or a host has.
    let version = Command::new(&pv).arg("--version").output().expect("pv");
    let version = String::from_utf8_lossy(&version.stdout).into_owned();
    let named = format!("pv {} ", ruchy::contract::PV_VERSION);
    assert!(version.starts_with(&named), "{version}");
    let out = Command::new(pv)
        .arg("validate")
        .arg(&contract)
        .output()
        .expect("pv runs");
    let said =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    assert!(said.contains("0 error(s), 0 warning(s)"), "{said}");
    let out = Command::new(lean)
        .arg(dir.join("taken.lean"))
        .output()
        .expect("lean runs");
    // Lean run again on the file written says of each theorem what
    // the contract says: proven, when it rests on no `sorry`.
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    let text = std::fs::read_to_string(&contract).expect("written");
    let ids = ids(&text);
    let theorems = text
        .lines()
        .filter_map(|l| l.strip_prefix("  lean_theorem: "));
    let mut proven = 0;
    for theorem in theorems {
        let start = format!("\x27{theorem}\x27 depends on axioms: [");
        let line = said.lines().find(|l| l.starts_with(&start));
        let none = format!("\x27{theorem}\x27 does not depend on any axioms");
        let holds = line.is_some_and(|l| !l.contains("sorryAx")) || said.contains(&none);
        assert!(
            ids.contains(&(theorem.to_string(), holds)),
            "{theorem}\n{said}"
        );
        proven += usize::from(holds);
    }
    // This program has theorems of both kinds.
    assert_eq!((proven, ids.len()), (4, 6), "{said}");
    let rust = std::fs::read_to_string(dir.join("taken.rs")).expect("written");
    let cited = cited(&rust);
    assert_eq!(cited.len(), 3, "{rust}");
    for name in cited {
        assert!(ids.contains(&(name.clone(), true)), "{name}");
    }
}

#[test]
fn transpile_out_leaves_the_files_before_one_it_cannot_write() {
    let f = file("part.ruchy", "def main : Int := 1\n");
    let dir = fresh("part-out");
    std::fs::create_dir_all(dir.join("part.lean")).expect("a directory in the way");
    let d = dir.to_string_lossy().into_owned();
    let (status, out, err) = ruchy(&["transpile", "--out", &d, &f]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    let lean = dir.join("part.lean").to_string_lossy().into_owned();
    assert!(err.starts_with(&format!("{f}: {lean}: ")), "{err}");
    assert!(dir.join("part.rs").exists());
    assert!(!dir.join("part.contract.yaml").exists());
}

/// The three files of `THREE` written into a fresh directory `name`,
/// and the program.
fn written(name: &str) -> (String, PathBuf) {
    let f = file(&format!("{name}.ruchy"), THREE);
    let dir = fresh(&format!("{name}-out"));
    let d = dir.to_string_lossy().into_owned();
    assert_eq!(without_lean(&["transpile", "--out", &d, &f]).0, OK);
    (f, dir)
}

#[test]
fn transpile_check_takes_what_transpile_out_wrote() {
    let (f, dir) = written("same");
    let d = dir.to_string_lossy().into_owned();
    assert_eq!(
        without_lean(&["transpile", "--check", &d, &f]),
        (OK, String::new(), String::new())
    );
}

/// A contract made to say `proven` of an index that is only checked.
#[test]
fn transpile_check_reports_a_contract_that_claims_a_proof() {
    let (f, dir) = written("claims");
    let at = dir.join("claims.contract.yaml");
    let text = std::fs::read_to_string(&at).expect("written");
    let entry = "- id: ob_0_0\n  type: bound\n";
    let (before, after) = text.split_once(entry).expect("the entry of the index");
    let line = before.lines().count() + 6;
    let after = after.replacen("  status: checked\n", "  status: proven\n", 1);
    std::fs::write(&at, format!("{before}{entry}{after}")).expect("planted");
    let d = dir.to_string_lossy().into_owned();
    let (status, out, err) = without_lean(&["transpile", "--check", &d, &f]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    let name = at.to_string_lossy();
    assert_eq!(
        err,
        format!(
            "{f}: {name}:{line}: not what `transpile` writes for this program\n  \
             has:     status: proven\n  wants:   status: checked\n"
        )
    );
}

/// Rust whose check of an index was taken out by hand, and a Lean file
/// with a theorem made weaker: each is named.
#[test]
fn transpile_check_reports_rust_and_lean_that_were_changed() {
    let (f, dir) = written("changed");
    let rust = dir.join("changed.rs");
    let text = std::fs::read_to_string(&rust).expect("written");
    std::fs::write(&rust, format!("{text}// one more line\n")).expect("changed");
    let lean = dir.join("changed.lean");
    let text = std::fs::read_to_string(&lean).expect("written");
    assert!(text.contains("(3 : Int)"), "{text}");
    std::fs::write(&lean, text.replace("(3 : Int)", "(4 : Int)")).expect("changed");
    let d = dir.to_string_lossy().into_owned();
    let (status, out, err) = without_lean(&["transpile", "--check", &d, &f]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    let lines: Vec<&str> = err.lines().filter(|l| l.starts_with(&f)).collect();
    assert_eq!(lines.len(), 2, "{err}");
    assert!(
        lines[0].starts_with(&format!("{f}: {}:", rust.display())),
        "{err}"
    );
    assert!(
        lines[1].starts_with(&format!("{f}: {}:", lean.display())),
        "{err}"
    );
    assert!(
        err.contains("  has:   // one more line\n  wants: \n"),
        "{err}"
    );
}

#[test]
fn transpile_check_reports_a_file_that_is_missing_and_writes_nothing() {
    let f = file("gone.ruchy", THREE);
    let dir = fresh("gone-out");
    let d = dir.to_string_lossy().into_owned();
    let (status, out, err) = ruchy(&["transpile", "--check", &d, &f]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    assert_eq!(err.lines().count(), 3, "{err}");
    assert!(!dir.exists());
    // A program that does not compile is rejected as by `--out`.
    let bad = file("gone-bad.ruchy", "def main : Int := true\n");
    let (status, _, err) = ruchy(&["transpile", "--check", &d, &bad]);
    assert_eq!(status, REJECTED);
    assert!(err.starts_with(&format!("{bad}:1:")), "{err}");
}

/// The files of one program are not those of another, though both are
/// what `transpile` writes.
#[test]
fn transpile_check_reports_the_files_of_another_program() {
    let (_, dir) = written("first");
    let other = file("first-out/first.ruchy", "def main : Int := 2\n");
    let d = dir.to_string_lossy().into_owned();
    let (status, _, err) = without_lean(&["transpile", "--check", &d, &other]);
    assert_eq!(status, REJECTED);
    assert_eq!(
        err.lines().filter(|l| l.starts_with(&other)).count(),
        3,
        "{err}"
    );
}

/// Bytes that are not text and read, lossily, as the text wanted: the
/// file is still reported.
#[test]
fn transpile_check_compares_bytes_and_not_what_they_read_as() {
    let f = file("bytes.ruchy", "def main : Str := \"a\u{fffd}b\"\n");
    let dir = fresh("bytes-out");
    let d = dir.to_string_lossy().into_owned();
    assert_eq!(ruchy(&["transpile", "--out", &d, &f]).0, OK);
    let rust = dir.join("bytes.rs");
    let bytes = std::fs::read(&rust).expect("written");
    let mark = "\u{fffd}".as_bytes();
    let at = bytes.windows(3).position(|w| w == mark).expect("the mark");
    let mut planted = bytes[..at].to_vec();
    planted.push(0xff);
    planted.extend_from_slice(&bytes[at + 3..]);
    std::fs::write(&rust, planted).expect("planted");
    let (status, out, err) = ruchy(&["transpile", "--check", &d, &f]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    assert_eq!(
        err,
        format!(
            "{f}: {}: not what `transpile` writes for this program, and not text\n",
            rust.display()
        )
    );
}

const SECRET_DIV: &str = "def f (k : secret Int) (d : Int) : secret Int := d / k\n\
                          def main : Int := 1\n";

/// A check that reads a secret and is not proven: no command takes the
/// program, but `lean`, which prints what there is to prove.
#[test]
fn a_program_whose_fault_would_tell_of_a_secret_is_rejected() {
    let f = file("secret-div.ruchy", SECRET_DIV);
    let told = format!(
        "{f}: f#0 the divisor of a `/` is not zero, and the result fits: checked at run time, \
         and it reads a `secret`: a fault there would tell of the secret\n"
    );
    for command in [
        "run",
        "check",
        "ir",
        "test",
        "prove",
        "transpile",
        "wasm",
        "serve",
    ] {
        let (status, out, err) = ruchy(&[command, &f]);
        assert_eq!((status, out.as_str()), (REJECTED, ""), "{command}");
        assert_eq!(err, told, "{command}");
    }
    let dir = fresh("secret-out");
    let d = dir.to_string_lossy().into_owned();
    let (status, _, err) = ruchy(&["transpile", "--out", &d, &f]);
    assert_eq!((status, err), (REJECTED, told));
    assert!(!dir.exists());
    let (status, out, _) = ruchy(&["lean", &f]);
    assert_eq!(status, OK);
    assert!(out.contains("theorem ob_0_0"), "{out}");
    // The same program with nothing secret is taken.
    let public = file("public-div.ruchy", &SECRET_DIV.replace("secret ", ""));
    assert_eq!(ruchy(&["run", &public]).0, OK);
}

/// With Lean named: a check on a secret that Lean proves never to fail
/// may be transpiled, and one it does not prove may not. `run` starts
/// no Lean and takes neither.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of Lean"]
fn a_proven_check_on_a_secret_is_taken_by_prove_and_transpile() {
    assert!(std::env::var_os("RUCHY_LEAN").is_some(), "RUCHY_LEAN");
    let half = "def f (k : secret Int) : secret Int := k / 2\ndef main : Int := 1\n";
    let f = file("secret-half.ruchy", half);
    let (status, out, err) = ruchy(&["prove", "--strict", &f]);
    assert_eq!((status, err.as_str()), (OK, ""));
    assert!(out.starts_with("f#0 the divisor of a `/` is not zero, and the result fits: proven\n"));
    let (status, out, _) = ruchy(&["transpile", &f]);
    assert_eq!(status, OK);
    assert!(
        out.contains("/* PROOF: ob_0_0 */ r0.wrapping_div(r1)"),
        "{out}"
    );
    assert_eq!(ruchy(&["run", &f]).0, REJECTED);
    let g = file("secret-div-lean.ruchy", SECRET_DIV);
    for command in ["prove", "transpile"] {
        let (status, out, err) = ruchy(&[command, &g]);
        assert_eq!((status, out.as_str()), (REJECTED, ""), "{command}");
        assert!(err.contains("it reads a `secret`"), "{err}");
    }
}

/// The `io` built-ins are written as Rust: the tests that run a
/// program on each engine pass over one that is refused, so this
/// holds that these are not.
#[test]
fn transpile_writes_the_io_built_ins() {
    for (n, body) in [
        "Result Str IoError := read_file \"x\"",
        "Result Nat IoError := write_file \"x\" \"y\"",
        "Result Nat IoError := append_file \"x\" \"y\"",
        "Result () IoError := remove_file \"x\"",
        "Result () IoError := exit 0",
        "Result Nat IoError := print \"x\"",
        "Result (secret Str) IoError := secret_file \"x\"",
        "Result (secret Str) IoError := secret_env \"x\"",
        "Bool := secret.matches \"x\" \"y\"",
    ]
    .iter()
    .enumerate()
    {
        let f = file(
            &format!("rust-io-{n}.ruchy"),
            &format!("def main : {body}\n"),
        );
        let (status, out, err) = ruchy(&["transpile", &f]);
        assert_eq!((status, err.as_str()), (OK, ""), "{body}");
        assert!(out.contains("fn main()"), "{body}");
    }
}

#[test]
fn engine_flag_selects_vm_or_jit_with_identical_output_and_faults() {
    let ok_prog = file("engine-ok.ruchy", "def main : Int := 2 + 40\n");
    let vm = ruchy(&["run", "--engine", "vm", &ok_prog]);
    let jit = ruchy(&["run", "--engine", "jit", &ok_prog]);
    let eq = ruchy(&["run", "--engine=vm", &ok_prog]);
    assert_eq!(vm, (OK, "42\n".to_string(), String::new()));
    assert_eq!(vm, jit);
    assert_eq!(vm, eq);

    let fault_prog = file("engine-fault.ruchy", "def main : Int := 1 / 0\n");
    let vm_f = ruchy(&["run", "--engine", "vm", &fault_prog]);
    let jit_f = ruchy(&["run", "--engine", "jit", &fault_prog]);
    assert_eq!(vm_f.0, FAULTED);
    assert_eq!(vm_f, jit_f);

    let bad = ruchy(&["run", "--engine", "bogus", &ok_prog]);
    assert_eq!(bad.0, USAGE);
    assert!(bad.2.contains("unknown engine `bogus`"), "{}", bad.2);
}

#[test]
fn corpus_matches_between_vm_and_jit_via_cli() {
    let mut count = 0;
    for entry in std::fs::read_dir("corpus").expect("corpus dir") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("ruchy") {
            continue;
        }
        let s = path.to_string_lossy().into_owned();
        let vm = ruchy(&["run", "--engine", "vm", &s]);
        let jit = ruchy(&["run", "--engine", "jit", &s]);
        assert_eq!(vm.0, OK, "{s}: {}", vm.2);
        assert_eq!(vm, jit, "vm vs jit mismatch on {s}");
        count += 1;
    }
    assert!(count >= 8, "expected >= 8 corpus .ruchy files, got {count}");
}

#[test]
fn every_subcommand_accepts_help_flags() {
    for cmd in [
        "run",
        "test",
        "serve",
        "check",
        "ir",
        "prove",
        "lean",
        "transpile",
        "wasm",
    ] {
        for flag in ["--help", "-h"] {
            let (status, out, err) = ruchy(&[cmd, flag]);
            assert_eq!((status, err.as_str()), (OK, ""), "{cmd} {flag}");
            assert!(out.contains(&format!("ruchy {cmd}")), "{cmd} {flag}: {out}");
        }
    }
    let (status, out, err) = ruchy(&["-h"]);
    assert_eq!((status, err.as_str()), (OK, ""));
    assert!(out.contains("usage: ruchy"));
}

/// Runs a compiled binary produced by `ruchy build -o`.
fn build_and_run(ruchy_file: &str, bin_name: &str) -> (u8, String, String) {
    let bin = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(bin_name);
    let bin_str = bin.to_string_lossy().into_owned();
    let (status, _, err) = ruchy(&["build", "-o", &bin_str, ruchy_file]);
    assert_eq!(status, OK, "build failed for {ruchy_file}: {err}");
    let out = Command::new(&bin).output().expect("compiled binary runs");
    let code = u8::try_from(out.status.code().expect("exit status")).expect("u8 status");
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap_or_default();
    (code, text(out.stdout), text(out.stderr))
}

#[test]
fn io_exit_append_remove_cli_and_transpiled_parity() {
    // 1. exit clamps status to 0..=255, flushes stdout, and prints no stderr.
    let exit_prog = file(
        "io-exit3.ruchy",
        "def main : Result () IoError :=\n  let _ := (print \"before\")?\n  exit 3\n",
    );
    assert_eq!(
        ruchy(&["run", &exit_prog]),
        (3, "before\n".to_string(), String::new())
    );
    let (json_status, json_out, json_err) = ruchy(&["run", "--format", "json", &exit_prog]);
    assert_eq!((json_status, json_err.as_str()), (3, ""));
    assert!(json_out.contains("\"ok\":false"), "{json_out}");
    assert!(json_out.contains("\"exit_code\":3"), "{json_out}");
    assert!(json_out.contains("\"stdout\":\"before\\n\""), "{json_out}");
    assert_eq!(
        build_and_run(&exit_prog, "io-exit3-bin"),
        (3, "before\n".to_string(), String::new())
    );
    for (idx, (input, want)) in [(0, 0), (-1, 1), (-5, 1), (999, 255)].iter().enumerate() {
        let p = file(
            &format!("io-exit-clamp-{idx}.ruchy"),
            &format!("def main : Result () IoError := exit ({input})\n"),
        );
        assert_eq!(ruchy(&["run", &p]), (*want, String::new(), String::new()));
    }

    // 2. write_file + append_file + read_file parity (and missing dir error).
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("io-append-data.txt");
    let data_str = data.to_string_lossy().into_owned();
    let append_prog = file(
        "io-append.ruchy",
        &format!(
            "def main : Result Str IoError :=\n  \
             let _ := (write_file \"{data_str}\" \"hello \")?\n  \
             let _ := (append_file \"{data_str}\" \"world\")?\n  \
             read_file \"{data_str}\"\n"
        ),
    );
    assert_eq!(
        ruchy(&["run", &append_prog]),
        (OK, "Ok \"hello world\"\n".to_string(), String::new())
    );
    let _ = std::fs::remove_file(&data);
    assert_eq!(
        build_and_run(&append_prog, "io-append-bin"),
        (OK, "Ok \"hello world\"\n".to_string(), String::new())
    );
    let missing_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("no-such-dir/log.txt");
    let append_missing = file(
        "io-append-missing.ruchy",
        &format!(
            "def main : Result Nat IoError := append_file \"{}\" \"x\"\n",
            missing_dir.to_string_lossy()
        ),
    );
    assert_eq!(
        ruchy(&["run", &append_missing]),
        (REJECTED, "Err NotFound\n".to_string(), String::new())
    );

    // 2b. append_file creates a missing file, appends consecutively, and returns per-call byte counts.
    struct RemoveOnDrop(PathBuf);
    impl Drop for RemoveOnDrop {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let fresh_guard =
        RemoveOnDrop(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("io-append-fresh.txt"));
    let fresh = &fresh_guard.0;
    let fresh_str = fresh.to_string_lossy().into_owned();
    let append_fresh = file(
        "io-append-fresh.ruchy",
        &format!(
            "def main : Result (Nat, Nat, Str) IoError :=\n  \
             let n1 := (append_file \"{fresh_str}\" \"first\\n\")?\n  \
             let n2 := (append_file \"{fresh_str}\" \"second\\n\")?\n  \
             let body := (read_file \"{fresh_str}\")?\n  \
             Ok (n1, n2, body)\n"
        ),
    );
    let _ = std::fs::remove_file(fresh);
    assert!(!fresh.exists());
    assert_eq!(
        ruchy(&["run", &append_fresh]),
        (
            OK,
            "Ok (6, 7, \"first\\nsecond\\n\")\n".to_string(),
            String::new()
        )
    );
    let _ = std::fs::remove_file(fresh);
    assert!(!fresh.exists());
    assert_eq!(
        build_and_run(&append_fresh, "io-append-fresh-bin"),
        (
            OK,
            "Ok (6, 7, \"first\\nsecond\\n\")\n".to_string(),
            String::new()
        )
    );

    // 3. remove_file refuses unsafe paths and removes a regular temp file in both modes.
    for (idx, &lit) in [
        "",
        "/",
        "///",
        ".",
        "./.",
        "/.",
        "..",
        "../x",
        "a/../b",
        "/tmp/../x",
        "a/",
        "a\\\\",
        "a/.",
        "a\\\\.",
        "a\\0b",
    ]
    .iter()
    .enumerate()
    {
        let bad = file(
            &format!("io-rm-bad-{idx}.ruchy"),
            &format!("def main : Result () IoError := remove_file \"{lit}\"\n"),
        );
        assert_eq!(
            ruchy(&["run", &bad]),
            (REJECTED, "Err Denied\n".to_string(), String::new()),
            "run unsafe remove_file {lit}"
        );
        if idx < 6 || lit == "a/" || lit == "a/." || lit == "a\\0b" || lit == "../x" {
            assert_eq!(
                build_and_run(&bad, &format!("io-rm-bad-{idx}-bin")),
                (REJECTED, "Err Denied\n".to_string(), String::new()),
                "build unsafe remove_file {lit}"
            );
        }
    }

    let victim = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("io-rm-victim.txt");
    let victim_str = victim.to_string_lossy().into_owned();
    let rm_ok = file(
        "io-rm-ok.ruchy",
        &format!("def main : Result () IoError := remove_file \"{victim_str}\"\n"),
    );
    std::fs::write(&victim, "bye").unwrap();
    assert_eq!(
        ruchy(&["run", &rm_ok]),
        (OK, "Ok ()\n".to_string(), String::new())
    );
    assert!(!victim.exists());
    assert_eq!(
        ruchy(&["run", &rm_ok]),
        (REJECTED, "Err NotFound\n".to_string(), String::new())
    );

    std::fs::write(&victim, "bye").unwrap();
    assert_eq!(
        build_and_run(&rm_ok, "io-rm-ok-bin"),
        (OK, "Ok ()\n".to_string(), String::new())
    );
    assert!(!victim.exists());
}

#[test]
fn shebang_and_eprint_check_run_test_and_build_identically() {
    let prog = file(
        "shebang-eprint.ruchy",
        concat!(
            "#!/usr/bin/env -S ruchy run\n",
            "def test_ok : Bool := true\n",
            "def main : Result Nat IoError :=\n",
            "  let n := (eprint \"hello-stderr\")?\n",
            "  Ok n\n",
        ),
    );
    let (chk_code, _, chk_err) = ruchy(&["check", &prog]);
    assert_eq!(chk_code, OK, "check failed: {chk_err}");

    let (test_code, _, test_err) = ruchy(&["test", &prog]);
    assert_eq!(test_code, OK, "test failed: {test_err}");

    let expected = (OK, "Ok 13\n".to_string(), "hello-stderr\n".to_string());
    assert_eq!(without_lean(&["run", &prog]), expected, "run parity");
    assert_eq!(
        build_and_run(&prog, "shebang-eprint-bin"),
        expected,
        "build parity"
    );

    let line_num = file(
        "shebang-line-num.ruchy",
        "#!/usr/bin/env -S ruchy run\n\
         def ok : Int := 1\n\
         def bad : Int := \"nope\"\n",
    );
    let (bad_code, _, bad_err) = ruchy(&["check", &line_num]);
    assert_ne!(bad_code, OK);
    assert!(
        bad_err.contains(":3:") || bad_err.contains("line 3"),
        "expected line 3 diagnostic after shebang, got: {bad_err}"
    );

    let later = file(
        "shebang-line2.ruchy",
        "\n#!/usr/bin/env -S ruchy run\ndef main : Int := 1\n",
    );
    let (later_code, _, _) = ruchy(&["check", &later]);
    assert_ne!(later_code, OK, "line-2 shebang must be rejected");
}

#[test]
fn eprint_refuses_secret_at_compile_time() {
    let leak = file(
        "eprint-secret.ruchy",
        concat!(
            "def main : Result Nat IoError :=\n",
            "  let s := (secret_env \"HOME\")?\n",
            "  eprint s\n",
        ),
    );
    let (code, _, err) = ruchy(&["check", &leak]);
    assert_ne!(code, OK, "eprint must reject secret Str at compile time");
    assert!(
        err.contains("secret"),
        "expected secret-flow diagnostic, got: {err}"
    );
}

#[test]
fn pure_string_and_parse_int_cli_and_transpiled_parity() {
    let vec_prog = file(
        "str-prims-vec.ruchy",
        "def main : (Vec Str ?, Vec Str ?, Vec Str ?, Vec Str ?, Vec Str ?) := (str_split \"a,b,,c\" \",\", str_split \"aé😀\" \"\", str_split \"\" \"\", str_lines \"a\\r\\nb\\nc\\n\", str_lines \"\")\n",
    );
    let vec_want = (
        OK,
        "([\"a\", \"b\", \"\", \"c\"], [\"a\", \"é\", \"😀\"], [], [\"a\", \"b\", \"c\"], [])\n"
            .to_string(),
        String::new(),
    );
    assert_eq!(ruchy(&["run", &vec_prog]), vec_want);
    assert_eq!(build_and_run(&vec_prog, "str-prims-vec-bin"), vec_want);

    let str_prog = file(
        "str-prims-str.ruchy",
        "def main : Vec Str ? := [str_join \"-\" [\"a\", \"b\", \"c\"], str_join \"-\" [], str_trim \" \\t\\r\\nhi \\n\", str_replace \"a-b-a\" \"a\" \"xx\", str_slice \"héllo😀world\" 1 6, str_slice \"héllo😀\" 5 99, str_slice \"abc\" 2 2, str_slice \"abc\" 3 1, str_slice \"abc\" 10 20]\n",
    );
    let str_want = (
        OK,
        "[\"a-b-c\", \"\", \"hi\", \"xx-b-xx\", \"éllo😀\", \"😀\", \"\", \"\", \"\"]\n"
            .to_string(),
        String::new(),
    );
    assert_eq!(ruchy(&["run", &str_prog]), str_want);
    assert_eq!(build_and_run(&str_prog, "str-prims-str-bin"), str_want);

    // Demand-driven RUNTIME_STR is emitted without pulling in RUNTIME_IO.
    let (status, rs, err) = ruchy(&["transpile", &str_prog]);
    assert_eq!((status, err.as_str()), (OK, ""));
    assert!(rs.contains("fn ruchy_str_slice("), "missing RUNTIME_STR");
    assert!(!rs.contains("fn read_file("), "unexpected RUNTIME_IO");

    let bool_prog = file(
        "str-prims-bool.ruchy",
        "def main : Vec Bool ? := [str_contains \"hello\" \"ell\", str_contains \"hello\" \"xyz\", str_starts_with \"hello\" \"he\", str_starts_with \"hello\" \"lo\", str_ends_with \"hello\" \"lo\", str_ends_with \"hello\" \"he\"]\n",
    );
    let bool_want = (
        OK,
        "[true, false, true, false, true, false]\n".to_string(),
        String::new(),
    );
    assert_eq!(ruchy(&["run", &bool_prog]), bool_want);
    assert_eq!(build_and_run(&bool_prog, "str-prims-bool-bin"), bool_want);

    let int_prog = file(
        "str-prims-int.ruchy",
        "def main : Vec (Result Int IoError) ? := [parse_int \"42\", parse_int \"-7\", parse_int \"9223372036854775807\", parse_int \"-9223372036854775808\", parse_int \"9223372036854775808\", parse_int \"-9223372036854775809\", parse_int \" 42\", parse_int \"\", parse_int \"abc\"]\n",
    );
    let int_want = (
        OK,
        "[Ok 42, Ok (-7), Ok 9223372036854775807, Ok (-9223372036854775808), Err NotText, Err NotText, Err NotText, Err NotText, Err NotText]\n".to_string(),
        String::new(),
    );
    assert_eq!(ruchy(&["run", &int_prog]), int_want);
    assert_eq!(build_and_run(&int_prog, "str-prims-int-bin"), int_want);

    // Compile-time refusal of secret Str arguments for all 10 built-ins.
    for (idx, body) in [
        "def f (k : secret Str) : Vec Str ? := str_split k \",\"\n",
        "def f (k : secret Str) : Vec Str ? := str_lines k\n",
        "def f (k : secret Str) : Str := str_join k [\"a\"]\n",
        "def f (k : secret Str) : Str := str_trim k\n",
        "def f (k : secret Str) : Bool := str_contains k \"a\"\n",
        "def f (k : secret Str) : Bool := str_starts_with k \"a\"\n",
        "def f (k : secret Str) : Bool := str_ends_with k \"a\"\n",
        "def f (k : secret Str) : Str := str_replace k \"a\" \"b\"\n",
        "def f (k : secret Str) : Str := str_slice k 0 1\n",
        "def f (k : secret Str) : Result Int IoError := parse_int k\n",
    ]
    .iter()
    .enumerate()
    {
        let sec = file(&format!("str-prims-secret-{idx}.ruchy"), body);
        let (status, _, _) = ruchy(&["check", &sec]);
        assert_eq!(status, REJECTED, "expected secret Str refusal for {body}");
    }
}

#[test]
fn fs_and_scoped_tempdir_cli_and_transpiled_parity() {
    struct RemoveDirOnDrop(PathBuf);
    impl Drop for RemoveDirOnDrop {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    // 1. Scoped mktemp_dir -> path_exists/is_dir/is_file/realpath/list_dir -> remove_temp_dir
    //    -> path_exists(false) -> second remove_temp_dir(Err Denied) parity.
    let scoped_prog = file(
        "fs-scoped-tempdir.ruchy",
        "def main : Result (Bool, Bool, Bool, Bool, Vec Str ?, Bool, Bool) IoError :=\n  \
         let tmp := (mktemp_dir \"ruchy-523\")?\n  \
         let ex1 := (path_exists tmp)?\n  \
         let d1 := (is_dir tmp)?\n  \
         let f1 := (is_file tmp)?\n  \
         let rp := (realpath tmp)?\n  \
         let same_rp := rp == tmp\n  \
         let entries := (list_dir tmp)?\n  \
         let _ := (remove_temp_dir tmp)?\n  \
         let ex2 := (path_exists tmp)?\n  \
         let second_denied := match remove_temp_dir tmp\n    \
           | Err Denied => true\n    \
           | _ => false\n  \
         Ok (ex1, d1, f1, same_rp, entries, ex2, second_denied)\n",
    );
    let want_scoped = "Ok (true, true, false, true, [], false, true)\n".to_string();
    assert_eq!(
        ruchy(&["run", &scoped_prog]),
        (OK, want_scoped.clone(), String::new())
    );
    assert_eq!(
        build_and_run(&scoped_prog, "fs-scoped-tempdir-bin"),
        (OK, want_scoped, String::new())
    );

    // 2. Full lifecycle parity: mkdir_p -> write_file -> list_dir (sorted) ->
    //    is_file/is_dir/path_exists/realpath/cwd.
    let sandbox_guard = RemoveDirOnDrop(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("fs-lifecycle-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&sandbox_guard.0);
    let base = sandbox_guard.0.to_string_lossy().into_owned();
    let sub = sandbox_guard.0.join("nested/sub");
    let sub_str = sub.to_string_lossy().into_owned();
    let file_b = sandbox_guard.0.join("nested/b.txt");
    let file_a = sandbox_guard.0.join("nested/a.txt");
    let nested = sandbox_guard.0.join("nested");
    let missing = sandbox_guard.0.join("nested/no-such-file");
    let lifecycle_prog = file(
        "fs-lifecycle.ruchy",
        &format!(
            "def main : Result (Bool, Bool, Bool, Bool, Bool, Bool, Vec Str ?, Bool, Bool) IoError :=\n  \
             let _ := (mkdir_p \"{sub_str}\")?\n  \
             let _ := (write_file \"{}\" \"b\")?\n  \
             let _ := (write_file \"{}\" \"a\")?\n  \
             let entries := (list_dir \"{}\")?\n  \
             let ex_file := (path_exists \"{}\")?\n  \
             let ex_miss := (path_exists \"{}\")?\n  \
             let f_ok := (is_file \"{}\")?\n  \
             let f_dir := (is_file \"{}\")?\n  \
             let d_ok := (is_dir \"{}\")?\n  \
             let d_file := (is_dir \"{}\")?\n  \
             let rp := (realpath \"{}\")?\n  \
             let cur := (cwd ())?\n  \
             Ok (ex_file, ex_miss, f_ok, f_dir, d_ok, d_file, entries, rp.len > 0, cur.len > 0)\n",
            file_b.to_string_lossy(),
            file_a.to_string_lossy(),
            nested.to_string_lossy(),
            file_a.to_string_lossy(),
            missing.to_string_lossy(),
            file_a.to_string_lossy(),
            sub_str,
            sub_str,
            file_a.to_string_lossy(),
            base,
        ),
    );
    let want_life =
        "Ok (true, false, true, false, true, false, [\"a.txt\", \"b.txt\", \"sub\"], true, true)\n"
            .to_string();
    assert_eq!(
        ruchy(&["run", &lifecycle_prog]),
        (OK, want_life.clone(), String::new())
    );
    let _ = std::fs::remove_dir_all(&sandbox_guard.0);
    assert_eq!(
        build_and_run(&lifecycle_prog, "fs-lifecycle-bin"),
        (OK, want_life, String::new())
    );

    // 2b. cwd exact parity between run and compiled binary.
    let cwd_prog = file("fs-cwd.ruchy", "def main : Result Str IoError := cwd ()\n");
    let run_cwd = ruchy(&["run", &cwd_prog]);
    let build_cwd = build_and_run(&cwd_prog, "fs-cwd-bin");
    assert_eq!(run_cwd.0, OK);
    assert_eq!(run_cwd, build_cwd);

    // 3. Security refusals in both interpreter and transpiled binary.
    let unminted_guard = RemoveDirOnDrop(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("fs-unminted-{}", std::process::id())),
    );
    std::fs::create_dir_all(&unminted_guard.0).unwrap();
    let unminted_str = unminted_guard.0.to_string_lossy().into_owned();
    let long_prefix = "a".repeat(65);

    let refusal_cases: Vec<(&str, String)> = vec![
        ("rm-root", "remove_temp_dir \"/\"".to_string()),
        ("rm-empty", "remove_temp_dir \"\"".to_string()),
        ("rm-nul", "remove_temp_dir \"a\\0b\"".to_string()),
        ("rm-unminted", format!("remove_temp_dir \"{unminted_str}\"")),
        ("mktemp-empty", "mktemp_dir \"\"".to_string()),
        ("mktemp-parent", "mktemp_dir \"../evil\"".to_string()),
        ("mktemp-slash", "mktemp_dir \"a/b\"".to_string()),
        ("mktemp-bslash", "mktemp_dir \"a\\\\b\"".to_string()),
        ("mktemp-nul", "mktemp_dir \"a\\0b\"".to_string()),
        ("mktemp-long", format!("mktemp_dir \"{long_prefix}\"")),
        ("mkdir-empty", "mkdir_p \"\"".to_string()),
        ("mkdir-parent", "mkdir_p \"../evil\"".to_string()),
        ("mkdir-nested-parent", "mkdir_p \"a/../b\"".to_string()),
        ("mkdir-nul", "mkdir_p \"a\\0b\"".to_string()),
        ("exists-empty", "path_exists \"\"".to_string()),
        ("exists-nul", "path_exists \"a\\0b\"".to_string()),
        ("isfile-empty", "is_file \"\"".to_string()),
        ("isdir-empty", "is_dir \"\"".to_string()),
        ("listdir-empty", "list_dir \"\"".to_string()),
        ("realpath-empty", "realpath \"\"".to_string()),
    ];
    for (tag, expr) in &refusal_cases {
        let ret = if expr.starts_with("mktemp_dir") || expr.starts_with("realpath") {
            "Result Str IoError"
        } else if expr.starts_with("list_dir") {
            "Result (Vec Str ?) IoError"
        } else if expr.starts_with("path_exists")
            || expr.starts_with("is_file")
            || expr.starts_with("is_dir")
        {
            "Result Bool IoError"
        } else {
            "Result () IoError"
        };
        let p = file(
            &format!("fs-refuse-{tag}.ruchy"),
            &format!("def main : {ret} := {expr}\n"),
        );
        assert_eq!(
            ruchy(&["run", &p]),
            (REJECTED, "Err Denied\n".to_string(), String::new()),
            "run refusal {tag}"
        );
        if matches!(
            *tag,
            "rm-root" | "rm-unminted" | "mktemp-parent" | "mktemp-slash" | "mkdir-parent"
        ) {
            assert_eq!(
                build_and_run(&p, &format!("fs-refuse-{tag}-bin")),
                (REJECTED, "Err Denied\n".to_string(), String::new()),
                "build refusal {tag}"
            );
        }
    }
    assert!(
        unminted_guard.0.is_dir(),
        "remove_temp_dir must not touch unminted directory"
    );

    // 3b. Identity-check regressions: replacing a minted dir with a new dir
    //     or with a symlink to a victim dir must be refused without deleting
    //     the replacement/victim (tested in both interpreter and compiled binary).
    #[cfg(unix)]
    {
        let swap_prog = file(
            "fs-swap-refuse.ruchy",
            concat!(
                "def main : Result (Bool, Bool) IoError :=\n",
                "  let d1 := (mktemp_dir \"ruchy-swap-dir\")?\n",
                "  let repl := (mktemp_dir \"ruchy-swap-repl\")?\n",
                "  let _ := (exec_ok \"rmdir\" [\"--\", d1])?\n",
                "  let _ := (exec_ok \"mv\" [\"--\", repl, d1])?\n",
                "  let r1 := match remove_temp_dir d1\n",
                "    | Err Denied => true\n",
                "    | _ => false\n",
                "  let still1 := (is_dir d1)?\n",
                "  let _ := (exec_ok \"rmdir\" [\"--\", d1])?\n",
                "  let d2 := (mktemp_dir \"ruchy-swap-sym\")?\n",
                "  let victim := (mktemp_dir \"ruchy-swap-victim\")?\n",
                "  let _ := (exec_ok \"rmdir\" [\"--\", d2])?\n",
                "  let _ := (exec_ok \"ln\" [\"-s\", \"--\", victim, d2])?\n",
                "  let r2 := match remove_temp_dir d2\n",
                "    | Err Denied => true\n",
                "    | _ => false\n",
                "  let still2 := (is_dir victim)?\n",
                "  let _ := (remove_file d2)?\n",
                "  let _ := (remove_temp_dir victim)?\n",
                "  Ok (r1 && still1, r2 && still2)\n",
            ),
        );
        let swap_want = (OK, "Ok (true, true)\n".to_string(), String::new());
        assert_eq!(ruchy(&["run", &swap_prog]), swap_want, "run swap refusal");
        assert_eq!(
            build_and_run(&swap_prog, "fs-swap-refuse-bin"),
            swap_want,
            "build swap refusal"
        );
    }

    // 4. Compile-time `secret Str` refusal for all 8 Str-taking built-ins.
    let secret_cases = [
        (
            "path_exists",
            "def f (s : secret Str) : Result Bool IoError := path_exists s\n",
        ),
        (
            "is_file",
            "def f (s : secret Str) : Result Bool IoError := is_file s\n",
        ),
        (
            "is_dir",
            "def f (s : secret Str) : Result Bool IoError := is_dir s\n",
        ),
        (
            "list_dir",
            "def f (s : secret Str) : Result (Vec Str ?) IoError := list_dir s\n",
        ),
        (
            "mkdir_p",
            "def f (s : secret Str) : Result () IoError := mkdir_p s\n",
        ),
        (
            "realpath",
            "def f (s : secret Str) : Result Str IoError := realpath s\n",
        ),
        (
            "mktemp_dir",
            "def f (s : secret Str) : Result Str IoError := mktemp_dir s\n",
        ),
        (
            "remove_temp_dir",
            "def f (s : secret Str) : Result () IoError := remove_temp_dir s\n",
        ),
    ];
    for (name, src) in secret_cases {
        let p = file(&format!("fs-secret-{name}.ruchy"), src);
        let (status, _, err) = ruchy(&["check", &p]);
        assert_eq!(status, REJECTED, "{name} must reject secret Str: {err}");
        assert!(
            err.contains("secret"),
            "{name} must report secret-taint rejection, got: {err}"
        );
    }
}

#[test]
fn fmt_path_and_glob_cli_and_transpiled_parity() {
    let prog = file(
        "fmt-path-glob-parity.ruchy",
        concat!(
            "def main : (Str, Str, Str, Str, Str, Str, Bool, Bool) :=\n",
            "  let a := int_to_str (-42)\n",
            "  let b := nat_to_str 9001\n",
            "  let j := path_join \"dir/sub/\" \"file.tar.gz\"\n",
            "  let d := path_dirname j\n",
            "  let bn := path_basename j\n",
            "  let ext := path_ext j\n",
            "  let g1 := str_match_glob j \"dir/*/file.*.gz\"\n",
            "  let g2 := str_match_glob \"v9\" \"v[!0-9]\"\n",
            "  (a, b, j, d, bn, ext, g1, g2)\n",
        ),
    );
    let want = (
        OK,
        "(\"-42\", \"9001\", \"dir/sub/file.tar.gz\", \"dir/sub\", \"file.tar.gz\", \"gz\", true, false)\n"
            .to_string(),
        String::new(),
    );
    assert_eq!(ruchy(&["run", &prog]), want, "run fmt/path/glob");
    let bin = std::path::Path::new(&prog)
        .parent()
        .unwrap()
        .join("fmt-path-glob-bin");
    let bin_s = bin.to_string_lossy().to_string();
    let (status, _, err) = ruchy(&["build", &prog, "-o", &bin_s]);
    assert_eq!(status, OK, "build fmt/path/glob: {err}");
    let out = std::process::Command::new(&bin_s)
        .output()
        .expect("run built fmt/path/glob");
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout), want.1);

    let secret_cases = [
        (
            "int_to_str",
            "def f (x : secret Int) : Str := int_to_str x\n",
        ),
        (
            "nat_to_str",
            "def f (x : secret Nat) : Str := nat_to_str x\n",
        ),
        (
            "path_join",
            "def f (s : secret Str) : Str := path_join s \"b\"\n",
        ),
        (
            "path_dirname",
            "def f (s : secret Str) : Str := path_dirname s\n",
        ),
        (
            "path_basename",
            "def f (s : secret Str) : Str := path_basename s\n",
        ),
        ("path_ext", "def f (s : secret Str) : Str := path_ext s\n"),
        (
            "str_match_glob",
            "def f (s : secret Str) : Bool := str_match_glob s \"*\"\n",
        ),
    ];
    for (name, src) in secret_cases {
        let p = file(&format!("pr2-secret-{name}.ruchy"), src);
        let (status, _, err) = ruchy(&["check", &p]);
        assert_eq!(status, REJECTED, "{name} must reject secret arg: {err}");
        assert!(
            err.contains("secret"),
            "{name} must report secret-taint rejection, got: {err}"
        );
    }
}

#[test]
fn exec_with_stdin_and_tty_secret_run_and_build_parity() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let build_bin = |src: &str, name: &str| -> String {
        let bin = std::path::Path::new(src).parent().unwrap().join(name);
        let bin_s = bin.to_string_lossy().to_string();
        let (status, _, err) = ruchy(&["build", src, "-o", &bin_s]);
        assert_eq!(status, OK, "build {name}: {err}");
        bin_s
    };

    // 1. exec_with: cwd, env override, inherited secret scrubbing, stdin piping,
    //    >128 KiB stdin without deadlock, invalid env key -> Denied, missing cwd -> NotFound.
    let exec_prog = file(
        "exec-with-parity.ruchy",
        concat!(
            "def main : Result (Bool, Bool, Bool, Bool, Bool, Bool) IoError :=\n",
            "  let d := (mktemp_dir \"ruchy-ew\")?\n",
            "  let real_d := (realpath d)?\n",
            "  let (c1, o1, _) := (exec_with \"pwd\" [] d [] \"\")?\n",
            "  let cwd_ok := c1 == 0 && str_trim o1 == real_d\n",
            "  let (c2, o2, _) := (exec_with \"printenv\" [\"EW_VAR\"] \"\" [(\"EW_VAR\", \"v524\")] \"\")?\n",
            "  let env_ok := c2 == 0 && str_trim o2 == \"v524\"\n",
            "  let (c3, o3, _) := (exec_with \"tr\" [\"a-z\", \"A-Z\"] \"\" [] \"hello\\n\")?\n",
            "  let stdin_ok := c3 == 0 && o3 == \"HELLO\\n\"\n",
            "  let mut big := \"0123456789abcdef\"\n",
            "  let mut k := 0\n",
            "  while k < 13 do\n",
            "    big := str_join \"\" [big, big]\n",
            "    k := k + 1\n",
            "  let (c4, o4, _) := (exec_with \"cat\" [] \"\" [] big)?\n",
            "  let big_ok := c4 == 0 && o4 == big\n",
            "  let bad_env := match exec_with \"true\" [] \"\" [(\"A=B\", \"1\")] \"\"\n",
            "    | Err Denied => true\n",
            "    | _ => false\n",
            "  let bad_cwd := match exec_with \"true\" [] \"/no/such/ruchy/cwd/524\" [] \"\"\n",
            "    | Err NotFound => true\n",
            "    | _ => false\n",
            "  let _ := (remove_temp_dir d)?\n",
            "  Ok (cwd_ok, env_ok, stdin_ok, big_ok, bad_env, bad_cwd)\n",
        ),
    );
    let ew_want = (
        OK,
        "Ok (true, true, true, true, true, true)\n".to_string(),
        String::new(),
    );
    assert_eq!(ruchy(&["run", &exec_prog]), ew_want, "run exec_with");
    let ew_bin = build_bin(&exec_prog, "exec-with-parity-bin");
    let ew_out = Command::new(&ew_bin).output().expect("run built exec_with");
    assert_eq!(ew_out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&ew_out.stdout), ew_want.1);

    // 2. exec_with scrubs inherited secret-named env vars from parent process.
    let scrub_prog = file(
        "exec-with-scrub.ruchy",
        concat!(
            "def main : Result Int IoError :=\n",
            "  let (rc, _, _) := (exec_with \"printenv\" [\"RUCHY_TEST_SECRET_TOKEN\"] \"\" [] \"\")?\n",
            "  Ok rc\n",
        ),
    );
    let scrub_bin = build_bin(&scrub_prog, "exec-with-scrub-bin");
    for (label, mut cmd) in [
        ("run", {
            let mut c = Command::new(env!("CARGO_BIN_EXE_ruchy"));
            c.args(["run", &scrub_prog]);
            c
        }),
        ("build", Command::new(&scrub_bin)),
    ] {
        let out = cmd
            .env("RUCHY_TEST_SECRET_TOKEN", "should-be-scrubbed")
            .output()
            .expect("run scrub test");
        assert_eq!(out.status.code(), Some(0), "{label} scrub exit");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "Ok 1\n",
            "{label} secret env must be scrubbed"
        );
    }

    // 3. read_stdin parity across `ruchy run` and `ruchy build`.
    let stdin_prog = file(
        "read-stdin-parity.ruchy",
        concat!(
            "def main : Result Str IoError :=\n",
            "  let s := (read_stdin ())?\n",
            "  Ok (str_trim s)\n",
        ),
    );
    let stdin_bin = build_bin(&stdin_prog, "read-stdin-parity-bin");
    for (label, mut cmd) in [
        ("run", {
            let mut c = Command::new(env!("CARGO_BIN_EXE_ruchy"));
            c.args(["run", &stdin_prog]);
            c
        }),
        ("build", Command::new(&stdin_bin)),
    ] {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn read_stdin");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"  piped-524-payload \n")
            .expect("write stdin");
        let out = child.wait_with_output().expect("wait read_stdin");
        assert_eq!(out.status.code(), Some(0), "{label} read_stdin exit");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "Ok \"piped-524-payload\"\n",
            "{label} read_stdin output"
        );
    }

    // 4. read_tty_secret compile-time `secret Str` taint enforcement.
    let secret_cases = [
        (
            "tty_to_print",
            "def main : Result Nat IoError :=\n  let s := (read_tty_secret \"pw: \")?\n  print s\n",
        ),
        (
            "tty_to_eprint",
            "def main : Result Nat IoError :=\n  let s := (read_tty_secret \"pw: \")?\n  eprint s\n",
        ),
        (
            "tty_to_write_file",
            "def main : Result Nat IoError :=\n  let s := (read_tty_secret \"pw: \")?\n  write_file \"/tmp/nope\" s\n",
        ),
        (
            "tty_to_exec_with_stdin",
            "def main : Result (Int, Str, Str) IoError :=\n  let s := (read_tty_secret \"pw: \")?\n  exec_with \"cat\" [] \"\" [] s\n",
        ),
        (
            "secret_prompt_to_tty",
            "def f (p : secret Str) : Result (secret Str) IoError := read_tty_secret p\n",
        ),
        (
            "secret_prog_to_exec_with",
            "def f (p : secret Str) : Result (Int, Str, Str) IoError := exec_with p [] \"\" [] \"\"\n",
        ),
        (
            "secret_prog_to_exec_with_secrets",
            "def f (p : secret Str) : Result (Int, Str, Str) IoError := exec_with_secrets p [] \"\" [] [] \"\"\n",
        ),
        (
            "secret_arg_to_exec_with_secrets",
            "def f (a : secret Str) : Result (Int, Str, Str) IoError := exec_with_secrets \"echo\" [a] \"\" [] [] \"\"\n",
        ),
        (
            "secret_cwd_to_exec_with_secrets",
            "def f (d : secret Str) : Result (Int, Str, Str) IoError := exec_with_secrets \"pwd\" [] d [] [] \"\"\n",
        ),
        (
            "secret_pub_env_to_exec_with_secrets",
            "def f (v : secret Str) : Result (Int, Str, Str) IoError := exec_with_secrets \"env\" [] \"\" [(\"K\", v)] [] \"\"\n",
        ),
        (
            "secret_stdin_to_exec_with_secrets",
            "def f (s : secret Str) : Result (Int, Str, Str) IoError := exec_with_secrets \"cat\" [] \"\" [] [] s\n",
        ),
        (
            "secret_key_to_exec_with_secrets",
            "def f (k : secret Str) (v : secret Str) : Result (Int, Str, Str) IoError := exec_with_secrets \"env\" [] \"\" [] [(k, v)] \"\"\n",
        ),
    ];
    for (name, src) in secret_cases {
        let p = file(&format!("pr1-secret-{name}.ruchy"), src);
        let (status, _, err) = ruchy(&["check", &p]);
        assert_eq!(status, REJECTED, "{name} must reject secret Str: {err}");
        assert!(
            err.contains("secret"),
            "{name} must report secret-taint rejection, got: {err}"
        );
    }

    // 4b. exec_with_secrets: forwards explicitly listed secret_env values to
    //     authorized child, continues scrubbing unlisted secrets, rejects
    //     invalid/overlapping keys with Err Denied, passes `ruchy prove`, and
    //     matches between `ruchy run` and `ruchy build`.
    let ews_prog = file(
        "exec-with-secrets-parity.ruchy",
        concat!(
            "def main : Result (Bool, Bool, Bool, Bool, Bool, Bool) IoError :=\n",
            "  let hf := (secret_env \"HF_TOKEN\")?\n",
            "  let (c1, o1, _) := (exec_with_secrets \"printenv\" [\"HF_TOKEN\"] \"\" [] [(\"HF_TOKEN\", hf)] \"\")?\n",
            "  let forwarded_ok := c1 == 0 && str_trim o1 == \"hf_880_authorized\"\n",
            "  let (c2, _, _) := (exec_with_secrets \"printenv\" [\"CARGO_REGISTRY_TOKEN\"] \"\" [] [(\"HF_TOKEN\", hf)] \"\")?\n",
            "  let unlisted_scrubbed := c2 != 0\n",
            "  let (c3, _, _) := (exec_with \"printenv\" [\"HF_TOKEN\"] \"\" [] \"\")?\n",
            "  let plain_scrubbed := c3 != 0\n",
            "  let overlap_denied := match exec_with_secrets \"true\" [] \"\" [(\"HF_TOKEN\", \"pub\")] [(\"HF_TOKEN\", hf)] \"\"\n",
            "    | Err Denied => true\n",
            "    | _ => false\n",
            "  let bad_key_denied := match exec_with_secrets \"true\" [] \"\" [] [(\"BAD=KEY\", hf)] \"\"\n",
            "    | Err Denied => true\n",
            "    | _ => false\n",
            "  let bad_nul_denied := match exec_with_secrets \"true\" [] \"\" [] [(\"HF_TOKEN\", \"bad\\0val\")] \"\"\n",
            "    | Err Denied => true\n",
            "    | _ => false\n",
            "  Ok (forwarded_ok, unlisted_scrubbed, plain_scrubbed, overlap_denied, bad_key_denied, bad_nul_denied)\n",
        ),
    );
    let (prove_rc, _, prove_err) = ruchy(&["prove", &ews_prog]);
    assert_eq!(prove_rc, OK, "prove exec_with_secrets: {prove_err}");
    let ews_bin = build_bin(&ews_prog, "exec-with-secrets-parity-bin");
    for (label, mut cmd) in [
        ("run", {
            let mut c = Command::new(env!("CARGO_BIN_EXE_ruchy"));
            c.args(["run", &ews_prog]);
            c
        }),
        ("build", Command::new(&ews_bin)),
    ] {
        let out = cmd
            .env("HF_TOKEN", "hf_880_authorized")
            .env("CARGO_REGISTRY_TOKEN", "cio_must_remain_scrubbed")
            .output()
            .expect("run exec_with_secrets parity");
        assert_eq!(out.status.code(), Some(0), "{label} exec_with_secrets exit");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "Ok (true, true, true, true, true, true)\n",
            "{label} exec_with_secrets output"
        );
    }

    // 4c. Standalone `exec_with_secrets` (no `exec_with`, no `secret_env`, no other IO/EXEC):
    //     proves `assemble_runtime` emits `proc_exec_with_secrets` via `"proc_"` trigger.
    let ews_solo_prog = file(
        "exec-with-secrets-solo.ruchy",
        concat!(
            "def main : Result Int IoError :=\n",
            "  let (rc, _, _) := (exec_with_secrets \"true\" [] \"\" [] [] \"\")?\n",
            "  Ok rc\n",
        ),
    );
    let ews_solo_bin = build_bin(&ews_solo_prog, "exec-with-secrets-solo-bin");
    assert_eq!(
        ruchy(&["run", &ews_solo_prog]),
        (OK, "Ok 0\n".to_string(), String::new()),
        "run standalone exec_with_secrets"
    );
    let solo_out = Command::new(&ews_solo_bin)
        .output()
        .expect("run built standalone exec_with_secrets");
    assert_eq!(solo_out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&solo_out.stdout), "Ok 0\n");

    // 5. read_tty_secret fails closed (never hangs, never reads stdin) when no controlling TTY.
    #[cfg(unix)]
    {
        let tty_prog = file(
            "tty-fail-closed.ruchy",
            concat!(
                "def main : Result Bool IoError :=\n",
                "  match read_tty_secret \"pw: \"\n",
                "  | Ok _ => Ok false\n",
                "  | Err _ => Ok true\n",
            ),
        );
        let tty_bin = build_bin(&tty_prog, "tty-fail-closed-bin");
        for (label, args) in [
            ("run", vec![env!("CARGO_BIN_EXE_ruchy"), "run", &tty_prog]),
            ("build", vec![tty_bin.as_str()]),
        ] {
            let out = Command::new("setsid")
                .args(["-w"])
                .args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()
                .expect("run setsid tty fail-closed");
            assert_eq!(out.status.code(), Some(0), "{label} setsid exit");
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                "Ok true\n",
                "{label} read_tty_secret without TTY must return Err"
            );
        }
    }
}

#[test]
fn fs_meta_and_walk_cli_and_transpiled_parity() {
    let prog = file(
        "fs-meta-walk-parity.ruchy",
        concat!(
            "def main : Result (Nat, Nat, Bool, Bool, Bool, Bool, Nat) IoError :=\n",
            "  let d := (mktemp_dir \"ruchy-fs-meta\")?\n",
            "  let sub := str_join \"\" [d, \"/sub\"]\n",
            "  let _ := (mkdir_p sub)?\n",
            "  let f1 := str_join \"\" [d, \"/a.txt\"]\n",
            "  let f2 := str_join \"\" [d, \"/b.txt\"]\n",
            "  let f3 := str_join \"\" [d, \"/c.txt\"]\n",
            "  let _ := (write_file f1 \"hello!\")?\n",
            "  let sz := (file_size f1)?\n",
            "  let cp := (copy_file f1 f2)?\n",
            "  let _ := (rename_file f2 f3)?\n",
            "  let _ := (chmod_mode f1 420)?\n",
            "  let ex0 := (is_executable f1)?\n",
            "  let _ := (chmod_mode f1 493)?\n",
            "  let ex1 := (is_executable f1)?\n",
            "  let link := str_join \"\" [sub, \"/loop\"]\n",
            "  let _ := (exec_ok \"ln\" [\"-s\", \"--\", d, link])?\n",
            "  let sym1 := (is_symlink link)?\n",
            "  let sym0 := (is_symlink f1)?\n",
            "  let walked := (walk_dir d)?\n",
            "  let _ := (remove_temp_dir d)?\n",
            "  Ok (sz, cp, ex0, ex1, sym1, sym0, walked.len)\n",
        ),
    );
    let want = (
        OK,
        "Ok (6, 6, false, true, true, false, 4)\n".to_string(),
        String::new(),
    );
    assert_eq!(ruchy(&["run", &prog]), want, "run fs_meta_walk");
    let bin = std::path::Path::new(&prog)
        .parent()
        .unwrap()
        .join("fs-meta-walk-bin");
    let bin_s = bin.to_string_lossy().to_string();
    let (status, _, err) = ruchy(&["build", &prog, "-o", &bin_s]);
    assert_eq!(status, OK, "build fs_meta_walk: {err}");
    let out = std::process::Command::new(&bin_s)
        .output()
        .expect("run built fs_meta_walk");
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout), want.1);

    let secret_cases = [
        (
            "file_size",
            "def f (s : secret Str) : Result Nat IoError := file_size s\n",
        ),
        (
            "is_symlink",
            "def f (s : secret Str) : Result Bool IoError := is_symlink s\n",
        ),
        (
            "is_executable",
            "def f (s : secret Str) : Result Bool IoError := is_executable s\n",
        ),
        (
            "chmod_mode",
            "def f (s : secret Str) : Result () IoError := chmod_mode s 420\n",
        ),
        (
            "copy_file",
            "def f (s : secret Str) : Result Nat IoError := copy_file s \"/tmp/x\"\n",
        ),
        (
            "rename_file",
            "def f (s : secret Str) : Result () IoError := rename_file s \"/tmp/x\"\n",
        ),
        (
            "walk_dir",
            "def f (s : secret Str) : Result (Vec Str ?) IoError := walk_dir s\n",
        ),
    ];
    for (name, src) in secret_cases {
        let p = file(&format!("pr3-secret-{name}.ruchy"), src);
        let (status, _, err) = ruchy(&["check", &p]);
        assert_eq!(status, REJECTED, "{name} must reject secret Str: {err}");
        assert!(
            err.contains("secret"),
            "{name} must report secret-taint rejection, got: {err}"
        );
    }
}

#[test]
fn time_and_sha256_cli_and_transpiled_parity() {
    let prog = file(
        "time-sha256-parity.ruchy",
        concat!(
            "def main : Result (Str, Str, Bool, Bool, Bool, Bool, Bool, Bool, Bool) IoError :=\n",
            "  let d := (mktemp_dir \"ruchy-th\")?\n",
            "  let f := path_join d \"payload.txt\"\n",
            "  let _ := (write_file f \"abc\")?\n",
            "  let h_empty := sha256_str \"\"\n",
            "  let h_abc := sha256_str \"abc\"\n",
            "  let h_file := (sha256_file f)?\n",
            "  let file_eq := h_file == h_abc\n",
            "  let bad_dir := match sha256_file d\n",
            "    | Err Denied => true\n",
            "    | _ => false\n",
            "  let bad_dev := match sha256_file \"/dev/zero\"\n",
            "    | Err Denied => true\n",
            "    | _ => false\n",
            "  let ep := (now_epoch_ms ())?\n",
            "  let ep_ok := ep > 1577836800000\n",
            "  let iso := (now_utc_iso ())?\n",
            "  let iso_ok := str_ends_with iso \"Z\" && str_contains iso \"T\"\n",
            "  let m1 := (now_monotonic_ms ())?\n",
            "  let _ := (sleep_ms 1)?\n",
            "  let m2 := (now_monotonic_ms ())?\n",
            "  let mono_ok := m2 >= m1\n",
            "  let bad_sleep := match sleep_ms 86400001\n",
            "    | Err Denied => true\n",
            "    | _ => false\n",
            "  let _ := (remove_temp_dir d)?\n",
            "  Ok (h_empty, h_abc, file_eq, bad_dir, bad_dev, ep_ok, iso_ok, mono_ok, bad_sleep)\n",
        ),
    );
    let want = (
        OK,
        "Ok (\"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\", \"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\", true, true, true, true, true, true, true)\n".to_string(),
        String::new(),
    );
    assert_eq!(ruchy(&["run", &prog]), want, "run time/sha256");
    let bin = std::path::Path::new(&prog)
        .parent()
        .unwrap()
        .join("time-sha256-bin");
    let bin_s = bin.to_string_lossy().to_string();
    let (status, _, err) = ruchy(&["build", &prog, "-o", &bin_s]);
    assert_eq!(status, OK, "build time/sha256: {err}");
    let out = std::process::Command::new(&bin_s)
        .output()
        .expect("run built time/sha256");
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout), want.1);

    let secret_cases = [
        (
            "sha256_str",
            "def f (s : secret Str) : Str := sha256_str s\n",
        ),
        (
            "sha256_file",
            "def f (s : secret Str) : Result Str IoError := sha256_file s\n",
        ),
        (
            "sleep_ms",
            "def f (n : secret Nat) : Result () IoError := sleep_ms n\n",
        ),
    ];
    for (name, src) in secret_cases {
        let p = file(&format!("pr4-secret-{name}.ruchy"), src);
        let (status, _, err) = ruchy(&["check", &p]);
        assert_eq!(status, REJECTED, "{name} must reject secret arg: {err}");
        assert!(
            err.contains("secret"),
            "{name} must report secret-taint rejection, got: {err}"
        );
    }
}

#[test]
fn fail_closed_exit_status_on_main_result_err_and_negative_exit_codes() {
    let run_packed = |src: &str| -> (u8, String, String) {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let status =
            ruchy::cli::run_packed_with_args(src, ruchy::wasm::TERSE, &[], &mut out, &mut err);
        (
            status,
            String::from_utf8(out).expect("utf8 stdout"),
            String::from_utf8(err).expect("utf8 stderr"),
        )
    };

    // 1. Returning Err from main : Result T E (including via `?`) exits REJECTED (1)
    //    across interpreter, JIT, --format json, packed WASM runtime, and transpiled Rust.
    let err_src = "def main : Result () IoError :=\n  let _ := (exec \"/nonexistent-ruchy-833-binary\" [])?\n  Ok ()\n";
    let err_file = file("exit-status-main-err.ruchy", err_src);
    let want_err = (REJECTED, "Err NotFound\n".to_string(), String::new());
    assert_eq!(ruchy(&["run", "--engine", "vm", &err_file]), want_err);
    assert_eq!(ruchy(&["run", "--engine", "jit", &err_file]), want_err);
    assert_eq!(run_packed(err_src), want_err);
    assert_eq!(
        build_and_run(&err_file, "exit-status-main-err-bin"),
        want_err
    );
    let (json_status, json_out, json_err) = ruchy(&["run", "--format", "json", &err_file]);
    assert_eq!((json_status, json_err.as_str()), (REJECTED, ""));
    assert!(json_out.contains("\"ok\":false"), "{json_out}");
    assert!(
        json_out.contains("\"value\":\"Err NotFound\""),
        "{json_out}"
    );

    // 2. Returning Ok from main : Result T E still exits OK (0) across all backends.
    let ok_src = "def main : Result () IoError := Ok ()\n";
    let ok_file = file("exit-status-main-ok.ruchy", ok_src);
    let want_ok = (OK, "Ok ()\n".to_string(), String::new());
    assert_eq!(ruchy(&["run", "--engine", "vm", &ok_file]), want_ok);
    assert_eq!(ruchy(&["run", "--engine", "jit", &ok_file]), want_ok);
    assert_eq!(run_packed(ok_src), want_ok);
    assert_eq!(build_and_run(&ok_file, "exit-status-main-ok-bin"), want_ok);

    // 3. Negative exit codes (including -1 and i64::MIN) fail closed as 1,
    //    0 stays 0, 1..=255 stays n, and >255 clamps to 255 across all backends.
    let exit_cases = [
        ("zero", "0", 0u8),
        ("neg1", "0 - 1", 1u8),
        ("neg5", "0 - 5", 1u8),
        ("i64min", "0 - 9223372036854775807 - 1", 1u8),
        ("code42", "42", 42u8),
        ("over255", "999", 255u8),
    ];
    for (tag, expr, want) in exit_cases {
        let src = format!("def main : Result () IoError := exit ({expr})\n");
        let p = file(&format!("exit-status-exit-{tag}.ruchy"), &src);
        let expected = (want, String::new(), String::new());
        assert_eq!(
            ruchy(&["run", "--engine", "vm", &p]),
            expected,
            "vm exit {tag}"
        );
        assert_eq!(
            ruchy(&["run", "--engine", "jit", &p]),
            expected,
            "jit exit {tag}"
        );
        assert_eq!(run_packed(&src), expected, "packed exit {tag}");
        assert_eq!(
            build_and_run(&p, &format!("exit-status-exit-{tag}-bin")),
            expected,
            "rust exit {tag}"
        );
    }

    // 4. Custom non-Result sum type returning variant tag 1 exits OK (0) —
    //    detection checks the Result type, not merely variant tag 1.
    let custom_src = "type MySum := | Good Int | Bad Int\ndef main : MySum := Bad 7\n";
    let custom_file = file("exit-status-custom-sum.ruchy", custom_src);
    let want_custom = (OK, "Bad 7\n".to_string(), String::new());
    assert_eq!(ruchy(&["run", "--engine", "vm", &custom_file]), want_custom);
    assert_eq!(
        ruchy(&["run", "--engine", "jit", &custom_file]),
        want_custom
    );
    assert_eq!(run_packed(custom_src), want_custom);
    assert_eq!(
        build_and_run(&custom_file, "exit-status-custom-sum-bin"),
        want_custom
    );

    // 5. `secret (Result Int Int)` never leaks its hidden Ok/Err tag via exit code.
    let secret_src = "def main : secret (Result Int Int) := Err 1\n";
    let secret_file = file("exit-status-secret-result.ruchy", secret_src);
    let want_secret = (OK, "<secret>\n".to_string(), String::new());
    assert_eq!(ruchy(&["run", "--engine", "vm", &secret_file]), want_secret);
    assert_eq!(
        ruchy(&["run", "--engine", "jit", &secret_file]),
        want_secret
    );
    assert_eq!(run_packed(secret_src), want_secret);
    assert_eq!(
        build_and_run(&secret_file, "exit-status-secret-result-bin"),
        want_secret
    );
}
