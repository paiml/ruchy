use std::path::Path;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

#[test]
fn direct_wasm_constant_if_eliminates_dead_branch() {
    let dead_branch_src = "\
def main : Int :=
  let flag := true && !false
  if flag then
    42
  else
    let mut s := 0
    for i in 0..100 do
      s := s + i * i + 7
    s
";
    let ast = ruchy::parse::parse(dead_branch_src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit");
    // Compare against an identical program with a dynamic condition so the dead loop is NOT folded:
    let dyn_src = "\
def pick (flag : Bool) : Int :=
  if flag then
    42
  else
    let mut s := 0
    for i in 0..100 do
      s := s + i * i + 7
    s
def main : Int := pick true
";
    let d_mod = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(dyn_src).expect("parse dyn")).expect("check dyn"),
    );
    let d_wasm = ruchy::wasm::emit::emit_direct(&d_mod, &[]).expect("emit dyn");
    assert!(
        wasm.len() + 60 < d_wasm.len(),
        "constant-folded dead branch ({} B) must be >60 B smaller than dynamic ({} B)",
        wasm.len(),
        d_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let p = std::env::temp_dir().join("ruchy_wave39_const_if.wasm");
        std::fs::write(&p, &wasm).expect("write");
        let out = Command::new(wt)
            .args(["run", "--invoke", "main", p.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "42");
    }
}

#[test]
fn sims_111_to_115_under_4kib_zero_wasi_four_way_bit_exact() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/gram_schmidt_3x3.ruchy",
        "examples/wasm/kadane_2d_submatrix.ruchy",
        "examples/wasm/polynomial_gcd_mod.ruchy",
        "examples/wasm/rk2_lotka_volterra.ruchy",
        "examples/wasm/radix_count_sort_8.ruchy",
    ];
    let tmp = std::env::temp_dir().join("ruchy_wave39_sims");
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
fn lean_proves_interprocedural_ensures_bounds_and_div_nonzero() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = "\
def clamp_idx (x : Nat) (n : Nat) : Nat
  requires n > 0
  ensures result < n :=
  if x < n then x else n - 1

def pos_denom (x : Int) : Int
  ensures result > 0 :=
  if x > 0 then x else 1

def safe_read (xs : Vec Int 8) (x : Nat) : Int :=
  let i := clamp_idx x 8
  xs[i]

def safe_div (a : Int) (b : Int) : Int
  requires a >= 0 && a <= 1000 :=
  a / pos_denom b

def main : Int :=
  let v := [10, 20, 30, 40, 50, 60, 70, 80]
  safe_div (safe_read v 99) (-5)
";
    let tmp = std::env::temp_dir().join("ruchy_wave39_ensures_vc.ruchy");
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
        stdout.contains("safe_read#0 an index is inside its vector: proven"),
        "expected safe_read#0 proven via callee ensures:\n{stdout}"
    );
    assert!(
        stdout.contains("safe_div#1 the divisor of a `/` is not zero, and the result fits: proven"),
        "expected safe_div#1 proven via callee ensures:\n{stdout}"
    );
}
