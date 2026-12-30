//! Interpreter vs compiled-Rust parity for direct-process `exec` built-ins.

use crate::emitted::{both, rust};
use std::path::Path;
use std::process::Command;

#[test]
fn exec_matches_compiled_rust() {
    let (_, out) = both(
        "proc_exec",
        "def main : Result (Int, Str, Str) IoError := exec \"echo\" [\"hi\"]\n",
        false,
    );
    assert_eq!(out, "Ok (0, \"hi\\n\", \"\")\n");

    let (_, missing) = both(
        "proc_exec_not_found",
        "def main : Result (Int, Str, Str) IoError := exec \"/no/such/ruchy/binary\" []\n",
        false,
    );
    assert_eq!(missing, "Err NotFound\n");

    let (_, not_text) = both(
        "proc_exec_not_text",
        "def main : Result (Int, Str, Str) IoError := exec \"printf\" [\"\\\\377\\\\376\"]\n",
        false,
    );
    assert_eq!(not_text, "Err NotText\n");

    let (_, over_cap) = both(
        "proc_exec_over_cap",
        "def main : Result (Int, Str, Str) IoError := exec \"head\" [\"-c\", \"16777217\", \"/dev/zero\"]\n",
        false,
    );
    assert_eq!(over_cap, "Err IoFailed\n");
}

#[test]
fn exec_ok_matches_compiled_rust() {
    let (_, ok) = both(
        "proc_exec_ok",
        "def main : Result Str IoError := exec_ok \"echo\" [\"ok\"]\n",
        false,
    );
    assert_eq!(ok, "Ok \"ok\\n\"\n");

    let (_, not_text) = both(
        "proc_exec_ok_not_text",
        "def main : Result Str IoError := exec_ok \"printf\" [\"\\\\377\\\\376\"]\n",
        false,
    );
    assert_eq!(not_text, "Err NotText\n");

    // Non-UTF-8 stderr is ignored by `exec_ok` on exit 0.
    let (_, stderr_ignored) = both(
        "proc_exec_ok_stderr_ignored",
        "def main : Result Str IoError := exec_ok \"/bin/sh\" [\"-c\", \"printf '\\\\377\\\\376' >&2; printf ok\"]\n",
        false,
    );
    assert_eq!(stderr_ignored, "Ok \"ok\"\n");

    let (_, stop) = both(
        "proc_exec_ok_err",
        "def main : Result Str IoError :=\n  let _ := (exec_ok \"false\" [])?\n  Ok \"unreachable\"\n",
        false,
    );
    assert_eq!(stop, "Err IoFailed\n");

    let (_, handled) = both(
        "proc_exec_ok_match",
        "def main : Result Str IoError :=\n  match exec_ok \"false\" []\n  | Ok s => Ok s\n  | Err _ => Ok \"handled\"\n",
        false,
    );
    assert_eq!(handled, "Ok \"handled\"\n");
}

#[test]
fn pipe_matches_compiled_rust() {
    let (_, out) = both(
        "proc_pipe",
        "def main : Result (Int, Str, Str) IoError := pipe \"printf\" [\"a\\nb\\n\"] \"wc\" [\"-l\"]\n",
        false,
    );
    assert!(
        out.starts_with("Ok (0, \"") && out.contains("2\\n"),
        "{out}"
    );

    let (_, fail) = both(
        "proc_pipe_fail",
        "def main : Result (Int, Str, Str) IoError := pipe \"false\" [] \"true\" []\n",
        false,
    );
    assert_eq!(fail, "Ok (1, \"\", \"\")\n");

    let (_, not_text) = both(
        "proc_pipe_not_text",
        "def main : Result (Int, Str, Str) IoError := pipe \"printf\" [\"\\\\377\\\\376\"] \"cat\" []\n",
        false,
    );
    assert_eq!(not_text, "Err NotText\n");

    let (_, stderr_and_c2) = both(
        "proc_pipe_stderr_c2",
        "def main : Result (Int, Str, Str) IoError := pipe \"/bin/sh\" [\"-c\", \"echo e1 >&2; exit 2\"] \"/bin/sh\" [\"-c\", \"echo e2 >&2; exit 3\"]\n",
        false,
    );
    assert_eq!(stderr_and_c2, "Ok (3, \"\", \"e1\\ne2\\n\")\n");

    let (_, sigpipe) = both(
        "proc_pipe_sigpipe",
        "def main : Result (Int, Str, Str) IoError := pipe \"yes\" [] \"head\" [\"-n\", \"1\"]\n",
        false,
    );
    assert_eq!(sigpipe, "Ok (-1, \"y\\n\", \"\")\n");
}

#[test]
fn exec_timeout_matches_compiled_rust() {
    let (_, fast) = both(
        "proc_exec_timeout_fast",
        "def main : Result (Int, Str, Str) IoError := exec_timeout 2000 \"echo\" [\"fast\"]\n",
        false,
    );
    assert_eq!(fast, "Ok (0, \"fast\\n\", \"\")\n");

    let (_, zero) = both(
        "proc_exec_timeout_zero",
        "def main : Result (Int, Str, Str) IoError := exec_timeout 0 \"sleep\" [\"1\"]\n",
        false,
    );
    assert_eq!(zero, "Err IoFailed\n");

    let (_, slow) = both(
        "proc_exec_timeout_slow",
        "def main : Result (Int, Str, Str) IoError := exec_timeout 100 \"sleep\" [\"5\"]\n",
        false,
    );
    assert_eq!(slow, "Err IoFailed\n");

    let (_, grandchild) = both(
        "proc_exec_timeout_grandchild",
        "def main : Result (Int, Str, Str) IoError := exec_timeout 2000 \"/bin/sh\" [\"-c\", \"(sleep 5 &); echo hi\"]\n",
        false,
    );
    assert_eq!(grandchild, "Err IoFailed\n");
}

#[test]
fn secret_env_vars_are_scrubbed_in_vm_and_compiled_rust() {
    let src = "\
def main : Result (Int, Str, Str) IoError :=
  exec \"/bin/sh\" [\"-c\", \"printf '%s|%s|%s' \\\"$RUCHY_MCP_TOKEN\\\" \\\"$MY_API_SECRET\\\" \\\"$RUCHY_TEST_PUBLIC\\\"\"]
";
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("emitted-proc_env_scrub");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.ruchy"), src).unwrap();
    std::fs::write(dir.join("t.rs"), rust(src, false)).unwrap();
    let built = Command::new("rustc")
        .args(["--edition", "2021", "-O", "-o", "t", "t.rs"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");

    let run_with_env = |mut cmd: Command| {
        let out = cmd
            .env("RUCHY_MCP_TOKEN", "topsecret_token_value")
            .env("MY_API_SECRET", "hidden_secret_value")
            .env("RUCHY_TEST_PUBLIC", "visible")
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };

    let native_out = run_with_env(Command::new(dir.join("t")));
    let mut vm_cmd = Command::new(env!("CARGO_BIN_EXE_ruchy"));
    vm_cmd.args(["run", "--engine", "vm", "t.ruchy"]);
    let vm_out = run_with_env(vm_cmd);
    assert_eq!(native_out, "Ok (0, \"||visible\", \"\")\n");
    assert_eq!(vm_out, native_out);
}

#[test]
fn exec_effect_is_separate_from_io() {
    use ruchy::effect::Effects;
    let src = "\
def run_exec : Result (Int, Str, Str) IoError := exec \"echo\" [\"a\"]
def run_ok : Result Str IoError := exec_ok \"echo\" [\"a\"]
def run_pipe : Result (Int, Str, Str) IoError := pipe \"echo\" [\"a\"] \"cat\" []
def run_to : Result (Int, Str, Str) IoError := exec_timeout 50 \"echo\" [\"a\"]
def read_it (p : Str) : Result Str IoError := read_file p
def both_fx (p : Str) : Result Str IoError :=
  let _ := (read_file p)?
  exec_ok \"echo\" [\"a\"]
def main : Int := 0
";
    let parsed = ruchy::parse::parse(src).unwrap();
    let typed = ruchy::check::check(&parsed).unwrap();
    let effect_of = |name: &str| {
        typed
            .fns
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.effects)
            .unwrap()
    };
    assert_eq!(effect_of("run_exec"), Effects::EXEC);
    assert_eq!(effect_of("run_ok"), Effects::EXEC);
    assert_eq!(effect_of("run_pipe"), Effects::EXEC);
    assert_eq!(effect_of("run_to"), Effects::EXEC);
    assert_eq!(effect_of("read_it"), Effects::IO);
    assert_eq!(effect_of("both_fx"), Effects::IO.with(Effects::EXEC));
    assert_eq!(effect_of("both_fx").to_string(), "io exec");
    assert_eq!(effect_of("main"), Effects::PURE);

    // An `exec` function must return a `Result`, just like `io` / `mcp`.
    let bad = "\
def bad : Int :=
  match exec \"echo\" [\"a\"]
  | Ok _ => 0
  | Err _ => 1
def main : Int := bad
";
    let parsed_bad = ruchy::parse::parse(bad).unwrap();
    let err = ruchy::check::check(&parsed_bad).unwrap_err();
    assert!(
        err.msg
            .contains("`bad` is `exec`, so it must return a `Result`"),
        "{}",
        err.msg
    );
}

#[test]
fn exec_is_rejected_in_contracts_and_total_defs() {
    for (name, call) in [
        ("exec", "exec \"echo\" [\"a\"]"),
        ("exec_ok", "exec_ok \"echo\" [\"a\"]"),
        ("pipe", "pipe \"echo\" [\"a\"] \"cat\" []"),
        ("exec_timeout", "exec_timeout 50 \"echo\" [\"a\"]"),
    ] {
        let req_src = format!(
            "def f (x : Int) : Int requires (match {call} | Ok _ => true | Err _ => false) := x\ndef main : Int := f 1\n"
        );
        let err = ruchy::check::check(&ruchy::parse::parse(&req_src).unwrap()).unwrap_err();
        assert!(
            err.msg
                .contains("a `requires` must be `pure`, and this one is `exec`"),
            "{name}: {}",
            err.msg
        );

        let ens_src = format!(
            "def f (x : Int) : Int ensures (match {call} | Ok _ => result == x | Err _ => false) := x\ndef main : Int := f 1\n"
        );
        let err = ruchy::check::check(&ruchy::parse::parse(&ens_src).unwrap()).unwrap_err();
        assert!(
            err.msg
                .contains("an `ensures` must be `pure`, and this one is `exec`"),
            "{name}: {}",
            err.msg
        );

        let ret = if name == "exec_ok" {
            "Result Str IoError"
        } else {
            "Result (Int, Str, Str) IoError"
        };
        let total_src = format!("total def f : {ret} := {call}\ndef main : Int := 0\n");
        let checked = ruchy::check::check(&ruchy::parse::parse(&total_src).unwrap()).unwrap();
        assert_eq!(
            checked.fallbacks.len(),
            1,
            "{name}: {:?}",
            checked.fallbacks
        );
        assert!(
            checked.fallbacks[0].msg.contains("`exec` effect"),
            "{name}: {}",
            checked.fallbacks[0].msg
        );
    }
}
