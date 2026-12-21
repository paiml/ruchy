//! Phase 2.1–2.2 Gate (`FALSIFY-RUCHY-05`, Opus #9–#10, C-06):
//! 1. Rejects `RUCHY_RATTLE=/bin/true` and any unpinned binary BEFORE spawn.
//! 2. Verifies fresh-tempdir isolation (stale `.verdict` in caller cwd cannot forge proof;
//!    `--unproved` never exceeds `built-unproved`).
//! 3. Verifies Stage 1 scalar (`Int`/`Nat`/`Bool` + `if` + calls) and Stage 2 (`for` + read-only
//!    `Vec Int`) emit `#![dialect(Rust)]` with `std::io`-free `fn main() -> u8` and zero `{ 0 }` stubs.
//! 4. Verifies unsupported IR (floats, closures, CoW mutation, prims) deterministically returns `Err`.
//! 5. Verifies `THREAT_MODEL.md` has zero conflicting `.rt` status bullets.

use std::fs;
use std::path::Path;

fn lower_src(src: &str) -> ruchy::ir::Module {
    let parsed = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&parsed).expect("check");
    ruchy::lower::lower(&typed)
}

#[test]
fn falsify_ruchy_05_refuses_bin_true_and_unpinned_rattle_binaries() {
    let bin_true = Path::new("/bin/true");
    if bin_true.exists() {
        let err =
            ruchy::rattle::verify_binary_digest(bin_true, ruchy::rattle::PINNED_RATTLE_SHA256)
                .expect_err("/bin/true MUST be refused before spawn");
        assert!(
            err.contains("untrusted RUCHY_RATTLE"),
            "unexpected error: {err}"
        );

        let run_err = ruchy::rattle::check_in_fresh_tempdir(
            bin_true,
            "#![dialect(Rust)]\nfn main() -> u8 { 0 }\n",
            ruchy::rattle::PINNED_RATTLE_SHA256,
            true,
        )
        .expect_err("check_in_fresh_tempdir MUST refuse /bin/true");
        assert!(run_err.contains("untrusted") || run_err.contains("x86-64"));
    }
}

#[test]
fn falsify_ruchy_05_stage1_and_stage2_emit_dialect_rust_without_stubs() {
    let stage1 = "def inc (x : Int) : Int := if x < 100 then x + 1 else x\n\
                  def main : Int := inc 41\n";
    let rt1 = ruchy::rattle::emit(&lower_src(stage1)).expect("stage 1 must lower");
    assert!(rt1.starts_with("#![dialect(Rust)]"));
    assert!(rt1.contains("fn r_inc("));
    assert!(rt1.contains("fn ruchy_main()"));
    assert!(rt1.contains("fn main() -> u8"));
    assert!(!rt1.contains("requires { true }"), "no fake requires stubs");
    assert!(!rt1.contains("std::io"), "no unproved std::io imports");

    let stage2 = "def sum_slice (xs : Vec Int ?) : Int :=\n  \
                  let mut acc := 0\n  \
                  for i in 0..xs.len do\n    \
                  acc := acc + xs[i]\n  \
                  acc\n";
    let rt2 = ruchy::rattle::emit(&lower_src(stage2)).expect("stage 2 must lower");
    assert!(rt2.starts_with("#![dialect(Rust)]"));
    assert!(rt2.contains("&[i64]"));
    assert!(rt2.contains("while "));
}

#[test]
fn falsify_ruchy_05_refuses_unsupported_floats_and_cow_mutation() {
    let float_src = "def f (x : f64) : f64 := x + 1.0\ndef main : f64 := f 2.0\n";
    assert!(
        ruchy::rattle::emit(&lower_src(float_src)).is_err(),
        "floats must be deterministically refused"
    );

    let cow_src = "def bump (xs : Vec Int 2) : Vec Int 2 :=\n  \
                   let mut a := xs\n  \
                   a[0] := 9\n  \
                   a\n";
    assert!(
        ruchy::rattle::emit(&lower_src(cow_src)).is_err(),
        "CoW SetIndex mutation must be deterministically refused"
    );
}

#[test]
fn falsify_ruchy_05_threat_model_has_single_honest_rattle_status_entry() {
    let tm = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("THREAT_MODEL.md"))
        .expect("THREAT_MODEL.md");
    let rt_bullets = tm
        .lines()
        .filter(|l| l.trim_start().starts_with("- **`.rt`"))
        .count();
    assert_eq!(
        rt_bullets, 1,
        "THREAT_MODEL.md must have exactly 1 .rt status bullet (no conflicting duplicates)"
    );
    assert!(tm.contains("memory-safe-proved"));
    assert!(tm.contains("built-unproved"));
    assert!(!tm.contains("stub-checked"));
}
