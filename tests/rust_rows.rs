//! A nest the emitter runs eight rows at a time, and vectors of indices
//! it holds in 4 bytes each, give what the interpreter gives
//! (`src/rust/jam.rs` and `src/rust/narrow.rs`).
//!
//! No program here faults where a check is proven, so all are taken as
//! proven, without Lean. The Rust is built with its debug checks: each
//! proven index and each index put into 4 bytes is then checked.

use ruchy::oblige::{all, Status};
use std::path::Path;
use std::process::Command;

/// The Rust of `src`, with every check proven or none.
fn rust(src: &str, proven: bool) -> String {
    let parsed = ruchy::parse::parse(src).unwrap_or_else(|e| panic!("{e:?}\n{src}"));
    let typed = ruchy::check::check(&parsed).unwrap_or_else(|e| panic!("{e:?}\n{src}"));
    let module = ruchy::lower::lower(&typed);
    let mut found = all(&module, &[]);
    for o in &mut found {
        o.status = Status::Proven;
    }
    if proven {
        ruchy::rust::emit_proven(&module, "t.ruchy", &found).unwrap()
    } else {
        ruchy::rust::emit(&module, "t.ruchy").unwrap()
    }
}

/// How many nests run in blocks.
fn blocks(rust: &str) -> usize {
    rust.matches(".saturating_sub(n").count()
}

/// How many vectors have 4-byte indices.
fn narrow(rust: &str) -> usize {
    rust.matches("Rc<Vec<u32>>").count()
}

/// Builds the Rust of `src` and compares what it prints and how it ends
/// with the interpreter. Gives the Rust and what was printed.
fn both(name: &str, src: &str, proven: bool) -> (String, String) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("rows-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.ruchy"), src).unwrap();
    let text = rust(src, proven);
    std::fs::write(dir.join("t.rs"), &text).unwrap();
    let flags = ["--edition", "2021", "-O", "-C", "debug-assertions=on"];
    let built = Command::new("rustc")
        .args(flags)
        .args(["-o", "t", "t.rs"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(built.status.success(), "{name}: {built:?}");
    let native = Command::new(dir.join("t")).output().unwrap();
    let spec = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .args(["run", "--engine", "vm", "t.ruchy"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let words = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let (out, want) = (words(&native.stdout), words(&spec.stdout));
    assert_eq!(out, want, "{name}: {}", words(&native.stderr));
    assert_eq!(native.status.code(), spec.status.code(), "{name}");
    (text, out)
}

/// The nest of a ridge regression, 40 rows of 16. `x` holds numbers whose
/// sum depends on the order they are added in, an infinity and a NaN.
/// Each call has another number of rows, two have rows near 2^64, and
/// `main` gives all elements of all results.
const FOLD: &str = include_str!("rows/fold.ruchy");

/// `y * 17` is `y * 16` and `y`, and `y` is another number in each row of a
/// block: the register that holds it is written in the loop around.
#[test]
fn a_product_in_a_nest_in_blocks_is_not_written_from_another_row() {
    let src = "def main : (Vec f64 ?, Vec Nat ?) :=
  let mut x := zeros 640
  for t in 0..640 do
    x[t] := nat_to_f64 (t % 7)
  let mut a := zeros 256
  let mut c := fill 256 0
  for r in 0..16 do
    let k := r % 3
    let y := k + 0
    for i in 0..16 do
      let v := x[r * 16 + i]
      for j in 0..16 do
        let p := y * 16
        let q := y * 17
        c[i * 16 + j] := p + q
        a[i * 16 + j] := a[i * 16 + j] + v * x[r * 16 + j]
  (a, c)
";
    let (text, _) = both("product", src, true);
    assert_eq!(blocks(&text), 1, "{text}");
}

#[test]
fn a_nest_in_blocks_gives_every_bit_the_interpreter_gives() {
    let (rust, out) = both("fold", FOLD, true);
    assert_eq!(blocks(&rust), 2, "{rust}");
    assert!(out.contains("NaN"), "{out}");
}

#[test]
fn a_nest_with_a_check_is_not_run_in_blocks() {
    let rust = rust(FOLD, false);
    assert_eq!(blocks(&rust), 0);
    assert!(!rust.contains("unsafe {"));
}

/// A nest over 20 rows `r`, `i` and `j`, with these three parts.
fn nest(before: &str, inner: &str, body: &str) -> String {
    format!(
        "def f (x : Vec f64 n) (rows : Nat) : f64 :=\n  \
           let mut a := zeros 1088\n  \
           let mut b := zeros 1088\n  \
           let mut s := 0.5\n  \
           let wide := 16\n  \
           for r in 0..rows do\n    \
             let t := x[r * 32]\n    \
             for i in 0..16 do\n      \
               let v := x[r * 32 + i]\n      \
               {before}\n      \
               for j in {inner} do\n        \
                 {body}\n  \
           for k in 0..1088 do\n    \
             s := s * 1.0000001 + a[k] + 3.0 * b[k]\n  \
           s\n\
         def main : f64 :=\n  \
           let mut x := zeros 640\n  \
           let mut s := 1\n  \
           for i in 0..640 do\n    \
             s := (s * 1103515245 + 12345) % 2147483648\n    \
             x[i] := nat_to_f64 (s / 65536) / 327.68 - 50.0\n  \
           let ⟨n, v⟩ := x\n  \
           f v 20 + f v 7 + f v 0\n"
    )
}

const B: &str = "b[i] := b[i] + v * t";
const A: &str = "a[i * 32 + j] := a[i * 32 + j] + v * x[r * 32 + j]";

#[test]
fn nests_are_run_in_blocks_only_where_no_order_can_change() {
    // The name, the parts of the nest, and whether it is run in blocks.
    let cases = [
        ("triangle", B, "0..i + 1", A, true),
        ("square", B, "0..16", A, true),
        ("middle", B, "3..i + 14", A, true),
        ("least", B, "1..17", A, true),
        (
            "across",
            B,
            "0..16",
            "a[j * 2 + i * 40] := a[j * 2 + i * 40] + t",
            true,
        ),
        // The same element at the next turn of `i`.
        (
            "overlap",
            B,
            "0..16",
            "a[i * 15 + j] := a[i * 15 + j] + v * t",
            false,
        ),
        (
            "column",
            B,
            "0..16",
            "a[j] := a[j] + v * x[r * 32 + j]",
            false,
        ),
        // Another element read than written.
        (
            "shift",
            B,
            "0..16",
            "a[i * 32 + j] := a[i * 32 + j + 1] * 0.5 + v",
            false,
        ),
        ("early", "b[i] := b[i] + a[i * 32]", "0..16", A, false),
        // A place of its own for each row.
        (
            "by row",
            B,
            "0..16",
            "a[r * 32 + j] := a[r * 32 + j] + v",
            false,
        ),
        // A value that goes from one row to the next.
        ("carried", "s := s * 0.5 + v", "0..16", A, false),
        (
            "carried deep",
            B,
            "0..16",
            "s := s * 0.5 + v * x[r * 32 + j]",
            false,
        ),
        // Too short to be worth it, too long, or not known.
        ("short", B, "0..15", A, false),
        (
            "long",
            B,
            "0..65",
            "a[i * 65 + j] := a[i * 65 + j] * 0.5 + v",
            false,
        ),
        ("unknown", B, "0..wide", A, false),
        // Only written.
        (
            "write",
            B,
            "0..16",
            "a[i * 32 + j] := v * x[r * 32 + j]",
            false,
        ),
    ];
    let run = |&(name, before, inner, body, fits): &(&str, &str, &str, &str, bool)| {
        let src = nest(before, inner, body);
        let (rust, _) = both(&name.replace(' ', "-"), &src, true);
        assert_eq!(blocks(&rust), usize::from(fits), "{name}\n{rust}");
    };
    std::thread::scope(|s| {
        for part in cases.chunks(4) {
            s.spawn(move || part.iter().for_each(run));
        }
    });
}

#[test]
fn a_nest_that_calls_a_built_in_is_as_it_was() {
    let called = nest("b[i] := b[i] + sqrt_f64 v", "0..16", A);
    assert_eq!(blocks(&rust(&called, true)), 0);
}

/// Reads `x` through indices, made by `made` in `main` and passed on.
fn gather(made: &str, call: &str) -> String {
    format!(
        "def g (x : Vec f64 n) (at : Vec (Fin n) m) : f64 :=\n  \
           let mut s := 0.0\n  \
           for k in 0..at.len do\n    \
             s := s * 0.5 + x[at[k]]\n  \
           s\n\
         def main : f64 :=\n  \
           let mut x := zeros 9\n  \
           for i in 0..9 do\n    \
             x[i] := nat_to_f64 (i * i)\n  \
           let ⟨n, v⟩ := x\n  \
           {made}\n  \
           for k in 0..5 do\n    \
             is[k] := fin v ((k * 7) % 9)\n  \
           let ⟨m, at⟩ := is\n  \
           {call}\n"
    )
}

#[test]
fn indices_of_a_short_vector_take_4_bytes() {
    let made = "let mut is := fill 5 (fin v 8)";
    for proven in [true, false] {
        let name = if proven { "narrow" } else { "narrow-checked" };
        let (rust, _) = both(name, &gather(made, "g v at"), proven);
        assert!(narrow(&rust) >= 2, "{rust}");
        assert!(rust.contains("u64::from("), "{rust}");
        assert_eq!(rust.contains("unsafe {"), proven);
    }
    // A copy that is then changed is a vector of its own.
    let copy = "let mut old := at\n  old[0] := at[1]\n  g v at + 100.0 * g v old";
    let (rust, _) = both("narrow-copy", &gather(made, copy), true);
    assert!(narrow(&rust) >= 3, "{rust}");
}

#[test]
fn indices_keep_8_bytes_where_the_program_does_not_show_they_fit() {
    let made = "let mut is := fill 5 (fin v 8)";
    // A vector whose length is not a constant.
    let long = gather(made, "g v at").replace(
        "let mut x := zeros 9",
        "let d := 3\n  let mut x := zeros (d * 3)",
    );
    // One of two calls has such a vector.
    let mixed = gather(
        made,
        "let d := 2\n  let y := zeros (d + 1)\n  let ⟨p, w⟩ := y\n  \
         let z := fill 2 (fin w 1)\n  let ⟨q, u⟩ := z\n  g v at + g w u",
    );
    // The vector goes into a tuple, or into a function that is a value.
    let paired = gather(made, "let p := (at, 1)\n  g v p.0");
    let as_value = gather(made, "let h := g\n  h v at");
    let cases = [
        ("long", long),
        ("mixed", mixed),
        ("paired", paired),
        ("as-value", as_value),
    ];
    std::thread::scope(|s| {
        for (name, src) in &cases {
            s.spawn(move || {
                let (rust, _) = both(&format!("wide-{name}"), src, true);
                assert_eq!(narrow(&rust), 0, "{name}\n{rust}");
            });
        }
    });
}

/// The fault of `fin` comes at the same turn with 4-byte indices.
#[test]
fn an_index_out_of_range_faults_before_it_is_stored() {
    let made = "let mut is := fill 5 (fin v 8)";
    let src = gather(made, "g v at").replace("% 9)", "% 11 + k)");
    let (rust, _) = both("narrow-fault", &src, false);
    assert!(narrow(&rust) >= 2, "{rust}");
}
