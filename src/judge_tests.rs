//! What the judge says, and that it takes no version for right or for
//! faster that is not.

use super::{load, outside, parse, run, said, timed, Args, Verdict};
use std::path::PathBuf;
use std::time::Duration;

fn args(words: &str) -> Result<Args, (String, u8)> {
    let words: Vec<String> = words.split_whitespace().map(str::to_string).collect();
    parse(&words, "HELP")
}

#[test]
fn the_arguments_are_read() {
    let a = args("p.ruchy --by gemini r.recipe --record tries.jsonl --no-timing --lean");
    let a = a.unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        (a.file.as_str(), a.recipe.as_str()),
        ("p.ruchy", "r.recipe")
    );
    assert_eq!(
        (a.by.as_str(), a.record.as_deref()),
        ("gemini", Some("tries.jsonl"))
    );
    assert!(a.lean && !a.time);
    let a = args("p.ruchy r.recipe").unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        (a.by.as_str(), a.record, a.lean, a.time),
        ("person", None, false, true)
    );
    for (words, wanted) in [
        ("p.ruchy", "HELP"),
        ("p.ruchy r.recipe more", "HELP"),
        ("p.ruchy r.recipe --fast", "unknown option `--fast`"),
        ("p.ruchy r.recipe --by", "`--by` takes a value"),
        ("p.ruchy r.recipe --record", "`--record` takes a value"),
    ] {
        let said = args(words).err();
        assert_eq!(said, Some((wanted.to_string(), 2)), "{words}");
    }
}

/// The bounds hold the true median 19 times in 20, as the tables of the
/// sign test have it.
#[test]
fn the_bounds_are_those_of_the_sign_test() {
    let wanted = [
        (6, 0),
        (7, 0),
        (8, 0),
        (9, 1),
        (12, 2),
        (15, 3),
        (20, 5),
        (25, 7),
    ];
    for (n, k) in wanted {
        assert_eq!(outside(n), k, "{n} pairs");
        let mut term = 0.5_f64.powi(n as i32);
        let mut below = 0.0;
        for j in 0..=k {
            below += term;
            term *= (n - j) as f64 / (j + 1) as f64;
        }
        assert!(2.0 * below <= 0.05, "{n} pairs");
        assert!(2.0 * (below + term) > 0.05, "{n} pairs could be nearer");
    }
}

#[test]
fn a_word_needs_the_whole_interval() {
    let word = |ratio| {
        let v = Verdict {
            ratio,
            ..Verdict::default()
        };
        v.word()
    };
    assert_eq!(word(None), "proven");
    assert_eq!(word(Some([1.5, 1.03, 2.0])), "faster");
    assert_eq!(word(Some([1.5, 1.01, 2.0])), "inconclusive");
    assert_eq!(word(Some([0.8, 0.7, 0.97])), "slower");
    assert_eq!(word(Some([0.8, 0.7, 0.99])), "inconclusive");
    assert_eq!(word(Some([1.0, 0.99, 1.01])), "same speed");
    let refused = Verdict {
        refused: Some("no\n".to_string()),
        ratio: Some([9.0, 9.0, 9.0]),
        ..Verdict::default()
    };
    assert_eq!(
        (refused.word(), said(&refused).as_str()),
        ("refused", "refused: no\n")
    );
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        Folder(crate::temp::folder(name).expect("a folder"))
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

#[test]
fn a_file_that_is_no_program_is_named() {
    let dir = Folder::new("judge-load");
    let error = |path: &str| load(path).err().expect("no program");
    let none = dir.0.join("none.ruchy").display().to_string();
    assert!(error(&none).starts_with(&format!("{none}: ")));
    for text in ["def main : Nat := (\n", "def main : Nat := 1.5\n"] {
        let path = dir.write("wrong.ruchy", text);
        assert!(
            error(&path).starts_with(&format!("{path}:1:")),
            "{}",
            error(&path)
        );
    }
}

/// A sum over `TURNS` numbers, times `FACTOR`.
const SUMS: &str = "\
def f (n : Nat) : Nat :=
  let mut s := 0
  for i in 0..n do
    s := (s * 31 + i) % 1000003
  s
def main : Nat := f TURNS * FACTOR
";

fn sums(dir: &Folder, turns: u64, factor: u64) -> super::Program {
    let text = SUMS
        .replace("TURNS", &turns.to_string())
        .replace("FACTOR", &factor.to_string());
    load(&dir.write(&format!("sums-{turns}-{factor}.ruchy"), &text)).expect("a program")
}

/// Were the proof ever wrong, the outputs would still have to be the same.
#[test]
fn two_programs_that_differ_are_not_timed() {
    let dir = Folder::new("judge-differ");
    let (a, b) = (sums(&dir, 1000, 1), sums(&dir, 1000, 2));
    let mut v = Verdict::default();
    let e = timed(&dir.0, &a, &b, "sums.ruchy", &mut v).expect_err("they differ");
    assert!(
        e.starts_with("the two programs differ, which the proof excludes"),
        "{e}"
    );
    assert!(v.ratio.is_none());
}

#[test]
fn a_short_program_gets_no_time() {
    let dir = Folder::new("judge-short");
    let a = sums(&dir, 10, 1);
    let mut v = Verdict::default();
    timed(&dir.0, &a, &a, "sums.ruchy", &mut v).expect("timed");
    assert_eq!((v.word(), v.ratio), ("proven", None));
    assert!(
        said(&v).ends_with("the program is too short to time\n"),
        "{}",
        said(&v)
    );
}

#[cfg(unix)]
#[test]
fn a_program_that_fails_or_does_not_end_is_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Folder::new("judge-run");
    let script = |text: &str| {
        let path = PathBuf::from(dir.write("program", &format!("#!/bin/sh\n{text}\n")));
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&path, mode).expect("a mode");
        path
    };
    let limit = Duration::from_secs(20);
    assert_eq!(run(&script("echo 7"), limit).expect("runs").0, "7\n");
    let e = run(&script("exit 3"), limit).expect_err("a fault");
    assert_eq!(e, "the program stopped with a fault");
    let e = run(&script("exec sleep 30"), Duration::from_millis(100)).expect_err("too long");
    assert_eq!(e, "the program took more than 100ms");
    let none = dir.0.join("none");
    assert!(run(&none, limit)
        .expect_err("none")
        .starts_with(&none.display().to_string()));
}
