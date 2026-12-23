//! A loop the emitter runs over strips of its vectors gives what the
//! interpreter gives, also where a strip is missing (`src/rust/strips.rs`).

#[path = "common/emitted.rs"]
mod emitted;
use emitted::{both, rust};

/// The strips the Rust takes: `strips::<_, 4>(h1, r2, r3)` is `4 h1`.
fn strips(rust: &str) -> Vec<String> {
    let calls = rust.split("strips::<_, ").skip(1);
    let one = |call: &str| {
        let (size, rest) = call.split_once(">(").unwrap();
        format!("{size} {}", rest.split_once(',').unwrap().0)
    };
    calls.map(one).collect()
}

/// Strips of 4 elements of `x` and of 3 of `y`, with `x` read in another way
/// too, and a dot for each turn.
const FOR: &str = "\
def f (x : Vec f64 n) (y : Vec Nat m) (lo : Nat) (hi : Nat) : Result f64 IoError :=
  let mut s := 0.5
  for h in lo..hi do
    let a := x[h * 4] + x[4 * h + 3] * x[1 + h * 4 + 1]
    let b := if a > 90.0 then y[h * 3 + 2] else y[h * 3]
    s := s * 0.25 + a + nat_to_f64 (b * h) + x[h] + nat_to_f64 (print \".\")?
  Ok s

def main : Result f64 IoError :=
  let mut v := zeros 13
  for i in 0..13 do
    v[i] := nat_to_f64 (i * i)
  let mut w := fill 9 0
  for i in 0..9 do
    w[i] := i * 7 + 1
  let ⟨n, x⟩ := v
  let ⟨m, y⟩ := w
";

/// Strips of 2 elements. The loop ends by its count or as `s` is too large.
const WHILE: &str = "\
def g (x : Vec Nat n) (lo : Nat) (hi : Nat) (top : Nat) : Result Nat IoError :=
  let mut s := 0
  let mut h := lo
  while h < hi && s < top do
    s := s + x[h * 2] * 3 + x[h * 2 + 1] + (print \".\")?
    h := h + 1
  Ok (s * 100 + h)

def main : Result Nat IoError :=
  let mut v := fill 9 0
  for i in 0..9 do
    v[i] := i + 1
  let ⟨n, x⟩ := v
";

/// `both`, with how many dots were printed and the last line.
fn ran(name: &str, src: &str, proven: bool) -> (Vec<String>, usize, String) {
    let (rust, out) = both(&format!("strips-{name}"), src, proven);
    let dots = out.lines().filter(|l| *l == ".").count();
    let last = out.lines().last().unwrap_or_default().to_string();
    (strips(&rust), dots, last)
}

#[test]
fn strips_give_what_the_interpreter_gives() {
    let four = "  let a := (f x y 0 3)?\n  let b := (f x y 1 3)?\n  let c := (f x y 3 3)?\n  \
                Ok (a + b * 8.0 + c * 64.0 + (f x y 7 2)?)\n";
    let five = "  let a := (g x 0 4 999)?\n  let b := (g x 1 4 999)?\n  let c := (g x 0 4 6)?\n  \
                Ok (a + b + c + (g x 4 4 9)? + (g x 6 4 9)? + (g x 0 4 0)?)\n";
    std::thread::scope(|s| {
        for proven in [false, true] {
            s.spawn(move || {
                let name = format!("for-{proven}");
                let (taken, dots, _) = ran(&name, &format!("{FOR}{four}"), proven);
                assert_eq!((taken, dots), (vec!["4 h0".into(), "3 h1".into()], 5));
            });
            s.spawn(move || {
                let name = format!("while-{proven}");
                let (taken, dots, _) = ran(&name, &format!("{WHILE}{five}"), proven);
                // 4, 3 and 1 turns, and none in the last three calls.
                assert_eq!((taken, dots), (vec!["2 h0".into()], 8));
            });
        }
    });
}

#[test]
fn a_missing_strip_faults_at_the_turn_it_always_did() {
    std::thread::scope(|s| {
        for (name, src, call, dots) in [
            // Three strips of `x` fit, or two of `y`, and part of one more.
            ("past", FOR, "f x y 0 4", 3),
            // The turns come to an end that is far away, or they start there,
            // where `h * 4` overflows.
            ("far", FOR, "f x y 1 18446744073709551615", 2),
            (
                "start",
                FOR,
                "f x y 9223372036854775808 9223372036854775809",
                0,
            ),
            ("while-past", WHILE, "g x 0 5 999", 4),
            ("while-far", WHILE, "g x 1 9223372036854775809 999", 3),
        ] {
            s.spawn(move || {
                let (taken, seen, last) = ran(name, &format!("{src}  {call}\n"), false);
                assert_eq!(seen, dots, "{name}");
                assert_eq!(last, if dots == 0 { "" } else { "." }, "{name}");
                assert!(!taken.is_empty(), "{name}");
            });
        }
    });
}

/// `body` in a loop with `head`, in a function that gets `x`, `d` and `hi`.
fn looped(head: &str, body: &[&str]) -> String {
    let body: Vec<String> = body.iter().map(|line| format!("    {line}\n")).collect();
    format!(
        "def f (x : Vec Nat n) (d : Nat) (hi : Nat) : Nat :=\n  let mut s := 0\n  \
           let mut h := 0\n  let mut m := hi\n  let mut z := x\n  \
           {head}\n{}  s + h + m + z[0]\n\n\
         def main : Nat :=\n  let ⟨n, x⟩ := fill 40 1\n  f x 4 5\n",
        body.concat()
    )
}

#[test]
fn only_loops_known_to_go_over_strips_take_them() {
    let two = "s := s + x[h * 4] + x[h * 4 + 1]";
    let (each, turn, step) = ("for h in 0..hi do", "while h < hi do", "h := h + 1");
    let taken = |head: &str, body: &[&str]| strips(&rust(&looped(head, body), false));
    for (head, body) in [
        (each, vec![two]),
        (turn, vec![two, step]),
        (turn, vec![two, "h := 1 + h"]),
        ("while h < hi && s < 9 && m > 0 do", vec![two, step]),
        (
            each,
            vec![
                "if s < 9 then",
                "  s := s + x[h * 4]",
                "s := s + x[h * 4 + 3]",
            ],
        ),
        (
            each,
            vec!["let r := 4 * h", "s := s + x[r + 2] + x[1 + r + 2]"],
        ),
    ] {
        assert_eq!(taken(head, &body), ["4 h0"], "{head} {body:?}");
    }
    for (head, body) in [
        // One place, or only one that is in the strip `h`.
        (each, vec!["s := s + x[h * 4] + x[h * 4]"]),
        (each, vec!["s := s + x[h * 4] + x[h * 4 + 4]"]),
        (each, vec!["s := s + x[h * 4] + x[h * 3 + 1]"]),
        // A size that is not a number of the program, or a long one.
        (each, vec!["s := s + x[h * d] + x[h * d + 1]"]),
        (each, vec!["s := s + x[h * 65] + x[h * 65 + 1]"]),
        // The vector is written.
        (each, vec!["z[h * 4] := z[h * 4 + 1] + z[h * 4 + 2]"]),
        // A loop in the loop.
        (
            each,
            vec!["for i in 0..2 do", "  s := s + x[h * 4 + 1] + x[h * 4]"],
        ),
        // `h` is not the number of the turn, or not known to be.
        (turn, vec![two, "h := h + 2"]),
        (turn, vec![two, "h := h + d"]),
        (turn, vec![two, "if s > 2 then", "  h := h + 1"]),
        (turn, vec![two, step, step]),
        (turn, vec![step, two]),
        // The end moves, or the loop goes on when `h < hi` is false.
        ("while h < m do", vec![two, step, "m := m - 1"]),
        ("while h <= hi do", vec![two, step]),
        ("while s < 9 && h < hi do", vec![two, step]),
        ("while h < hi || s < 9 do", vec![two, step]),
    ] {
        assert!(taken(head, &body).is_empty(), "{head} {body:?}");
    }
}
