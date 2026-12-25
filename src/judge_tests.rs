//! What the judge says, and that it takes no version for right or for
//! faster that is not.

use super::{load, parse, program, said, Args, Folder, Verdict};
use crate::clock::{Timing, QUICK};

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
    let names = (a.by.as_deref(), a.record.as_deref());
    assert_eq!(names, (Some("gemini"), Some("tries.jsonl")));
    assert!(a.lean && !a.time);
    let a = args("p.ruchy r.recipe").unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!((a.by, a.record), (None, None));
    assert!(a.time && !a.lean && !a.search);
    assert!(args("--search p.ruchy r.recipe").is_ok_and(|a| a.search));
    let s = args("--search --beam 6 --depth 5 --max-tries 64 p.ruchy r.recipe")
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!((s.beam, s.depth, s.max_tries), (Some(6), Some(5), Some(64)));
    for (words, wanted) in [
        ("p.ruchy", "HELP"),
        ("p.ruchy r.recipe more", "HELP"),
        ("p.ruchy r.recipe --fast", "unknown option `--fast`"),
        (
            "--search --no-timing p.ruchy r.recipe",
            "`--search` proves and times every version",
        ),
        (
            "--beam 4 p.ruchy r.recipe",
            "`--beam`, `--depth` and `--max-tries` require `--search`",
        ),
        (
            "--search --beam 0 p.ruchy r.recipe",
            "`--beam` needs a positive integer",
        ),
        ("p.ruchy r.recipe --by", "`--by` takes a value"),
        ("p.ruchy r.recipe --record", "`--record` takes a value"),
    ] {
        let said = args(words).err();
        assert_eq!(said, Some((wanted.to_string(), 2)), "{words}");
    }
}

#[test]
fn a_word_needs_the_whole_interval() {
    let timing = |[ratio, low, high]: [f64; 3]| Timing {
        ratio,
        low,
        high,
        pairs: 9,
        before: 0.02,
    };
    let word = |ratio: Option<[f64; 3]>| {
        let v = Verdict {
            timing: ratio.map(timing),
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
        timing: Some(timing([9.0, 9.0, 9.0])),
        ..Verdict::default()
    };
    assert_eq!(
        (refused.word(), said(&refused).as_str()),
        ("refused", "refused: no\n")
    );
}

fn write(dir: &Folder, name: &str, text: &str) -> String {
    let path = dir.0.join(name);
    std::fs::write(&path, text).expect("written");
    path.display().to_string()
}

#[test]
fn a_file_that_is_no_program_is_named() {
    let dir = Folder::new().expect("a folder");
    let error = |path: &str| load(path).err().expect("no program");
    let none = dir.0.join("none.ruchy").display().to_string();
    assert!(error(&none).starts_with(&format!("{none}: ")));
    for text in ["def main : Nat := (\n", "def main : Nat := 1.5\n"] {
        let path = write(&dir, "wrong.ruchy", text);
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
    load(&write(dir, &format!("sums-{turns}-{factor}.ruchy"), &text)).expect("a program")
}

/// Were the proof ever wrong, the outputs would still have to be the same.
#[test]
fn two_programs_that_differ_are_not_timed() {
    let dir = Folder::new().expect("a folder");
    let exe = |turns: u64, factor: u64| {
        let p = sums(&dir, turns, factor);
        program(&dir.0, &format!("p{turns}-{factor}"), &p, "sums.ruchy").expect("built")
    };
    let mut v = Verdict::default();
    let e = v.time(&exe(1000, 1), &exe(1000, 2), QUICK);
    let e = e.expect_err("they differ");
    assert!(
        e.starts_with("the two programs differ, which the proof excludes"),
        "{e}"
    );
    assert!(v.timing.is_none() && v.note.is_none());
    // The same, but over before a clock can say anything.
    v.time(&exe(10, 1), &exe(10, 1), QUICK).expect("timed");
    assert_eq!((v.word(), v.timing), ("proven", None));
    let text = said(&v);
    assert!(
        text.ends_with("the program is too short to time\n"),
        "{text}"
    );
    // And one with a time.
    let (once, twice) = (exe(30_000_000, 1), exe(60_000_000, 1));
    assert!(v.time(&once, &twice, QUICK).is_err());
    v.time(&once, &once, QUICK).expect("timed");
    let t = v.timing.expect("a time");
    assert!(
        t.low <= t.ratio && t.ratio <= t.high && t.before > 0.005,
        "{t:?}"
    );
    assert!((QUICK.fewest..=QUICK.most).contains(&t.pairs), "{t:?}");
}
