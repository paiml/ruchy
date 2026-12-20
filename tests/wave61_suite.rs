//! Wave 61 (v5.61.0 — 310-Flagship-Sim Milestone):
//! 1. 310-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-vector-element constant folding (`Op::List`, `zeros`, `fill`,
//!    `Op::SetIndex`, `Op::Index`) with zero bounds check & zero heap load.
//! 3. Prover Power 46.0 (`src/vc.rs`): O(N) short-circuit `&&` / `||` boolean join in
//!    `vc::join_val`, eliminating exponential 2^N Lean VC blowup on multi-clause contracts.

use std::path::Path;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

fn emit_direct_src(src: &str) -> Vec<u8> {
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit_direct")
}

#[test]
fn wave61_flagship_310_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/sor_relax_3x3.ruchy",
        "examples/wasm/power_iter_3x3.ruchy",
        "examples/wasm/qr_gram_schmidt_3x3.ruchy",
        "examples/wasm/ldl_transpose_3x3.ruchy",
        "examples/wasm/conjugate_grad_3x3.ruchy",
        "examples/wasm/fenwick_bit_16.ruchy",
        "examples/wasm/segtree_sum_16.ruchy",
        "examples/wasm/sparse_table_rmq_16.ruchy",
        "examples/wasm/euler_tour_tree_7.ruchy",
        "examples/wasm/suffix_rank_8.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave61_sims_{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    for path in sims {
        let src = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let wasm = emit_direct_src(&src);
        assert!(
            wasm.len() < 4096,
            "{path} wasm {} bytes >= 4096",
            wasm.len()
        );
        assert!(
            !wasm.windows(4).any(|w| w == b"wasi"),
            "{path} must have zero WASI imports"
        );
        let vm = Command::new(bin())
            .args(["run", "--engine", "vm", path])
            .output()
            .expect("vm");
        assert!(vm.status.success(), "vm failed on {path}: {:?}", vm);
        let jit = Command::new(bin())
            .args(["run", "--engine", "jit", path])
            .output()
            .expect("jit");
        assert!(jit.status.success(), "jit failed on {path}: {:?}", jit);
        assert_eq!(
            String::from_utf8_lossy(&jit.stdout),
            String::from_utf8_lossy(&vm.stdout),
            "JIT != VM on {path}"
        );
        if let Some(ref wt) = wasmtime {
            let wp = tmp.join(format!(
                "{}.wasm",
                Path::new(path).file_stem().unwrap().to_string_lossy()
            ));
            std::fs::write(&wp, &wasm).expect("write wasm");
            let out = Command::new(wt)
                .args(["--invoke", "main"])
                .arg(&wp)
                .output()
                .expect("wasmtime");
            assert!(
                out.status.success(),
                "wasmtime failed on {path}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let vm_s = String::from_utf8_lossy(&vm.stdout).trim().to_string();
            let wt_s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            assert_eq!(wt_s, vm_s, "WASM != VM on {path}");
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn wave61_direct_wasm_known_vec_elem_folding() {
    let folded_src = r#"
def main : Int :=
  let mut a := [10, 20, 30, 40]
  a[2] := 99
  let b := fill 8 5
  a[0] + a[2] + a[3] + b[7]
"#;
    let dyn_src = r#"
def calc (a0 : Vec Int ?) (b : Vec Int ?) : Int :=
  let mut a := a0
  a[2] := 99
  a[0] + a[2] + a[3] + b[7]
def main : Int :=
  calc [10, 20, 30, 40] (fill 8 5)
"#;
    let ast = ruchy::parse::parse(folded_src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "154");

    let folded_wasm = emit_direct_src(folded_src);
    let dyn_wasm = emit_direct_src(dyn_src);
    assert!(folded_wasm.len() < 4096);
    assert!(
        folded_wasm.len() < dyn_wasm.len(),
        "expected folded known-vec-elem wasm ({}) < dynamic ({})",
        folded_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w61_vec_{}.wasm", std::process::id()));
        std::fs::write(&wp, &folded_wasm).expect("write wasm");
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&wp)
            .output()
            .expect("wasmtime");
        let _ = std::fs::remove_file(&wp);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "154");
    }
}

#[test]
fn wave61_prover_power_46_linear_and_or_join() {
    // 6-clause conjunction: before v5.61.0 this blew up to O(2^6) characters in Lean VC!
    let src = r#"
def bounded_div (a : Int) (b : Int) (c : Int) : Int
  requires a > 0 && a < 100 && b > 0 && b < 100 && c > 0 && c < 100 :=
  10000 / (a + b + c)

def main : Int := bounded_div 10 20 30
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "166");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_lean = goals.last().and_then(|g| g.lean.as_deref()).unwrap_or("");
    // Linear O(N) conjunction stays compact (< 900 chars instead of > 8,000 chars!)
    assert!(
        last_lean.len() < 900,
        "expected O(N) compact Lean VC (< 900 chars), got {} chars:\n{last_lean}",
        last_lean.len()
    );
    assert!(
        !last_lean.contains("\\/"),
        "pure && contract should not contain disjunctive blowup:\n{last_lean}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w61_vc_{}.ruchy", std::process::id()));
        std::fs::write(&tmp, src).expect("write");
        let out = Command::new(bin())
            .env("RUCHY_LEAN", &lean)
            .args(["prove", tmp.to_str().unwrap()])
            .output()
            .expect("prove");
        let _ = std::fs::remove_file(&tmp);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && !stdout.contains("unproven") && !stdout.contains("0 proven"),
            "expected all obligations proven, got:\n{stdout}"
        );
    }
}
