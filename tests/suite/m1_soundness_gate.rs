//! Milestone 1 Soundness Gate (Fable52-vetted):
//! Closes Holes (a) and (b) in Direct WASM (`src/wasm/emit.rs`, `arith_ops.rs`, `prim_ops.rs`):
//! - (a1) `requires` / `ensures` emit runtime checks setting `__ruchy_fault = 6` (`FAULT_CONTRACT`),
//!   matching VM `Fault::Contract` (including tree-shaking helpers called inside contracts).
//! - (a2) `Int` and `Nat` `+`, `-`, `*`, `/`, `%`, unary `-` emit checked overflow setting
//!   `__ruchy_fault = 1` (`FAULT_OVERFLOW`), matching VM `Fault::Overflow`.
//! - (b) `zeros(n > 4)` emits an explicit zero-fill loop so dirty linear memory on heap reuse
//!   still yields all `0.0`s, matching VM.

use std::process::Command;

fn emit_direct_src(src: &str) -> Vec<u8> {
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit_direct")
}

fn vm_err(src: &str) -> String {
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    match ruchy::vm::run(&module) {
        Ok(v) => panic!("expected VM fault, got Ok({v})"),
        Err(e) => e.to_string(),
    }
}

/// Runs `main` inside a tiny WAT harness preloading the Direct-WASM module and returns
/// the exact value of exported global `__ruchy_fault`.
fn wasm_fault_code(wasm_bytes: &[u8], tag: &str) -> Option<i32> {
    let wt = std::env::var("RUCHY_WASMTIME").ok()?;
    let dir = std::env::temp_dir().join(format!("ruchy_m1_{tag}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wasm_path = dir.join("mod.wasm");
    let wat_path = dir.join("harness.wat");
    std::fs::write(&wasm_path, wasm_bytes).unwrap();
    let wat = r#"(module
  (import "m" "main" (func $main (result i64)))
  (import "m" "__ruchy_fault" (global $fault (mut i32)))
  (func (export "check") (result i32)
    (drop (call $main))
    (global.get $fault)))"#;
    std::fs::write(&wat_path, wat).unwrap();
    let out = Command::new(&wt)
        .args([
            "run",
            "--preload",
            &format!("m={}", wasm_path.display()),
            "--invoke",
            "check",
            wat_path.to_str().unwrap(),
        ])
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "wasmtime failed on {tag}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let code: i32 = String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .expect("parse fault code");
    Some(code)
}

#[test]
fn m1_hole_a1_direct_wasm_enforces_requires_and_ensures_with_fault_6() {
    // 1. Failing requires (including helper called inside requires to test tree-shaking)
    let req_src = r#"
def is_pos (x : Int) : Bool := x > 0
def need_pos (x : Int) : Int requires is_pos x := x + 1
def main : Int := need_pos (-5)
"#;
    let err = vm_err(req_src);
    assert!(
        err.contains("requires") || err.contains("contract"),
        "vm err: {err}"
    );
    let wasm = emit_direct_src(req_src);
    if let Some(code) = wasm_fault_code(&wasm, "req_fail") {
        assert_eq!(code, 6, "expected FAULT_CONTRACT (6) on requires failure");
    }

    // 2. Failing ensures
    let ens_src = r#"
def broken_abs (x : Int) : Int ensures result >= 0 := x
def main : Int := broken_abs (-7)
"#;
    let err = vm_err(ens_src);
    assert!(
        err.contains("ensures") || err.contains("contract"),
        "vm err: {err}"
    );
    let wasm = emit_direct_src(ens_src);
    if let Some(code) = wasm_fault_code(&wasm, "ens_fail") {
        assert_eq!(code, 6, "expected FAULT_CONTRACT (6) on ensures failure");
    }

    // 3. Passing both requires and ensures -> fault == 0
    let ok_src = r#"
def inc_pos (x : Int) : Int requires x > 0 ensures result > x := x + 1
def main : Int := inc_pos 41
"#;
    let wasm = emit_direct_src(ok_src);
    if let Some(code) = wasm_fault_code(&wasm, "contract_ok") {
        assert_eq!(code, 0, "expected fault 0 when contracts hold");
    }
}

#[test]
fn m1_hole_a2_direct_wasm_checked_int_and_nat_overflow_matches_vm() {
    let cases: &[(&str, &str)] = &[
        ("int_add_ovf", "def add (a : Int) (b : Int) : Int := a + b\ndef main : Int := add 9223372036854775807 1"),
        ("int_sub_ovf", "def sub (a : Int) (b : Int) : Int := a - b\ndef main : Int := sub (-9223372036854775807 - 1) 1"),
        ("int_mul_ovf", "def mul (a : Int) (b : Int) : Int := a * b\ndef main : Int := mul 9223372036854775807 2"),
        ("int_mul_min_neg1", "def mul (a : Int) (b : Int) : Int := a * b\ndef main : Int := mul (-9223372036854775807 - 1) (-1)"),
        ("int_div_min_neg1", "def d (a : Int) (b : Int) : Int := a / b\ndef main : Int := d (-9223372036854775807 - 1) (-1)"),
        ("int_rem_min_neg1", "def r (a : Int) (b : Int) : Int := a % b\ndef main : Int := r (-9223372036854775807 - 1) (-1)"),
        ("nat_sub_underflow", "def s (a : Nat) (b : Nat) : Nat := a - b\ndef main : Nat := s 0 1"),
        ("nat_add_ovf", "def a (x : Nat) (y : Nat) : Nat := x + y\ndef main : Nat := a 18446744073709551615 1"),
        ("nat_mul_ovf", "def m (x : Nat) (y : Nat) : Nat := x * y\ndef main : Nat := m 18446744073709551615 2"),
    ];
    for (tag, src) in cases {
        let err = vm_err(src);
        assert!(
            err.contains("does not fit") || err.contains("overflow"),
            "{tag}: unexpected VM err: {err}"
        );
        let wasm = emit_direct_src(src);
        if let Some(code) = wasm_fault_code(&wasm, tag) {
            assert_eq!(code, 1, "{tag}: expected FAULT_OVERFLOW (1), got {code}");
        }
    }
}

#[test]
fn m1_hole_b_zeros_gt_4_explicit_zero_fill_after_dirty_heap() {
    let src = r#"
def sum_zeros (n : Nat) : f64 :=
  let v := zeros n
  sum v
def main : f64 := sum_zeros 8
"#;
    let wasm = emit_direct_src(src);
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let dir = std::env::temp_dir().join(format!("ruchy_m1_zeros_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wasm_path = dir.join("mod.wasm");
        let wat_path = dir.join("dirty.wat");
        std::fs::write(&wasm_path, &wasm).unwrap();
        // Dirty bytes [16..128) with non-zero f64 bits (1.0 = 0x3ff0000000000000) before calling main
        let wat = r#"(module
  (import "m" "main" (func $main (result f64)))
  (import "m" "memory" (memory 1))
  (func (export "check") (result f64)
    (i64.store (i32.const 24) (i64.const 0x3ff0000000000000))
    (i64.store (i32.const 32) (i64.const 0x3ff0000000000000))
    (i64.store (i32.const 40) (i64.const 0x3ff0000000000000))
    (i64.store (i32.const 48) (i64.const 0x3ff0000000000000))
    (i64.store (i32.const 56) (i64.const 0x3ff0000000000000))
    (i64.store (i32.const 64) (i64.const 0x3ff0000000000000))
    (i64.store (i32.const 72) (i64.const 0x3ff0000000000000))
    (i64.store (i32.const 80) (i64.const 0x3ff0000000000000))
    (call $main)))"#;
        std::fs::write(&wat_path, wat).unwrap();
        let out = Command::new(&wt)
            .args([
                "run",
                "--preload",
                &format!("m={}", wasm_path.display()),
                "--invoke",
                "check",
                wat_path.to_str().unwrap(),
            ])
            .output()
            .expect("wasmtime");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "wasmtime dirty zeros failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "0",
            "zeros(8) returned dirty bytes after heap reuse!"
        );
    }
}
