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
    use std::os::unix::fs::PermissionsExt;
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
        let script = format!("#!/bin/sh\necho '{says}'\ntest \"$1\" = --version\n");
        let lean = dir.write("lean", &script);
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&lean, mode).expect("a mode");
        let (status, out, err) = judge(&[PROGRAM, RECIPE], Some(lean.as_ref()), &dir.0);
        assert_eq!((status, out.as_str()), (Some(1), ""), "{err}");
        assert!(err.starts_with(&wanted), "{err}");
    }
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
}

/// The search finds the example's recipe or a better one, writes it down,
/// and leaves a file that is there alone.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn a_recipe_is_found() {
    let lean = std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN names a Lean binary");
    let dir = Folder::new("search");
    let path = |name: &str| dir.0.join(name).display().to_string();
    let (tries, found) = (path("tries.jsonl"), path("found.recipe"));
    let args = ["--search", "--record", &tries, PROGRAM, &found];
    let (status, out, err) = judge(&args, Some(&lean), &dir.0);
    assert_eq!(status, Some(0), "{out}{err}");
    let told: Vec<&str> = err.lines().collect();
    assert_eq!(told.len(), 4, "{err}");
    assert!(told[0].starts_with("jam times 0 2: "), "{err}");
    let recipe = std::fs::read_to_string(&found).expect("a recipe");
    assert!(recipe.starts_with("jam times 0 "), "{recipe}");
    assert!(
        out.starts_with(&format!("{recipe}proven by Lean ")),
        "{out}"
    );
    let lines = std::fs::read_to_string(&tries).expect("tries");
    assert_eq!(lines.lines().count(), 4, "{lines}");
    for line in lines.lines() {
        let line = ruchy::json::read(line).expect("JSON");
        assert_eq!(line.get("by").and_then(Json::as_str), Some("search"));
        assert_ne!(line.get("verdict").and_then(Json::as_str), Some("refused"));
    }
    let (status, _, err) = judge(&args, Some(&lean), &dir.0);
    assert_eq!(status, Some(1));
    assert_eq!(err, format!("judge: {found}: there is such a file\n"));
}

/// Nothing to find is an answer too.
#[test]
fn a_program_without_a_loop_in_a_loop_has_no_recipe() {
    let dir = Folder::new("nothing");
    let program = dir.write("one.ruchy", "def main : Nat := 1\n");
    let found = dir.0.join("found.recipe");
    let args = ["--search", &program, &found.display().to_string()];
    let (status, out, err) = judge(&args, None, &dir.0);
    assert_eq!(
        (status, out.as_str(), err.as_str()),
        (Some(1), "no recipe makes it faster\n", "")
    );
    assert!(!found.exists());
}
