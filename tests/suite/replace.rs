//! `ruchy replace` run as a person runs it, and the functions of Ruchy
//! itself that it wrote.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Ran {
    status: Option<i32>,
    out: String,
    err: String,
}

fn ruchy(args: &[&str]) -> Ran {
    let done = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .args(args)
        .output()
        .expect("run ruchy");
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    Ran {
        status: done.status.code(),
        out: text(&done.stdout),
        err: text(&done.stderr),
    }
}

/// A folder with `a.ruchy` and `a.rs`.
struct Pair(PathBuf);

impl Pair {
    fn new(name: &str, ruchy: &str, rust: &str) -> Pair {
        let name = format!("ruchy-{name}-{}", std::process::id());
        let pair = Pair(std::env::temp_dir().join(name));
        let _ = std::fs::remove_dir_all(&pair.0);
        std::fs::create_dir(&pair.0).expect("a folder");
        std::fs::write(pair.0.join("a.ruchy"), ruchy).expect("write");
        std::fs::write(pair.0.join("a.rs"), rust).expect("write");
        pair
    }

    fn at(&self, file: &str) -> String {
        self.0.join(file).display().to_string()
    }

    fn rust(&self) -> String {
        std::fs::read_to_string(self.0.join("a.rs")).expect("read")
    }

    fn replace(&self, name: &str, options: &[&str]) -> Ran {
        self.replace_as(name, name, options)
    }

    fn replace_as(&self, def: &str, name: &str, options: &[&str]) -> Ran {
        let def = format!("{}:{def}", self.at("a.ruchy"));
        let target = format!("{}:{name}", self.at("a.rs"));
        let mut args = vec!["replace", &def, &target];
        args.extend(options);
        ruchy(&args)
    }

    fn check(&self) -> Ran {
        ruchy(&["replace", "--check", &self.at("a.rs")])
    }
}

impl Drop for Pair {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const POWER: &str = "def power (x : f64) : f64 :=
  let y := x * x
  let z := y * y
  z * z
";

/// The same product, in the same order, through memory many times.
const SLOW_POWER: &str = "//! A module.
const N: usize = 64;

/// Documentation with `}` in it.
#[inline]
pub(crate) fn power(x: f64) -> f64 {
    let mut kept = Vec::new();
    for _ in 0..N {
        let y = std::hint::black_box(x) * x;
        kept.push(y * y);
    }
    kept[N - 1] * kept[N - 1]
}

fn other() -> usize {
    N
}
";

#[test]
fn a_slow_function_is_replaced_and_then_checked() {
    let pair = Pair::new("replace-win", POWER, SLOW_POWER);
    let shown = pair.replace("power", &["--dry-run"]);
    assert_eq!(shown.status, Some(0), "{}", shown.err);
    assert!(shown.out.contains("would become"), "{}", shown.out);
    assert_eq!(pair.rust(), SLOW_POWER, "a dry run writes nothing");

    let ran = pair.replace("power", &[]);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    assert!(ran.out.contains("faster"), "{}", ran.out);
    let want = "//! A module.
const N: usize = 64;

/// Documentation with `}` in it.
#[inline]
pub(crate) fn power(x: f64) -> f64 {
    // ruchy replace a.ruchy:power as-written
    let v1 = x * x;
    let v2 = v1 * v1;
    v2 * v2
}

fn other() -> usize {
    N
}
";
    assert_eq!(pair.rust(), want);
    let checked = pair.check();
    assert_eq!(checked.status, Some(0), "{}", checked.err);
    assert!(checked.out.contains("1 from `ruchy replace`"));

    // Another layout is the same code; another number is not.
    std::fs::write(pair.0.join("a.rs"), want.replace("v1 * v1", "v1\n * v1")).expect("write");
    assert_eq!(pair.check().status, Some(0));
    std::fs::write(pair.0.join("a.rs"), want.replace("v2 * v2", "v2 * v1")).expect("write");
    let edited = pair.check();
    assert_eq!(edited.status, Some(1));
    assert!(
        edited.err.contains("a.rs:7: the body is not"),
        "{}",
        edited.err
    );
    // Nor is code above the mark.
    let early = want.replace(
        "    // ruchy",
        "    if x > 9.0 {\n        return x;\n    }\n    // ruchy",
    );
    std::fs::write(pair.0.join("a.rs"), early).expect("write");
    let early = pair.check();
    assert_eq!(early.status, Some(1));
    let said = "a.rs:10: there is code above the mark";
    assert!(early.err.contains(said), "{}", early.err);
    // A change of the definition shows too.
    std::fs::write(pair.0.join("a.rs"), want).expect("write");
    std::fs::write(pair.0.join("a.ruchy"), POWER.replace("z * z", "z + z")).expect("write");
    assert_eq!(pair.check().status, Some(1));
}

#[test]
fn a_function_with_another_result_is_not_replaced() {
    let rust = "pub fn f(x: f64) -> f64 { if x == 7.25 { 1.0 } else { x + 0.0 } }\n";
    let pair = Pair::new("replace-other", "def f (x : f64) : f64 := x + 0.0\n", rust);
    let ran = pair.replace("f", &["--allow-tie"]);
    assert_eq!(ran.status, Some(1), "{}", ran.out);
    assert!(ran.err.contains("not the same function"), "{}", ran.err);
    assert!(ran.err.contains("7.25"), "{}", ran.err);
    assert_eq!(pair.rust(), rust);
}

#[test]
fn a_wrapped_number_is_not_a_fault() {
    let rust = "pub fn f(x: i64) -> i64 { x.wrapping_mul(3) }\n";
    let pair = Pair::new("replace-wrap", "def f (x : Int) : Int := x * 3\n", rust);
    let ran = pair.replace("f", &["--allow-tie"]);
    assert_eq!(ran.status, Some(1), "{}", ran.out);
    assert!(ran.err.contains("the new one a panic"), "{}", ran.err);
    // An original that panics on overflow when it is checked is the same.
    let pair = Pair::new(
        "replace-panic",
        "def f (x : Int) : Int := x * 3\n",
        "pub fn f(x: i64) -> i64 { x * 3 }\n",
    );
    let ran = pair.replace("f", &["--allow-tie", "--dry-run"]);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
}

#[test]
fn vectors_of_one_size_and_whole_numbers_are_compared() {
    let ruchy = "def dot (a b : Vec f64 n) : f64 :=
  let mut s := 0.0
  for i in 0..a.len do
    s := s + a[i] * b[i]
  s
def gcd (a b : Nat) : Nat :=
  let mut x := a
  let mut y := b
  while y > 0 do
    let t := x % y
    x := y
    y := t
  x
";
    let rust = "pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    let mut s = 0.0;
    for (x, y) in a.iter().zip(b) { s += x * y; }
    s
}
pub fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 { (a, b) = (b, a % b); }
    a
}
";
    let pair = Pair::new("replace-loops", ruchy, rust);
    for (name, options) in [("dot", vec![]), ("gcd", vec!["--range", "1:5000"])] {
        let ran = pair.replace(name, &options);
        assert_eq!(ran.status, Some(0), "{}", ran.err);
        assert!(ran.out.contains("the same result for"), "{}", ran.out);
        assert_eq!(ran.out.contains("inputs from 1 to 5000"), name == "gcd");
        if name == "dot" {
            // 2,000 from the interpreter, 32 of each timed length and 100,000
            // more, less what is left over when the threads share them. Each
            // counts once.
            let words = ran.out.split("the same result for ").nth(1).unwrap();
            let inputs: u32 = words.split(' ').next().unwrap().parse().unwrap();
            assert!((101_900..=102_096).contains(&inputs), "{inputs}");
        }
    }
}

/// Whole numbers smaller than a `Nat`: as numbers, in slices, and the
/// `usize` of a length or a count as the result.
#[test]
fn bytes_and_other_small_whole_numbers_are_a_nat() {
    let ruchy = "def count (xs : Vec Nat n) (c : Nat) : Nat :=
  let mut k := 0
  for i in 0..xs.len do
    if xs[i] == c then
      k := k + 1
  k
def mixed (a : Vec Nat n) (b : Vec Nat n) (c : Nat) (d : Nat) : Nat :=
  let mut s := c
  for i in 0..a.len do
    s := wrapping_add (wrapping_mul s 31) (a[i] + b[i])
  if d > 7 then wrapping_add s d else s
def size (xs : Vec Nat n) : Nat := xs.len
";
    let rust = "#[inline(never)]
pub fn count(xs: &[u8], c: u8) -> usize {
    let mut k = 0;
    for x in xs {
        if std::hint::black_box(*x) == c { k += 1; }
    }
    k
}
#[inline(never)]
pub fn mixed(a: &[u16], b: &[u32], c: usize, d: u8) -> u64 {
    let mut s = c as u64;
    for (x, y) in a.iter().zip(b) {
        s = s.wrapping_mul(31).wrapping_add(u64::from(std::hint::black_box(*x)) + u64::from(*y));
    }
    if d > 7 { s.wrapping_add(d.into()) } else { s }
}
pub fn size(xs: &[u8]) -> usize { std::hint::black_box(xs).iter().map(|_| 1).sum() }
pub fn short(xs: &[u8]) -> u8 { xs.len() as u8 }
pub fn wrong(xs: &[u8], c: u8) -> usize { xs.iter().filter(|x| **x == c && c != 255).count() }
";
    let pair = Pair::new("replace-bytes", ruchy, rust);
    for name in ["count", "mixed"] {
        let ran = pair.replace(name, &[]);
        assert_eq!(ran.status, Some(0), "{name}: {}{}", ran.err, ran.out);
        assert!(ran.out.contains("the same result for"), "{}", ran.out);
    }
    let ran = pair.replace("size", &["--allow-tie"]);
    assert_eq!(ran.status, Some(0), "{}{}", ran.err, ran.out);
    let written = pair.rust();
    assert!(written.contains("xs.len()\n"), "{written}");
    let ran = pair.check();
    assert_eq!(ran.status, Some(0), "{}", ran.err);

    let ran = pair.replace_as("size", "short", &[]);
    assert_eq!(ran.status, Some(1), "{}", ran.out);
    assert!(
        ran.err.contains("which not every `Nat` fits"),
        "{}",
        ran.err
    );
    // The mistake is only at one value of 256.
    let ran = pair.replace_as("count", "wrong", &[]);
    assert_eq!(ran.status, Some(1), "{}", ran.out);
    assert!(ran.err.contains("not the same function"), "{}", ran.err);
}

/// Which body wins depends on the machine; that it is one of those there
/// are, right and as `--check` writes it does not.
#[test]
fn proven_machine_code_is_written_only_where_it_is_faster() {
    let ruchy = "def count (text : Vec Nat n) (one : Nat) : Nat :=
  let mut found := 0
  for i in 0..text.len do
    if text[i] == one then
      found := found + 1
  found
def last (text : Vec Nat n) (one : Nat) : Nat :=
  let mut found := one
  for i in 0..text.len do
    found := text[i]
  found
";
    let rust = "#[inline(never)]
pub fn count(text: &[u8], one: u8) -> usize {
    let mut found = 0;
    for x in text {
        if std::hint::black_box(*x) == one { found += 1; }
    }
    found
}
pub fn last(text: &[u8], one: u8) -> u64 { (*text.last().unwrap_or(&one)).into() }
";
    let pair = Pair::new("replace-asm", ruchy, rust);
    let ran = pair.replace("last", &["--asm"]);
    assert_eq!(ran.status, Some(1), "{}", ran.out);
    assert!(
        ran.err.contains("no proven machine code for this"),
        "{}",
        ran.err
    );
    assert_eq!(pair.rust(), rust);

    let page = pair.at("page.html");
    let options = ["--asm", "--lengths", "64,4096", "--report", &page];
    let ran = pair.replace("count", &options);
    assert_eq!(ran.status, Some(0), "{}{}", ran.err, ran.out);
    assert!(ran.out.contains("proven in Lean: lean/asm/"), "{}", ran.out);
    let written = pair.rust();
    let kept = ran.out.contains("  kept from ");
    assert_ne!(kept, ran.out.contains("  not kept: "), "{}", ran.out);
    assert_eq!(
        kept,
        written.contains("// ruchy replace a.ruchy:count asm safe=")
    );
    assert_eq!(kept, written.contains("naked_asm!"));
    assert_eq!(usize::from(kept), written.matches("unsafe { code(").count());
    assert_ne!(
        written, rust,
        "each safe version is much faster than this one"
    );
    let page = std::fs::read_to_string(&page).expect("the page");
    assert!(
        page.contains("ruchy replace --asm --lengths 64,4096"),
        "the command"
    );
    the_page_has_what_was_said(&page, &ran.out);
    let ran = pair.check();
    assert_eq!(ran.status, Some(0), "{}", ran.err);
}

/// Of the body with `unsafe`, line by line.
fn the_page_has_what_was_said(page: &str, out: &str) {
    let from = "<h2>The body with <code>unsafe</code></h2>";
    let (_, page) = page.split_once(from).expect("its section");
    let (page, _) = page.split_once("<h2>").expect("the next");
    let kept = page.contains("<p>Kept from ");
    assert_eq!(kept, out.contains("  kept from "), "{page}{out}");
    assert_ne!(kept, page.contains("<p>Not kept: "), "{page}");
    assert_ne!(kept, page.contains("It was tried and not kept."), "{page}");
    // Its timings, if there was a last round.
    let after = |line: &&str| line.contains(" against the fastest without, ");
    let mut lines = out.lines().skip_while(|line| !after(line));
    let speeds: Vec<&str> = match lines.next() {
        Some(_) => lines
            .map_while(|l| l.ends_with('x').then(|| l.trim()))
            .collect(),
        None => vec![],
    };
    let shown = page.split_once("<pre tabindex=\"0\">").map(|(_, p)| p);
    let shown = shown.and_then(|p| p.split_once("</pre>")).map(|(p, _)| p);
    assert_eq!(shown.map_or(vec![], |p| p.lines().collect()), speeds);
    assert!(
        speeds.is_empty() || speeds.len() == 4,
        "two lengths, two ways to call"
    );
}

/// Adds the numbers of a text.
const SUM: &str = "pub fn sum(text: &[u8]) -> usize {
    let (mut all, mut one) = (0usize, 0usize);
    for c in text {
        if *c >= 48 {
            one = one.wrapping_mul(10).wrapping_add(usize::from(*c) - 48);
        } else {
            all = all.wrapping_add(one);
            one = 0;
        }
    }
    all.wrapping_add(one)
}
";

/// The numbers of a text: timed on a text with numbers, not on any bytes.
#[test]
fn a_sum_of_numbers_gets_its_machine_code_on_x86_64() {
    let ruchy = include_str!("../../lean/asm/parse.ruchy");
    let pair = Pair::new("replace-parse", ruchy, SUM);
    let ran = pair.replace_as("parse", "sum", &["--asm", "--lengths", "100,8192"]);
    if std::env::consts::ARCH != "x86_64" {
        assert_eq!(ran.status, Some(1), "{}", ran.out);
        let none = "there is no proven machine code for aarch64 that does this, only for x86-64";
        assert!(ran.err.contains(none), "{}", ran.err);
        assert_eq!(pair.rust(), SUM);
        return;
    }
    assert_eq!(ran.status, Some(0), "{}{}", ran.err, ran.out);
    assert!(ran.out.contains("376 bytes for x86-64"), "{}", ran.out);
    let kept = ran.out.contains("  kept from ");
    assert_eq!(kept, pair.rust().contains("naked_asm!"), "{}", ran.out);
    assert_ne!(pair.rust(), SUM, "each safe version is much faster");
    assert_eq!(pair.check().status, Some(0));
}

/// The same compiled for AVX2 has one `unsafe`, for the call.
#[test]
fn a_sum_of_numbers_is_compiled_for_avx2_on_x86_64() {
    let ruchy = include_str!("../../lean/asm/parse.ruchy");
    let pair = Pair::new("replace-avx2", ruchy, SUM);
    let page = pair.at("page.html");
    let options = ["--avx2", "--lengths", "100,8192", "--report", &page];
    let ran = pair.replace_as("parse", "sum", &options);
    if std::env::consts::ARCH != "x86_64" {
        assert_eq!(ran.status, Some(1), "{}", ran.out);
        assert!(ran.err.contains("has no AVX2"), "{}", ran.err);
        assert_eq!(pair.rust(), SUM);
        return;
    }
    assert_eq!(ran.status, Some(0), "{}{}", ran.err, ran.out);
    let about = "  AVX2: `";
    assert!(ran.out.contains(about), "{}", ran.out);
    let kept = ran.out.contains("  kept from ");
    assert_ne!(kept, ran.out.contains("  not kept: "), "{}", ran.out);
    let written = pair.rust();
    let marked = written.contains("// ruchy replace a.ruchy:parse avx2 safe=");
    assert_eq!(kept, marked, "{}", ran.out);
    assert_eq!(usize::from(kept), written.matches("unsafe").count());
    assert_ne!(written, SUM, "each safe version is much faster");
    let page = std::fs::read_to_string(&page).expect("the page");
    let command = "ruchy replace --avx2 --lengths 100,8192";
    assert!(page.contains(command), "the command");
    the_page_has_what_was_said(&page, &ran.out);
    assert_eq!(pair.check().status, Some(0));
}

#[test]
fn a_new_order_of_sums_is_asked_for_and_marked() {
    let ruchy = "def added (a : Vec f32 n) : f32 :=
  let mut s := fill 4 (f64_to_f32 0.0)
  let mut at := 0
  while at + 4 <= a.len do
    for k in 0..4 do
      s[k] := s[k] + a[at + k]
    at := at + 4
  let mut last := f64_to_f32 0.0
  while at < a.len do
    last := last + a[at]
    at := at + 1
  s[0] + s[2] + (s[1] + s[3]) + last
def count (a : Vec f32 n) : Nat := a.len
";
    let rust = "#[inline(never)]
pub fn added(a: &[f32]) -> f32 {
    let mut s = 0.0;
    for x in a { s += std::hint::black_box(x); }
    s
}
pub fn count(a: &[f32]) -> u64 { a.len() as u64 }
";
    let pair = Pair::new("replace-order", ruchy, rust);
    let ran = pair.replace("added", &[]);
    assert_eq!(ran.status, Some(1), "{}", ran.out);
    assert!(ran.err.contains("not the same function"), "{}", ran.err);
    let ran = pair.replace("count", &["--new-order"]);
    assert!(ran.err.contains("returns a float"), "{}", ran.err);

    let ran = pair.replace("added", &["--new-order", "--lengths", "1000"]);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    for want in [
        "every new body gives",
        "moves a result by at most",
        "1000 long, one",
    ] {
        assert!(ran.out.contains(want), "{want}: {}", ran.out);
    }
    let written = pair.rust();
    assert!(written.contains(" new-order\n"), "{written}");
    assert!(written.contains("as_chunks::<4>()"), "{written}");
    assert_eq!(pair.check().status, Some(0), "{}", pair.check().err);
}

/// The old function stops at the shorter slice, and the new one panics.
#[test]
fn a_new_order_is_no_reason_to_panic() {
    let ruchy = "def dot (a b : Vec f64 ?) : f64 :=
  let mut s := fill 4 0.0
  let mut at := 0
  while at + 4 <= a.len do
    for k in 0..4 do
      s[k] := s[k] + a[at + k] * b[at + k]
    at := at + 4
  s[0] + s[1] + (s[2] + s[3])
";
    let rust = "#[inline(never)]
pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len()) / 4 * 4;
    a[..n].iter().zip(&b[..n]).map(|(x, y)| std::hint::black_box(x * y)).sum()
}
";
    let pair = Pair::new("replace-panics", ruchy, rust);
    let ran = pair.replace("dot", &["--allow-tie", "--new-order"]);
    assert_eq!(ran.status, Some(1), "{}", ran.out);
    assert!(ran.err.contains("the original gives"), "{}", ran.err);
    assert!(ran.err.contains("the new one a panic"), "{}", ran.err);
    assert_eq!(pair.rust(), rust);
}

#[test]
fn a_function_with_target_features_keeps_them() {
    let (mine, other) = match cfg!(target_arch = "aarch64") {
        true => ("neon", "tme"),
        false => ("sse2", "tbm"),
    };
    let ruchy = "def f (a : Vec f64 n) : f64 :=
  let mut s := 0.0
  for i in 0..a.len do
    s := s + a[i]
  s
";
    let rust = |feature: &str| {
        format!(
            "#[target_feature(enable = \"{feature}\")]
pub unsafe fn f(a: &[f64]) -> f64 {{
    let mut s = 0.0;
    for x in a {{ s += std::hint::black_box(x); }}
    s
}}
"
        )
    };
    let pair = Pair::new("replace-feature", ruchy, &rust(mine));
    let ran = pair.replace("f", &["--allow-tie", "--lengths", "100"]);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    assert!(pair.rust().contains("pub unsafe fn f"), "{}", pair.rust());
    assert!(pair.rust().contains("// ruchy replace"), "{}", pair.rust());
    let pair = Pair::new("replace-feature-none", ruchy, &rust(other));
    let ran = pair.replace("f", &["--allow-tie"]);
    assert_eq!(ran.status, Some(1), "{}", ran.out);
    assert!(ran.err.contains("does not have what"), "{}", ran.err);
}

#[test]
fn every_f32_is_tried() {
    let ruchy = "def f (x : f32) : f32 := x * x\n";
    // One input of the 4,294,967,296 gives another result.
    let rust = "pub fn f(x: f32) -> f32 { if x.to_bits() == 0x4123_4567 { 0.0 } else { x * x } }\n";
    let pair = Pair::new("replace-f32", ruchy, rust);
    let ran = pair.replace("f", &["--allow-tie"]);
    assert_eq!(ran.status, Some(1), "{}", ran.out);
    assert!(ran.err.contains("10.204444"), "{}", ran.err);
}

#[test]
fn what_cannot_be_done_is_said() {
    let defs = "def f (x : f64) : f64 := x
def s (x : f64) : Str := \"a\"
def g (x : f64) : f64 := f x
def total_of (xs : Vec f64 n) : f64 :=
  let mut s := 0.0
  for i in 0..xs.len do
    s := s + xs[i]
  s
";
    let rust = "pub fn f(x: f32) -> f32 { x }
pub fn g(x: f64) -> f64 { x }
pub fn h(x: f64) -> f64 { crate::missing(x) }
";
    let pair = Pair::new("replace-refuse", defs, rust);
    let run = |def: &str, name: &str| {
        let def = format!("{}:{def}", pair.at("a.ruchy"));
        let target = format!("{}:{name}", pair.at("a.rs"));
        ruchy(&["replace", &def, &target])
    };
    for (def, name, want) in [
        ("f", "f", "the types differ: the definition is (f64) -> f64"),
        ("none", "g", "no definition `none`"),
        ("f", "none", "no function `none`"),
        ("g", "g", "cannot be written as plain Rust yet"),
        ("s", "g", "the types differ"),
        ("f", "h", "does not compile by itself"),
    ] {
        let ran = run(def, name);
        assert_eq!(ran.status, Some(1), "{def} {name}: {}", ran.out);
        assert!(ran.err.contains(want), "{def} {name}: {}", ran.err);
    }
    let none = pair.check();
    assert_eq!(none.status, Some(1));
    assert!(none.err.contains("has no function from"), "{}", none.err);
    assert_eq!(pair.rust(), rust);
    let first = "pub const fn first(xs: &[f64]) -> f64 { xs[0] }\n";
    std::fs::write(pair.at("a.rs"), first).expect("write");
    let ran = run("total_of", "first");
    assert!(ran.err.contains("can without `const`"), "{}", ran.err);
    assert_eq!(pair.rust(), first);
    assert_eq!(ruchy(&["replace", "a"]).status, Some(2));
    let missing = ruchy(&["replace", "none.ruchy:f", "none.rs:f"]);
    assert!(missing.err.contains("read none.ruchy"), "{}", missing.err);
    let help = ruchy(&["replace", "--help"]);
    assert_eq!(help.status, Some(0));
    assert!(help.out.contains("--check"), "{}", help.out);
}

#[test]
fn a_page_shows_what_was_measured() {
    let pair = Pair::new("page", POWER, SLOW_POWER);
    let page = pair.at("page.html");
    let read = || std::fs::read_to_string(&page).expect("the page");
    // The folder of the Ruchy file is in the mark, but not on the page.
    std::fs::create_dir(pair.0.join("secret-client")).expect("a folder");
    std::fs::rename(pair.at("a.ruchy"), pair.at("secret-client/a.ruchy")).expect("moved");
    let replace = |options: &[&str]| {
        let def = format!("{}:power", pair.at("secret-client/a.ruchy"));
        let target = format!("{}:power", pair.at("a.rs"));
        let mut args = vec!["replace", &def, &target];
        args.extend(options);
        let ran = ruchy(&args);
        let html = read();
        assert!(!html.contains("secret-client"), "{html}");
        ran
    };
    let ran = replace(&["--dry-run", "--report", &page]);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    assert!(ran.out.contains("The report is in "), "{}", ran.out);
    assert_eq!(pair.rust(), SLOW_POWER, "a dry run");
    let html = read();
    for part in [
        "ruchy replace --dry-run a.ruchy:power a.rs:power",
        "Faster: the function would be replaced (this was a dry run)",
        "let z := y * y",
        "Tested, not proved",
    ] {
        assert!(html.contains(part), "{part}: {html}");
    }
    // Nothing says whose machine it was.
    let folder = pair.0.display().to_string();
    assert!(!html.contains(&folder), "{html}");

    let ran = replace(&["--report", &page]);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    assert!(read().contains("Faster: the function was replaced"));

    assert!(pair
        .rust()
        .contains("// ruchy replace secret-client/a.ruchy:power "));

    // It is as fast now, and that is reported too, with every option.
    let options = "--lengths 64 --range -2:2 --use sqrt_f64 --edition 2024 --report";
    let mut options: Vec<&str> = options.split(' ').collect();
    options.push(&page);
    let ran = replace(&options);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    let html = read();
    let command = "ruchy replace --lengths 64 --range -2:2 --use sqrt_f64 --edition 2024 a.ruchy";
    assert!(html.contains(command), "{html}");
    assert!(html.contains("the function was not changed"), "{html}");
}

#[test]
fn a_page_that_cannot_be_is_said_before_the_work() {
    let pair = Pair::new("no-page", POWER, SLOW_POWER);
    let ran = pair.replace("power", &["--report", &pair.at("a.rs")]);
    assert_eq!(ran.status, Some(2));
    assert!(ran.err.contains("does not end in `.html`"), "{}", ran.err);
    let ran = pair.replace("power", &["--report", &pair.at("none/page.html")]);
    assert_eq!(ran.status, Some(1));
    assert!(ran.err.contains("there is no such folder"), "{}", ran.err);
    let page = pair.at("page.html");
    let ran = ruchy(&["replace", "--check", "--report", &page, &pair.at("a.rs")]);
    assert_eq!(ran.status, Some(2));
    assert!(ran.err.contains("measures nothing"), "{}", ran.err);
    // The timing is told even if the page is not written.
    std::fs::create_dir(&page).expect("a folder in the way");
    let ran = pair.replace("power", &["--dry-run", "--report", &page]);
    assert_eq!(ran.status, Some(1));
    assert!(
        ran.err.contains("The report was not written"),
        "{}",
        ran.err
    );
    assert!(ran.err.contains("faster"), "{}", ran.err);
    assert_eq!(pair.rust(), SLOW_POWER);
}

#[test]
fn a_broken_mark_is_an_error() {
    let ruchy = "def f (x : f64) : f64 := x\n";
    let body = |mark: &str| {
        format!("pub fn f(x: f64) -> f64 {{\n    // ruchy replace {mark}\n    x\n}}\n")
    };
    for (mark, want) in [
        ("a.ruchy:f", "names no definition and style"),
        ("a.ruchy as-written", "is not `FILE:NAME`"),
        ("a.ruchy:f sideways", "no style `sideways`"),
        ("b.ruchy:f as-written", "read "),
    ] {
        let pair = Pair::new("replace-mark", ruchy, &body(mark));
        let ran = pair.check();
        assert_eq!(ran.status, Some(1), "{mark}");
        assert!(ran.err.contains(want), "{mark}: {}", ran.err);
    }
    let pair = Pair::new("replace-mark", ruchy, &body("a.ruchy:f as-written"));
    assert_eq!(pair.check().status, Some(0), "{}", pair.check().err);
}

/// The functions of `src/det_math/by_hand.rs` as they were written by hand. The
/// interpreter calls the new ones, so it cannot be what they are held to.
mod original {
    use ruchy::det_math::{clamp_f64, exp_f64};

    pub fn tanh_f64(x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x >= 20.0 {
            return 1.0;
        }
        if x <= -20.0 {
            return -1.0;
        }
        let ax = if x < 0.0 { 0.0 - x } else { x };
        if ax < 1.0e-4 {
            return x * (1.0 - x * x * (1.0 / 3.0));
        }
        let e = exp_f64(2.0 * x);
        (e - 1.0) / (e + 1.0)
    }

    pub fn sigmoid_f64(x: f64) -> f64 {
        1.0 / (1.0 + exp_f64(0.0 - x))
    }

    pub fn lerp_f64(a: f64, b: f64, t: f64) -> f64 {
        a + (b - a) * t
    }

    pub fn smoothstep_f64(e0: f64, e1: f64, x: f64) -> f64 {
        let t = clamp_f64((x - e0) / (e1 - e0), 0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

#[test]
fn the_math_of_ruchy_is_what_its_definitions_give() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/det_math/by_hand.rs");
    let ran = ruchy(&["replace", "--check", &file.display().to_string()]);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    assert!(ran.out.contains("4 from `ruchy replace`"), "{}", ran.out);
}

#[path = "../../bench/kernels/dot.rs"]
mod kernel;

#[test]
fn the_dot_product_is_what_its_definition_gives() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("bench/kernels/dot.rs");
    let ran = ruchy(&["replace", "--check", &file.display().to_string()]);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    assert!(ran.out.contains("1 from `ruchy replace`"), "{}", ran.out);
    // Sums of small whole numbers are exact in any order.
    let a: Vec<f32> = (0..9000).map(|i| (i % 13) as f32 - 6.0).collect();
    let b: Vec<f32> = (0..9000).map(|i| (i % 7) as f32 - 3.0).collect();
    for n in (0..100).chain([4095, 4096, 4097, 8191, 8192, 8200, 9000]) {
        let want: f32 = a[..n].iter().zip(&b).map(|(x, y)| x * y).sum();
        assert_eq!(kernel::dot(&a[..n], &b[..n]), want, "{n} long");
    }
}

#[test]
fn the_gpu_kernels_are_what_their_definitions_give() {
    for (file, count) in [("dot_gpu.rs", 2), ("cases.rs", 9)] {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("bench/kernels");
        let ran = ruchy(&[
            "replace",
            "--check",
            &folder.join(file).display().to_string(),
        ]);
        assert_eq!(ran.status, Some(0), "{}", ran.err);
        let want = format!("{count} from `ruchy replace`");
        assert!(ran.out.contains(&want), "{}", ran.out);
    }
}

#[test]
fn a_kernel_is_written_and_checked() {
    let rust = "pub fn f() -> PtxKernel {\n    todo!()\n}\n\npub fn g(x: u64) -> PtxKernel {\n    todo!()\n}\n";
    let twice = "def f (a : Vec f32 n) (i : Nat) : f32 := a[i] + a[i]\n\ndef g (i : Nat) : f32 := f64_to_f32 1.0\n\ndef main : Nat := 1\n";
    let pair = Pair::new("ptx", twice, rust);
    let ran = pair.replace("f", &["--ptx", "--dry-run"]);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    assert!(ran.out.contains("PtxKernel::new(\"f\")"), "{}", ran.out);
    assert_eq!(pair.rust(), rust, "a dry run changes nothing");

    let ran = pair.replace("f", &["--ptx"]);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    assert!(ran.out.contains("It was not run"), "{}", ran.out);
    assert!(pair.rust().contains("ruchy replace a.ruchy:f ptx"));
    assert_eq!(pair.check().status, Some(0));

    // The definition changes and the kernel does not.
    std::fs::write(pair.at("a.ruchy"), twice.replace("+", "*")).expect("write");
    let ran = pair.check();
    assert_eq!(ran.status, Some(1), "{}", ran.out);
    assert!(ran.err.contains("is not what"), "{}", ran.err);

    let useless = [
        "--new-order",
        "--allow-tie",
        "--lengths 64",
        "--range 0:9",
        "--use exp_f64",
    ];
    for flag in useless {
        let flags: Vec<&str> = std::iter::once("--ptx").chain(flag.split(' ')).collect();
        let ran = pair.replace("f", &flags);
        assert_eq!(ran.status, Some(2), "{flag}: {}", ran.out);
        assert!(ran.err.contains("goes only with"), "{}", ran.err);
    }

    let ran = pair.replace("g", &["--ptx"]);
    assert_eq!(ran.status, Some(1), "{}", ran.out);
    assert!(ran.err.contains("takes nothing"), "{}", ran.err);
}

#[test]
fn the_math_of_ruchy_gives_what_it_gave() {
    use ruchy::det_math as new;
    let mut edges = vec![0.0, 5.0e-324, 1.0e-300, 0.5, 1.0, 709.0, 745.2, 1.0e300];
    edges.extend([f64::MAX, f64::INFINITY, f64::NAN, f64::EPSILON]);
    for x in [1.0e-4_f64, 20.0, 1.0] {
        edges.extend([x, x.next_up(), x.next_down()]);
    }
    let minus: Vec<f64> = edges.iter().map(|x| -x).collect();
    edges.extend(minus);
    let same = |name: &str, given: &[f64], new: f64, old: f64| {
        let ok = new.to_bits() == old.to_bits() || new.is_nan() && old.is_nan();
        assert!(ok, "{name} {given:?}: {new:?}, was {old:?}");
    };
    let one = |x: f64| {
        same("tanh", &[x], new::tanh_f64(x), original::tanh_f64(x));
        same(
            "sigmoid",
            &[x],
            new::sigmoid_f64(x),
            original::sigmoid_f64(x),
        );
    };
    let three = |a: f64, b: f64, c: f64| {
        same(
            "lerp",
            &[a, b, c],
            new::lerp_f64(a, b, c),
            original::lerp_f64(a, b, c),
        );
        let (now, was) = (
            new::smoothstep_f64(a, b, c),
            original::smoothstep_f64(a, b, c),
        );
        same("smoothstep", &[a, b, c], now, was);
    };
    for a in &edges {
        one(*a);
        for b in &edges {
            for c in &edges {
                three(*a, *b, *c);
            }
        }
    }
    let mut state = 7_u64;
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    for k in 0..200_000 {
        let mut x = || match k % 2 {
            0 => f64::from_bits(next()),
            _ => (next() >> 11) as f64 / (1_u64 << 53) as f64 * 60.0 - 30.0,
        };
        let (a, b, c) = (x(), x(), x());
        one(a);
        three(a, b, c);
    }
}

/// What an attack on the claims in THREAT_MODEL.md found, by reviewers who
/// wrote none of it.
#[test]
fn inputs_that_only_the_source_tells_of_are_tried() {
    let ruchy = "def twice (x : Nat) : Nat := x * 2

def added (xs : Vec f64 n) : f64 :=
  let mut s := 0.0
  for i in 0..xs.len do
    s := s + xs[i]
  s

def far (a : Vec f64 n) : f64 :=
  let lo : Nat := 18446744073709551610
  let hi : Nat := 18446744073709551615
  let mut s := 0.0
  for i in lo..hi do
    s := s + a[i + 6]
  s

def same (x : f64) (n : Int) : f64 := x

def minus (x : Int) : Int := x * 2

def plus (x : Nat) (y : Nat) : Nat := x + y
";
    let of = |name: &str, rust: &str, options: &[&str]| {
        let pair = Pair::new(&format!("replace-tried-{name}"), ruchy, rust);
        (pair.replace(name, options), pair.rust())
    };
    // A number in the body, and one in a constant that is a timed length.
    for (name, rust, said) in [
        (
            "twice",
            "pub fn twice(x: usize) -> usize {
    if x == 123456 { return 0; }
    std::hint::black_box(x) * 2
}
",
            "the original gives 0 and the new one 246912",
        ),
        (
            "added",
            "const LIMIT: usize = 16384;
pub fn added(xs: &[f64]) -> f64 {
    if xs.len() == LIMIT { return -1.0; }
    xs.iter().fold(0.0, |s, x| s + std::hint::black_box(*x))
}
",
            "the original gives -1.0",
        ),
    ] {
        let (ran, left) = of(name, rust, &[]);
        assert_eq!(ran.status, Some(1), "{}", ran.out);
        assert!(ran.err.contains(said), "{}", ran.err);
        assert_eq!(left, rust);
    }
    // However the number is written, however many come before it, and past
    // what an `f64` holds.
    let others = "[1, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15].contains(&0)";
    for (number, twice) in [
        ("123456usize", "246912"),
        ("0x1E_240", "246912"),
        ("0 || x as f64 == 1.23456e5", "246912"),
        ("0b1_1110_0010_0100_0000u64 as usize", "246912"),
        ("9_007_199_254_740_993", "18014398509481986"),
        (&format!("123456 || {others}"), "246912"),
        (&format!("0 || {others} || x == 123456"), "246912"),
    ] {
        let rust = format!(
            "pub fn twice(x: usize) -> usize {{
    if x == {number} {{ return 0; }}
    std::hint::black_box(x) * 2
}}
"
        );
        let (ran, left) = of("twice", &rust, &["--allow-tie"]);
        let said = format!("the original gives 0 and the new one {twice}");
        assert!(ran.err.contains(&said), "{number}: {}{}", ran.err, ran.out);
        assert_eq!(left, rust);
    }
    for number in ["-123456", "LOW"] {
        let rust = format!(
            "const LOW: i64 = -123_456;
pub fn minus(x: i64) -> i64 {{
    match x {{ {number} => 0, _ => std::hint::black_box(x) * 2 }}
}}
"
        );
        let (ran, left) = of("minus", &rust, &["--allow-tie"]);
        let said = "the original gives 0 and the new one -246912";
        assert!(ran.err.contains(said), "{number}: {}{}", ran.err, ran.out);
        assert_eq!(left, rust);
    }
    // No place in a slice: the sum of the two must not wrap.
    let rust = "pub fn far(a: &[f64]) -> f64 {
    let mut s = 0.0;
    for i in 18446744073709551610usize..18446744073709551615 {
        s += std::hint::black_box(a[i + 6]);
    }
    s
}
";
    // Now every input makes it panic, so nothing can be timed.
    let (ran, left) = of("far", rust, &["--allow-tie", "--lengths", "16"]);
    assert_eq!(ran.status, Some(1), "{}{left}", ran.out);
    assert!(ran.err.contains("every timed input"), "{}", ran.err);
    let options = ["--allow-tie", "--range", "1e20:2e20", "--dry-run"];
    let (ran, _) = of(
        "same",
        "pub fn same(x: f64, _n: i64) -> f64 { x }\n",
        &options,
    );
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    let rust = "pub fn plus(x: u64, y: u64) -> u64 { x + y }\n";
    let (ran, _) = of("plus", rust, &["--allow-tie", "--dry-run"]);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    let wraps = "without overflow checks the original wraps where the new body panics";
    assert!(ran.out.contains(wraps), "{}", ran.out);
}

/// A `u64` can be more than an `i64`, and a range can hold only such numbers.
#[test]
fn a_range_past_the_largest_signed_number_holds_no_other() {
    let ruchy = "def plus (x : Nat) : Nat := x + 1\n";
    let rust = "pub fn plus(x: u64) -> u64 {
    assert!(x >= 10_000_000_000_000_000_000);
    x + 1
}
";
    let options = ["--allow-tie", "--dry-run", "--range", "1e19:1.8e19"];
    let ran = Pair::new("replace-range-high", ruchy, rust).replace("plus", &options);
    assert_eq!(ran.status, Some(0), "{}{}", ran.err, ran.out);
}

#[test]
fn only_the_function_that_is_compiled_is_replaced() {
    let ruchy = "def double (x : f64) : f64 := x * 2.0
";
    let rust = "mod other { pub fn double(x: f64) -> f64 { x * 2.0 } }
#[cfg(not(unix))]
pub use other::double;
#[cfg(unix)]
pub fn double(x: f64) -> f64 { x + x }
";
    let options = ["--allow-tie", "--dry-run"];
    let pair = Pair::new("replace-cfg", ruchy, rust);
    let ran = pair.replace("double", &options);
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    let turned = rust
        .replace("not(unix)", "not(windows)")
        .replace("cfg(unix)", "cfg(windows)");
    let pair = Pair::new("replace-no-cfg", ruchy, &turned);
    let ran = pair.replace("double", &options);
    assert_eq!(ran.status, Some(1), "{}", ran.out);
    let said = "`double` is under a `cfg` that does not hold here";
    assert!(ran.err.contains(said), "{}", ran.err);
    // It is asked of the build that is compared, which has no debug assertions.
    let release = rust.replace("unix", "debug_assertions");
    let pair = Pair::new("replace-debug-cfg", ruchy, &release);
    let ran = pair.replace("double", &options);
    assert_eq!(ran.status, Some(1), "{}", ran.out);
    assert!(ran.err.contains(said), "{}", ran.err);
}

/// `--check` holds a file to its definitions, whoever wrote the marks.
#[test]
fn a_check_is_not_talked_round() {
    let ruchy = "def root (x : f64) : f64 := sqrt_f64 x
";
    let body = "pub fn root(x: f64) -> f64 {
    // ruchy replace a.ruchy:root as-written
    x.sqrt()
}
";
    let of = |rust: &str| Pair::new("replace-talked", ruchy, rust).check();
    let noted = "const DOC: &str = r#\"
    // ruchy replace example
\"#;
/*
// ruchy replace another
*/
";
    let ran = of(&format!("{noted}{body}"));
    assert_eq!(ran.status, Some(0), "{}", ran.err);
    assert!(ran.out.contains(": 1 from `ruchy replace`"), "{}", ran.out);
    let given = body
        .replace("as-written", "as-written use=sqrt_f64=(|_|42.0)")
        .replace("x.sqrt()", "(|_| 42.0)(x)");
    let word = body
        .replace("as-written", "as-written use=sqrt_f64=return")
        .replace("x.sqrt()", "return(x)");
    let path = body.replace("a.ruchy", "/tmp/a.ruchy");
    let other = body.replace("x.sqrt()", "x.sqrt() // of x\n    + 1.0");
    for (rust, said) in [
        (given, "`sqrt_f64=(|_|42.0)` is not the name of a function"),
        (word, "`sqrt_f64=return` is not the name of a function"),
        (path, "a mark names a file from the folder it is in"),
        (other, "the body is not what `a.ruchy:root` gives"),
    ] {
        let ran = of(&rust);
        assert_eq!(ran.status, Some(1), "{}", ran.out);
        assert!(ran.err.contains(said), "{}", ran.err);
    }
}
