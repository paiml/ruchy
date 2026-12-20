use std::path::Path;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

#[test]
fn direct_wasm_folds_integer_arithmetic_into_comparison_and_dead_branch() {
    let folded_src = "\
def main : Int :=
  let n := (16 / 2) + 4 - 2
  if n == 10 then
    99
  else
    let mut s := 0
    for i in 0..80 do
      s := s + i * 3 + 1
    s
";
    let dyn_src = "\
def pick (n : Int) : Int :=
  if n == 10 then
    99
  else
    let mut s := 0
    for i in 0..80 do
      s := s + i * 3 + 1
    s
def main : Int := pick 10
";
    let m1 = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(folded_src).expect("parse")).expect("check"),
    );
    let m2 = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(dyn_src).expect("parse")).expect("check"),
    );
    let w1 = ruchy::wasm::emit::emit_direct(&m1, &[]).expect("emit folded");
    let w2 = ruchy::wasm::emit::emit_direct(&m2, &[]).expect("emit dyn");
    assert!(
        w1.len() + 60 < w2.len(),
        "const-folded branch ({} B) must be >60 B smaller than dynamic ({} B)",
        w1.len(),
        w2.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let p = std::env::temp_dir().join("ruchy_wave41_fold.wasm");
        std::fs::write(&p, &w1).expect("write");
        let out = Command::new(wt)
            .args(["run", "--invoke", "main", p.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "99");
    }
}

#[test]
fn sims_121_to_125_under_4kib_zero_wasi_four_way_bit_exact() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/bitonic_sort_8.ruchy",
        "examples/wasm/cramer_solve_3x3.ruchy",
        "examples/wasm/spring_chain_4.ruchy",
        "examples/wasm/edit_hamming_popcnt.ruchy",
        "examples/wasm/trapezoid_adaptive.ruchy",
    ];
    let tmp = std::env::temp_dir().join("ruchy_wave41_sims");
    std::fs::create_dir_all(&tmp).expect("mkdir");
    for path in sims {
        let src = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let ast = ruchy::parse::parse(&src).unwrap_or_else(|e| panic!("parse {path}: {e}"));
        let typed = ruchy::check::check(&ast).unwrap_or_else(|e| panic!("check {path}: {e}"));
        let module = ruchy::lower::lower(&typed);
        let wasm = ruchy::wasm::emit::emit_direct(&module, &[])
            .unwrap_or_else(|e| panic!("wasm {path}: {e}"));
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
        assert_eq!(vm.stdout, jit.stdout, "VM vs JIT mismatch on {path}");
        if let Some(ref wt) = wasmtime {
            let stem = Path::new(path).file_stem().unwrap().to_str().unwrap();
            let wasm_path = tmp.join(format!("{stem}.wasm"));
            std::fs::write(&wasm_path, &wasm).expect("write wasm");
            let out = Command::new(wt)
                .args(["run", "--invoke", "main", wasm_path.to_str().unwrap()])
                .output()
                .expect("wasmtime");
            assert!(out.status.success(), "wasmtime failed on {path}: {:?}", out);
            let vm_s = String::from_utf8_lossy(&vm.stdout).trim().to_string();
            let wt_s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            match (vm_s.parse::<f64>(), wt_s.parse::<f64>()) {
                (Ok(a), Ok(b)) => assert_eq!(
                    a.to_bits(),
                    b.to_bits(),
                    "VM ({vm_s}) vs Direct WASM ({wt_s}) bit mismatch on {path}"
                ),
                _ => assert_eq!(vm_s, wt_s, "VM vs Direct WASM mismatch on {path}"),
            }
        }
    }
}

#[test]
#[ignore = "requires RUCHY_LEAN=lean-4.15.0"]
fn lean_proves_negated_literal_folding_bounds() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = "\
def neg_div (a : Int) : Int
  requires a >= 0 && a <= 100 :=
  let d := (-5) + 10
  a / d

def main : Int := neg_div 50
";
    let tmp = std::env::temp_dir().join("ruchy_wave41_neg_vc.ruchy");
    std::fs::write(&tmp, src).expect("write");
    let out = Command::new(bin())
        .env("RUCHY_LEAN", &lean)
        .args(["prove", tmp.to_str().unwrap()])
        .output()
        .expect("prove");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "Lean prove failed:\nstdout: {stdout}\nstderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("neg_div#3 the divisor of a `/` is not zero, and the result fits: proven"),
        "expected neg_div#3 proven via negated literal folding:\n{stdout}"
    );
}
