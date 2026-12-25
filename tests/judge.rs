//! `ruchy judge` as it is used: a program, a recipe, and what is said.

use ruchy::json::Json;
use std::path::{Path, PathBuf};
use std::process::Command;

const PROGRAM: &str = "examples/judge/rows.ruchy";
const RECIPE: &str = "examples/judge/rows.recipe";

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("ruchy-judge-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).expect("a folder");
        Folder(path)
    }
    fn write(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("written");
        path.display().to_string()
    }
    /// A program for `sh`, written by another process: one that this process
    /// has open cannot run, and a test beside this one may start a program
    /// just then.
    #[cfg(unix)]
    fn script(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        let mut write = Command::new("sh");
        write.args([
            "-c",
            "printf '#!/bin/sh\n%s\n' \"$1\" > \"$0\"; chmod 755 \"$0\"",
        ]);
        assert!(write.arg(&path).arg(text).status().expect("sh").success());
        path.display().to_string()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The status, and what is written to the output and to the errors.
fn judge(
    args: &[&str],
    lean: Option<&std::ffi::OsStr>,
    cache: &Path,
) -> (Option<i32>, String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_ruchy"));
    c.current_dir(env!("CARGO_MANIFEST_DIR"));
    c.arg("judge").args(args).env_remove("RUCHY_LEAN");
    c.env("RUCHY_PROOF_CACHE", cache);
    if let Some(lean) = lean {
        c.env("RUCHY_LEAN", lean);
    }
    let out = c.output().expect("ruchy runs");
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (out.status.code(), text(&out.stdout), text(&out.stderr))
}

#[test]
fn the_ways_to_ask_wrongly() {
    let dir = Folder::new("wrong");
    let ask = |args: &[&str]| judge(args, None, &dir.0);
    let (status, out, _) = ask(&["--help"]);
    assert_eq!(status, Some(0));
    assert!(out.starts_with("usage: ruchy judge "), "{out}");
    let (status, _, err) = ask(&[PROGRAM]);
    assert_eq!(status, Some(2));
    assert!(err.starts_with("judge: usage: ruchy judge "), "{err}");
    let recipe = dir.write("wrong.recipe", "jam times 0\n");
    let none = dir.0.join("none").display().to_string();
    for (args, wanted) in [
        ([none.as_str(), RECIPE], format!("judge: {none}: ")),
        ([PROGRAM, none.as_str()], format!("judge: {none}: ")),
        (
            [PROGRAM, recipe.as_str()],
            format!("judge: {recipe}: line 1: a step is "),
        ),
        (
            [PROGRAM, RECIPE],
            "judge: nothing is judged without Lean: RUCHY_LEAN ".to_string(),
        ),
    ] {
        let (status, out, err) = ask(&args);
        assert_eq!((status, out.as_str()), (Some(1), ""), "{args:?}");
        assert!(err.starts_with(&wanted), "{args:?}: {err}");
    }
}

#[test]
fn the_claim_can_be_read_without_lean() {
    let dir = Folder::new("claim");
    let (status, out, err) = judge(&["--lean", PROGRAM, RECIPE], None, &dir.0);
    assert_eq!((status, err.as_str()), (Some(0), ""));
    assert!(out.contains("theorem same : plain.Eqv fast :="), "{out}");
    assert!(out.ends_with("#print axioms same\n"), "{out}");
}

/// A try that is refused is written down like any other.
#[test]
fn a_recipe_that_cannot_be_followed_is_refused_and_recorded() {
    let dir = Folder::new("refused");
    let recipe = dir.write("no.recipe", "jam times 7 4\n");
    let tries = dir.0.join("tries.jsonl").display().to_string();
    let args = ["--record", &tries, "--by", "a \"model\"", PROGRAM, &recipe];
    for n in 1..=2 {
        let (status, out, err) = judge(&args, None, &dir.0);
        assert_eq!((status, err.as_str()), (Some(1), ""));
        assert_eq!(out, "refused: jam times 7 4: the function has 2 loops\n");
        let lines = std::fs::read_to_string(&tries).expect("tries");
        assert_eq!(lines.lines().count(), n);
        let line = ruchy::json::read(lines.lines().last().expect("a line")).expect("JSON");
        let text = |k: &str| line.get(k).and_then(Json::as_str).unwrap_or(k).to_string();
        assert_eq!(text("verdict"), "refused");
        let bits = line.get("vector_bits");
        assert!(matches!(bits, Some(Json::Int(128 | 256 | 512))), "{bits:?}");
        assert!(matches!(line.get("cpu"), Some(Json::Str(_))));
        assert_eq!(text("refused"), "jam times 7 4: the function has 2 loops");
        assert_eq!(
            (text("by"), text("try")),
            ("a \"model\"".into(), "jam times 7 4\n".into())
        );
        assert_eq!(text("program_sha256").len(), 64);
        assert!(line.get("speedup").is_none());
    }
    // A file that cannot be written is no silent loss.
    let args = ["--record", "/nowhere/tries", PROGRAM, &recipe];
    let (status, _, err) = judge(&args, None, &dir.0);
    assert_eq!(status, Some(1));
    assert!(err.starts_with("judge: /nowhere/tries: "), "{err}");
}

/// Another Lean, and one that fails, are named as such.
#[cfg(unix)]
#[test]
fn a_lean_that_is_not_the_pinned_one_proves_nothing() {
    let dir = Folder::new("lean");
    let version = ruchy::vc::LEAN_VERSION;
    for (says, wanted) in [
        (
            "Lean (version 4.0.0, x)".to_string(),
            format!("judge: RUCHY_LEAN: Lean {version} is needed"),
        ),
        (
            format!("Lean (version {version}, x)"),
            "judge: Lean refuses Ruchy/Ir.lean of its library".to_string(),
        ),
    ] {
        let lean = dir.script("lean", &format!("echo '{says}'\ntest \"$1\" = --version"));
        let (status, out, err) = judge(&[PROGRAM, RECIPE], Some(lean.as_ref()), &dir.0);
        assert_eq!((status, out.as_str()), (Some(1), ""), "{err}");
        assert!(err.starts_with(&wanted), "{err}");
    }
}

/// A Lean that says nothing, as with too little memory, is no answer to keep.
#[cfg(unix)]
#[test]
fn no_answer_is_not_kept() {
    let dir = Folder::new("silent");
    let version = ruchy::vc::LEAN_VERSION;
    let judged = |says: &str| {
        let ask = format!(
            "case $1 in --version) echo 'Lean (version {version}, x)';; -o) :;; *) {says};; esac"
        );
        let lean = dir.script("lean", &ask);
        let args = ["--no-timing", PROGRAM, RECIPE];
        judge(&args, Some(lean.as_ref()), &dir.0)
    };
    let (status, out, err) = judged("exit 1");
    let wanted = "refused: Lean did not finish\n";
    assert_eq!((status, out.as_str()), (Some(1), wanted), "{err}");
    let (status, out, err) = judged("echo \"'same' does not depend on any axioms\"");
    assert_eq!(status, Some(0), "{out}{err}");
    assert!(out.starts_with("proven by Lean "), "{out}");
}

/// The whole way: proven, timed, written down; and once more from what the
/// first time has kept.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn a_recipe_is_proven_and_timed() {
    let lean = std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN names a Lean binary");
    let dir = Folder::new("proven");
    let tries = dir.0.join("tries.jsonl").display().to_string();
    let wanted = format!(
        "proven by Lean {} to give the same for every input (",
        ruchy::vc::LEAN_VERSION
    );
    let args = ["--record", &tries, PROGRAM, RECIPE];
    let (status, out, err) = judge(&args, Some(&lean), &dir.0);
    assert_eq!((status, err.as_str()), (Some(0), ""), "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert!(lines[0].starts_with(&wanted), "{out}");
    // How fast it is on a busy machine is no matter for a test.
    let words = ["faster: ", "slower: ", "same speed: ", "inconclusive: "];
    assert!(words.iter().any(|w| lines[1].starts_with(w)), "{out}");
    let line = std::fs::read_to_string(&tries).expect("tries");
    let line = ruchy::json::read(line.trim_end()).expect("JSON");
    for key in ["speedup", "low", "high", "plain_seconds"] {
        assert!(
            matches!(line.get(key), Some(&Json::Float(x)) if x > 0.0),
            "{key}"
        );
    }
    let args = ["--no-timing", PROGRAM, RECIPE];
    let (status, out, _) = judge(&args, Some(&lean), &dir.0);
    assert_eq!((status, out.lines().count()), (Some(0), 1), "{out}");
    assert!(out.starts_with(&wanted), "{out}");
    let kept = std::fs::read_dir(&dir.0).expect("a folder").count();
    // The library, the two proofs with it in the name, and the tries.
    assert!(kept >= 3, "{kept} files kept");
    // The same folder by a name that holds from here only: Lean finds the
    // library in it all the same.
    let up = Path::new(env!("CARGO_MANIFEST_DIR")).components().count() - 1;
    let below = dir.0.strip_prefix("/").expect("a path from the root");
    let near = Path::new(&"../".repeat(up)).join(below);
    let recipe = dir.write("four.recipe", "jam times 0 4\n");
    let args = ["--no-timing", PROGRAM, &recipe];
    let (status, out, err) = judge(&args, Some(&lean), &near);
    assert_eq!(status, Some(0), "{out}{err}");
    let now = std::fs::read_dir(&dir.0).expect("a folder").count();
    assert_eq!(now, kept + 2, "the recipe and its proof are new");
}

/// No rewrite can make this faster yet, and the search says why.
#[test]
fn a_search_tells_which_rewrites_are_refused() {
    let dir = Folder::new("told");
    let file = dir.write(
        "outer.ruchy",
        "\
def f (u : Vec f64 k) (o : Vec f64 n) : Vec f64 n requires u.len * 64 <= o.len :=
  let mut y := o
  for i in 0..u.len do
    for j in 0..64 do
      y[i * 64 + j] := u[i] * 0.5
  y
def main : f64 :=
  let ⟨k, u⟩ := zeros 512
  let ⟨n, z⟩ := zeros 32768
  let mut all := 0.0
  for t in 0..3000 do
    let y := f u z
    all := all + y[t]
  all
",
    );
    let found = dir.0.join("found").display().to_string();
    let tries = dir.0.join("tries.jsonl").display().to_string();
    let args = ["--search", "--record", &tries, &file, &found];
    let (status, out, err) = judge(&args, None, &dir.0);
    assert_eq!(
        (status, out.as_str()),
        (Some(1), "no recipe makes it faster\n"),
        "{err}"
    );
    for turns in [2, 4, 8, 16] {
        let wanted = format!("jam f 0 {turns}: refused\n");
        assert!(err.contains(&wanted), "{err}");
    }
    let lines = std::fs::read_to_string(&tries).expect("tries");
    assert_eq!(lines.lines().count(), 4, "{lines}");
    assert!(
        lines.contains("a turn uses what an earlier turn wrote"),
        "{lines}"
    );
}

/// A chain of steps for each place: several places at once keep more of the
/// processor busy, many times over.
const CHAINS: &str = "\
def f (x : Vec f64 n) (o : Vec f64 n) : Vec f64 n :=
  let mut y := o
  for i in 0..o.len do
    let mut s := 0.0
    for j in 0..300 do
      s := s * x[i] + 0.5
    y[i] := s
  y
def main : f64 :=
  let ⟨n, z⟩ := zeros 64
  let mut a := z
  for t in 0..1000 do
    a := f a z
  sum a
";

/// What is much faster is found, written down and faster again.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn a_faster_version_is_found() {
    let lean = std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN names a Lean binary");
    let dir = Folder::new("faster");
    let (file, found) = (dir.write("chains.ruchy", CHAINS), dir.0.join("found"));
    let found = found.display().to_string();
    let (status, out, err) = judge(&["--search", &file, &found], Some(&lean), &dir.0);
    assert_eq!(status, Some(0), "{out}{err}");
    let recipe = std::fs::read_to_string(&found).expect("a recipe");
    assert!(recipe.starts_with("jam f 0 "), "{recipe}");
    let (status, out, _) = judge(&[&file, &found], Some(&lean), &dir.0);
    assert_eq!(status, Some(0), "{out}");
    assert!(out.contains("\nfaster: "), "{out}");
}

/// The Rust of a version: the check of `requires` comes first and spares
/// those of the places after it. The try goes into the record.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn the_rust_of_a_version_is_printed() {
    let lean = std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN names a Lean binary");
    let dir = Folder::new("code");
    let file = dir.write(
        "part.ruchy",
        "\
def part (x : Vec f64 k) (at : Nat) : f64 requires at + 4 <= x.len :=
  let mut s := 0.0
  for j in 0..4 do
    s := s + x[at + j]
  s
def f (x : Vec f64 k) (at : Nat) : f64 := part x at
def deep (n : Nat) (x : Vec f64 k) : f64 := if n == 0 then f x 2 else deep (n - 1) x
def main : f64 :=
  let ⟨n, z⟩ := zeros 9
  deep 3 z
",
    );
    let recipe = dir.write("recipe", "inline f part\n");
    let tries = dir.0.join("tries.jsonl").display().to_string();
    let args = ["--code", "--record", &tries, &file, &recipe];
    let (status, out, err) = judge(&args, Some(&lean), &dir.0);
    assert_eq!(status, Some(0), "{err}");
    let f = out.split("// f\n").nth(1).expect("the function");
    let f = f.split("\n}\n").next().expect("its body");
    assert!(f.contains("PROOF ob_"), "{f}");
    assert!(!f.contains("at("), "{f}");
    let line = std::fs::read_to_string(&tries).expect("a record");
    let line = ruchy::json::read(line.trim_end()).expect("JSON");
    assert_eq!(line.get("verdict").and_then(Json::as_str), Some("proven"));
    // `deep` calls itself.
    let args = ["--no-timing", &file, &recipe];
    let (_, out, _) = judge(&args, Some(&lean), &dir.0);
    let limits = "not part of the proof: how many calls can be in progress\n";
    assert!(out.contains(&format!("\n{limits}")), "{out}");
    let (_, code, _) = judge(&["--code", &file, &recipe], Some(&lean), &dir.0);
    assert!(code.starts_with(&format!("// {limits}")), "{code}");
    // It is still said when there is something to say about the times.
    let args = ["--record", &tries, &file, &recipe];
    let (_, out, _) = judge(&args, Some(&lean), &dir.0);
    let short = "the program is too short to time";
    assert!(out.ends_with(&format!("\n{short}\n{limits}")), "{out}");
    let all = std::fs::read_to_string(&tries).expect("a record");
    let last = ruchy::json::read(all.lines().last().expect("a line")).expect("JSON");
    let note = format!("{short}; {}", limits.trim_end());
    assert_eq!(last.get("note").and_then(Json::as_str), Some(&*note));
    // `f` calls itself through what `g` requires.
    let file = dir.write(
        "claim.ruchy",
        "\
def g (n : Nat) : Bool requires f n == 0 := true
def f (n : Nat) : Nat := if n == 0 then 0 else if g (n - 1) then 0 else 1
def one (x : f64) : f64 := x + 1.0
def h (x : f64) : f64 := one x
def main : f64 := h (nat_to_f64 (f 3))
",
    );
    let recipe = dir.write("claim.recipe", "inline h one\n");
    let args = ["--no-timing", &file, &recipe];
    let (_, out, err) = judge(&args, Some(&lean), &dir.0);
    assert!(out.contains(&format!("\n{limits}")), "{out}{err}");
}

/// A check that reads a secret and is not proven would tell of it when it
/// faults: no way to ask gives a verdict on such a program or its Rust.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn a_check_that_could_tell_a_secret_is_refused_each_way() {
    let lean = std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN names a Lean binary");
    let dir = Folder::new("secret");
    let file = dir.write(
        "blind.ruchy",
        "\
def blind (k : secret Int) (x : Int) : secret Int := k + x
def one (x : f64) : f64 := x + 1.0
def h (x : f64) : f64 := one x
def main : f64 := h 1.0
",
    );
    let recipe = dir.write("recipe", "inline h one\n");
    for way in [&["--no-timing"][..], &["--code"], &[]] {
        let args = [way, &[&file, &recipe]].concat();
        let (status, out, err) = judge(&args, Some(&lean), &dir.0);
        assert_ne!(status, Some(0), "{way:?}: {out}");
        assert!(err.contains("secret"), "{way:?}: {err}{out}");
        assert!(!out.contains("fn "), "{way:?}: {out}");
    }
}

/// The search tells each try, writes down what is faster, and leaves a file
/// that is there alone.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn a_recipe_is_found() {
    let lean = std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN names a Lean binary");
    let dir = Folder::new("search");
    let path = |name: &str| dir.0.join(name).display().to_string();
    let (tries, found) = (path("tries.jsonl"), path("found.recipe"));
    let args = ["--search", "--record", &tries, PROGRAM, &found];
    let (status, out, err) = judge(&args, Some(&lean), &dir.0);
    let told: Vec<&str> = err.lines().collect();
    assert_eq!(told.len(), 4, "{err}");
    assert!(told[0].starts_with("jam times 0 2: "), "{err}");
    // Whether the clock finds one faster is no matter for a test.
    let recipe = std::fs::read_to_string(&found).ok();
    assert_eq!(status, Some(if recipe.is_some() { 0 } else { 1 }), "{out}");
    let recipe = recipe.unwrap_or_else(|| {
        dir.write("found.recipe", "jam times 0 8\n");
        "jam times 0 8\n".to_string()
    });
    assert!(recipe.starts_with("jam times 0 "), "{recipe}");
    let args = ["--no-timing", PROGRAM, &found];
    let (status, out, err) = judge(&args, Some(&lean), &dir.0);
    assert_eq!(status, Some(0), "{err}");
    assert!(out.starts_with("proven by Lean "), "{out}");
    let lines = std::fs::read_to_string(&tries).expect("tries");
    assert_eq!(lines.lines().count(), 4, "{lines}");
    for line in lines.lines() {
        let line = ruchy::json::read(line).expect("JSON");
        assert_eq!(line.get("by").and_then(Json::as_str), Some("search"));
        assert_ne!(line.get("verdict").and_then(Json::as_str), Some("refused"));
    }
    let args = ["--search", PROGRAM, &found];
    let (status, _, err) = judge(&args, Some(&lean), &dir.0);
    assert_eq!(status, Some(1));
    assert_eq!(err, format!("judge: {found}: there is such a file\n"));
}

/// Nothing to find is an answer too, and so is a program too short for it.
#[test]
fn a_program_without_a_loop_in_a_loop_has_no_recipe() {
    let dir = Folder::new("nothing");
    let found = dir.0.join("found.recipe");
    let short = "def main : Nat :=\n  let mut n := 0\n  for i in 0..3 do\n    \
                 for j in 0..3 do\n      n := n + i * j\n  n\n";
    for (text, wanted) in [
        ("def main : Nat := 1\n", "no recipe makes it faster\n"),
        (
            short,
            "no recipe is found: the program is too short to time\n",
        ),
    ] {
        let program = dir.write("one.ruchy", text);
        let args = ["--search", &program, &found.display().to_string()];
        let (status, out, err) = judge(&args, None, &dir.0);
        assert_eq!((status, out.as_str(), err.as_str()), (Some(1), wanted, ""));
        assert!(!found.exists());
    }
}
