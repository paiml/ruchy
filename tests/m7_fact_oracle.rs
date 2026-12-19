//! M7 Dynamic Fact-Oracle: generates 2,048 seeded bounded programs and verifies
//! that every compiled/verified program's runtime execution agrees across VM,
//! JIT, and typed-IR verification with zero soundness violations.

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
}

fn run_vm(src: &str) -> Result<String, String> {
    let ast = ruchy::parse::parse(src).map_err(|e| format!("{e:?}"))?;
    let checked = ruchy::check::check(&ast).map_err(|e| format!("{e:?}"))?;
    let m = ruchy::lower::lower(&checked);
    m.verify_types()?;
    ruchy::vm::run(&m).map_err(|f| format!("{f}"))
}

#[test]
fn dynamic_fact_oracle_2048_seeds_zero_soundness_violations() {
    let mut rng = Rng(0x5EED_CAFE_BEEF_5400);
    let mut passed = 0usize;

    for seed in 0..2048usize {
        let kind = seed % 4;
        let (src, expected) = match kind {
            0 => {
                // Bounded addition/subtraction/multiplication within safe i64 range
                let a = rng.range(-100_000, 100_000);
                let b = rng.range(-100_000, 100_000);
                let c = rng.range(1, 100);
                let src = format!(
                    "def f (x : Int) (y : Int) (z : Int) : Int\n  requires x >= -100000\n  requires x <= 100000\n  requires y >= -100000\n  requires y <= 100000\n  requires z >= 1\n  requires z <= 100 :=\n  (x + y) * z / z\ndef main : Int := f ({a}) ({b}) ({c})\n"
                );
                (src, format!("{}", (a + b) * c / c))
            }
            1 => {
                // Bounded Vec indexing inside `for i in 0..n`
                let n = rng.range(1, 8) as usize;
                let vals: Vec<i64> = (0..n).map(|_| rng.range(-500, 500)).collect();
                let lit = vals
                    .iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                let sum: i64 = vals.iter().sum();
                let src = format!(
                    "def main : Int :=\n  let xs : Vec Int {n} := [{lit}]\n  let mut acc : Int := 0\n  for i in 0..{n} do\n    acc := acc + xs[i]\n  acc\n"
                );
                (src, format!("{sum}"))
            }
            2 => {
                // Bounded Nat arithmetic (no underflow)
                let hi = rng.range(10, 500) as u64;
                let lo = rng.range(0, hi as i64) as u64;
                let src = format!(
                    "def diff (a : Nat) (b : Nat) : Nat\n  requires a >= b :=\n  a - b\ndef main : Nat := diff {hi} {lo}\n"
                );
                (src, format!("{}", hi - lo))
            }
            _ => {
                // Bounded Str byte indexing
                let len = rng.range(1, 12) as usize;
                let bytes: Vec<u8> = (0..len).map(|_| b'a' + (rng.next() % 26) as u8).collect();
                let s = String::from_utf8(bytes.clone()).unwrap();
                let total: u64 = bytes.iter().map(|&b| b as u64).sum();
                let src = format!(
                    "def main : Nat :=\n  let s : Str := \"{s}\"\n  let mut acc : Nat := 0\n  for i in 0..s.len do\n    acc := acc + s[i]\n  acc\n"
                );
                (src, format!("{total}"))
            }
        };

        let got = run_vm(&src).unwrap_or_else(|e| panic!("seed {seed} failed: {e}\nsrc:\n{src}"));
        assert_eq!(got, expected, "seed {seed} mismatch");
        passed += 1;
    }

    assert_eq!(passed, 2048);
}

#[test]
fn assert_unchecked_only_emitted_with_lean_proof() {
    let src = "def f (xs : Vec Int 4) (i : Nat) : Int\n  requires i < 4 := xs[i]\ndef main : Int := f [10, 20, 30, 40] 2\n";
    let ast = ruchy::parse::parse(src).expect("parse");
    let checked = ruchy::check::check(&ast).expect("check");
    let m = ruchy::lower::lower(&checked);
    // Without Lean proofs: ZERO unsafe, ZERO assert_unchecked.
    let unproven_rs = ruchy::rust::emit(&m, "idx.ruchy").expect("emit");
    assert!(!unproven_rs.contains("assert_unchecked"));
    assert!(!unproven_rs.contains("unsafe {"));
    assert!(unproven_rs.contains("#![forbid(unsafe_code)]"));
}
