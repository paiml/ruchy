//! The built-ins that call an aprender crate give the same in transpiled
//! Rust, which has the kernels of `src/rust/kernels` instead of the crates.
//! The unit tests there compare each kernel with the interpreter on many
//! inputs; here whole programs are built and run.

use std::path::Path;
use std::process::Command;

/// How a program ended, and what it printed.
#[derive(Debug, PartialEq)]
struct End {
    code: Option<i32>,
    out: String,
    err: String,
}

fn end(command: &mut Command) -> End {
    let done = command.output().unwrap();
    let words = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    End {
        code: done.status.code(),
        out: words(&done.stdout),
        err: words(&done.stderr),
    }
}

/// How `src` ends in the interpreter and as Rust, which is built with its
/// overflow checks.
fn both(name: &str, src: &str) -> [End; 2] {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("aprender-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.ruchy"), src).unwrap();
    let parsed = ruchy::parse::parse(src).unwrap_or_else(|e| panic!("{e:?}\n{src}"));
    let typed = ruchy::check::check(&parsed).unwrap_or_else(|e| panic!("{e:?}\n{src}"));
    let module = ruchy::lower::lower(&typed);
    let text = ruchy::rust::emit(&module, "t.ruchy").unwrap();
    std::fs::write(dir.join("t.rs"), text).unwrap();
    let flags = ["--edition", "2021", "-O", "-C", "debug-assertions=on"];
    let mut rustc = Command::new("rustc");
    let built = end(rustc
        .args(flags)
        .args(["-o", "t", "t.rs"])
        .current_dir(&dir));
    assert_eq!(built.code, Some(0), "{name}: {}", built.err);
    let mut ruchy = Command::new(env!("CARGO_BIN_EXE_ruchy"));
    ruchy.args(["run", "--engine", "vm", "t.ruchy"]);
    [
        end(ruchy.current_dir(&dir)),
        end(&mut Command::new(dir.join("t"))),
    ]
}

/// Fails with the first place where the two printed something else.
fn same(name: &str, src: &str) -> String {
    let [spec, native] = both(name, src);
    assert_eq!(spec.code, Some(0), "{name}: {}", spec.err);
    let (a, b) = (spec.out.as_bytes(), native.out.as_bytes());
    if let Some(at) = (0..a.len().max(b.len())).find(|i| a.get(*i) != b.get(*i)) {
        let near = |x: &[u8]| {
            let part = &x[at.saturating_sub(150).min(x.len())..(at + 60).min(x.len())];
            String::from_utf8_lossy(part).into_owned()
        };
        panic!(
            "{name}, at {at}\ninterpreter {}\nRust        {}\n{}",
            near(a),
            near(b),
            native.err
        );
    }
    assert_eq!(native.code, Some(0), "{name}: {}", native.err);
    spec.out
}

/// The program that gives the result of each of `cases`, a type and an
/// expression; eight to a tuple.
fn program(cases: &[(&str, &str)]) -> String {
    let mut src = include_str!("../aprender/noise.ruchy").to_string();
    for (i, (ty, call)) in cases.iter().enumerate() {
        src += &format!("def case{i} : {ty} := {call}\n");
    }
    let tuple = |parts: Vec<String>| format!("({})", parts.join(", "));
    let (mut types, mut parts) = (Vec::new(), Vec::new());
    for (g, group) in cases.chunks(8).enumerate() {
        let ty = tuple(group.iter().map(|(ty, _)| ty.to_string()).collect());
        let all = tuple(
            (0..group.len())
                .map(|i| format!("case{}", 8 * g + i))
                .collect(),
        );
        src += &format!("def part{g} : {ty} := {all}\n");
        types.push(ty);
        parts.push(format!("part{g}"));
    }
    src + &format!("def main : {} := {}\n", tuple(types), tuple(parts))
}

/// How often `word` is in the Rust of `src`.
fn count(src: &str, word: &str) -> usize {
    let typed = ruchy::check::check(&ruchy::parse::parse(src).unwrap()).unwrap();
    let text = ruchy::rust::emit(&ruchy::lower::lower(&typed), "t.ruchy").unwrap();
    text.matches(word).count()
}

/// Four of the results in the file are asked what they are where they are
/// made; the other two are also used in other ways and are values.
#[test]
fn a_result_that_is_only_looked_into_is_no_value_of_its_type() {
    let src = include_str!("../aprender/results.ruchy");
    let out = same("results", src);
    assert!(out.contains("Err NotSquare") && out.contains("(2.0, [2.0, 0.0, 1.0, 2.0])"));
    assert_eq!(count(src, ".is_err();") + count(src, ".is_ok();"), 4);
}

#[test]
fn a_vector_made_at_each_turn_has_none_of_the_turn_before() {
    let src = include_str!("../aprender/again.ruchy");
    assert_eq!(same("again", src), "(520.0, 0.0, 12.0)\n");
    assert_eq!(count(src, "_again(&mut r"), 5);
    // One made before the loop is made once, and one in no loop.
    let once = "def main : f64 :=\n  let mut a := zeros 2\n  for i in 0..2 do\n    \
                a[i] := a[i] + 1.0\n  a[0] + a[1]\n";
    assert_eq!(count(once, "_again("), 0);
}

/// The two examples of each built-in, but for those that do not compile.
#[test]
fn the_examples_of_the_prelude() {
    let split = |src: &'static str| {
        let (ty, call) = src.strip_prefix("def main : ")?.split_once(" := ")?;
        Some((ty, call))
    };
    let mut cases = Vec::new();
    for e in ruchy::prelude::APRENDER {
        cases.push(split(e.call.0).unwrap_or_else(|| panic!("{}", e.name)));
        if !e.breaks.1.starts_with("refused:") {
            cases.push(split(e.breaks.0).unwrap_or_else(|| panic!("{}", e.name)));
        }
    }
    assert!(cases.len() > 80, "{}", cases.len());
    same("examples", &program(&cases));
}

/// Numbers whose sums are rounded, no elements, sizes past 32 bits, and
/// floats that are no numbers.
#[test]
fn hard_inputs() {
    let cases: Vec<(&str, &str)> = include_str!("../aprender/hard.txt")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.split_once(" := ").unwrap_or_else(|| panic!("{line}")))
        .collect();
    assert!(cases.len() > 60, "{}", cases.len());
    let out = same("hard", &program(&cases));
    // Not all of them are errors.
    assert!(out.matches("Err").count() < cases.len() / 2, "{out}");
}

/// A result past any memory is a fault, not an abort.
#[test]
fn no_memory() {
    let far = 4_294_967_295u64;
    let src = program(&[(
        "Result (Vec Nat ?, Vec f32 ?) TensorError",
        &format!("matmul [{far}, 0] [] [0, {far}] []"),
    )]);
    let [spec, native] = both("memory", &src);
    assert_eq!((spec.code, &*spec.out), (Some(3), ""), "{}", spec.err);
    assert!(spec.err.contains("too large"), "{}", spec.err);
    assert_eq!((native.code, &*native.out), (Some(3), ""), "{}", native.err);
    assert!(native.err.contains("too large"), "{}", native.err);
}
