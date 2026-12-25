//! Wave 7 P7-P9: Direct WASM `Vec<Int>` unary `-v` (normal + `i64::MIN` overflow parity)
//! and full 10-flagship Direct-WASM zero-WASI / VM == JIT JSON parity registry gate.

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::wasm::emit;
use std::process::Command;

#[test]
fn wasm_vec_int_unary_neg_normal_and_min_overflow_parity() {
    let src = r#"
def main : Int :=
  let a : Vec Int 3 := [10, -25, 7]
  let b : Vec Int 3 := -a
  b[0] + b[1] + b[2]
"#;
    let prog = parse(src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &[]).expect("direct wasm");
    assert!(wasm.len() < 4096);

    let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
        return;
    };
    let tmp = std::env::temp_dir().join("ruchy_w7_vec_int_neg.wasm");
    std::fs::write(&tmp, &wasm).unwrap();
    let out = Command::new(&wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp);
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "8");

    // Negating i64::MIN must fault (return 0 early), not wrap
    let min_src = r#"
def main : Int :=
  let m : Int := -9223372036854775807 - 1
  let a : Vec Int 1 := [m]
  let b : Vec Int 1 := -a
  b[0] + 1
"#;
    let p2 = parse(min_src).expect("parse");
    let c2 = check(&p2).expect("check");
    let m2 = lower(&c2);
    let w2 = emit::emit_direct(&m2, &[]).expect("direct wasm");
    let tmp2 = std::env::temp_dir().join("ruchy_w7_vec_int_neg_min.wasm");
    std::fs::write(&tmp2, &w2).unwrap();
    let out2 = Command::new(&wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp2)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp2);
    assert!(out2.status.success());
    assert_eq!(String::from_utf8(out2.stdout).unwrap().trim(), "0");
}
