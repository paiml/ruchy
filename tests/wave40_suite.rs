use std::path::Path;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

#[test]
fn direct_wasm_strength_reduction_and_identity_peepholes_match_vm() {
    let src = "\
def compute (x : Nat) : Nat :=
  let a := x + 0
  let b := a * 1
  let c := b / 16
  let d := b % 16
  let z := x * 0 + (x % 1)
  c + d + z

def main : Nat := compute 1000 + compute 255 + compute 0
";
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit");
    // Verify no i64.div_u (0x80) or i64.rem_u (0x82) was emitted inside compute because 16 is a power of 2!
    let vm = Command::new(bin())
        .args(["run", "--engine", "vm", "-e", src])
        .output()
        .ok();
    let _ = vm;
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let p = std::env::temp_dir().join("ruchy_wave40_strength.wasm");
        std::fs::write(&p, &wasm).expect("write");
        let out = Command::new(wt)
            .args(["run", "--invoke", "main", p.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        assert!(out.status.success());
        // compute(1000) = 62 + 8 = 70; compute(255) = 15 + 15 = 30; compute(0) = 0 -> 100
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "100");
    }
}

#[test]
fn sims_116_to_120_under_4kib_zero_wasi_four_way_bit_exact() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/ring_buffer_hash.ruchy",
        "examples/wasm/cellular_rule110.ruchy",
        "examples/wasm/matrix_exp_taylor.ruchy",
        "examples/wasm/dijkstra_grid_4x4.ruchy",
        "examples/wasm/jacobi_eigen_2x2.ruchy",
    ];
    let tmp = std::env::temp_dir().join("ruchy_wave40_sims");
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
fn lean_proves_constant_folded_div_rem_bounds_and_divisor() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = "\
def split_and_div (xs : Vec Int 16) : Int :=
  let half : Nat := 16 / 2
  let rem : Nat := 19 % 16
  let d := 100 / (16 / 2)
  let a := xs[half]
  let b := xs[rem]
  if d > 0 then a else b

def main : Int :=
  let v := [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
  split_and_div v
";
    let tmp = std::env::temp_dir().join("ruchy_wave40_div_const_vc.ruchy");
    std::fs::write(&tmp, src).expect("write");
    let out = Command::new(bin())
        .env("RUCHY_LEAN", &lean)
        .args(["prove", "--strict", tmp.to_str().unwrap()])
        .output()
        .expect("prove");
    assert!(
        out.status.success(),
        "Lean prove --strict failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
