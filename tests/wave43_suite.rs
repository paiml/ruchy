use std::path::Path;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

#[test]
fn direct_wasm_f64_constant_folding_is_bit_exact_and_smaller() {
    let folded_src = "\
def main : f64 :=
  let dt := 0.01
  let h := 0.5 * dt
  let w := dt / 6.0
  let beta := 8.0 / 3.0
  h + w + beta
";
    let dyn_src = "\
def calc (dt : f64) (a : f64) (b : f64) : f64 :=
  let h := 0.5 * dt
  let w := dt / 6.0
  let beta := a / b
  h + w + beta
def main : f64 := calc 0.01 8.0 3.0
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
        w1.len() < w2.len(),
        "f64-folded module ({} B) must be smaller than dynamic ({} B)",
        w1.len(),
        w2.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let p1 = std::env::temp_dir().join("ruchy_wave43_f64_folded.wasm");
        let p2 = std::env::temp_dir().join("ruchy_wave43_f64_dyn.wasm");
        std::fs::write(&p1, &w1).expect("write");
        std::fs::write(&p2, &w2).expect("write");
        let o1 = Command::new(&wt)
            .args(["run", "--invoke", "main", p1.to_str().unwrap()])
            .output()
            .expect("wasmtime1");
        let o2 = Command::new(&wt)
            .args(["run", "--invoke", "main", p2.to_str().unwrap()])
            .output()
            .expect("wasmtime2");
        assert!(o1.status.success() && o2.status.success());
        let f1: f64 = String::from_utf8_lossy(&o1.stdout).trim().parse().unwrap();
        let f2: f64 = String::from_utf8_lossy(&o2.stdout).trim().parse().unwrap();
        assert_eq!(
            f1.to_bits(),
            f2.to_bits(),
            "f64 folding must be IEEE-754 bit-exact"
        );
    }
}

#[test]
fn sims_131_to_135_under_4kib_zero_wasi_four_way_bit_exact() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/dijkstra_sparse_6.ruchy",
        "examples/wasm/montecarlo_lcg_pi.ruchy",
        "examples/wasm/convolution_1d_valid.ruchy",
        "examples/wasm/newton_cbrt_batch.ruchy",
        "examples/wasm/knapsack_01_dp.ruchy",
    ];
    let tmp = std::env::temp_dir().join("ruchy_wave43_sims");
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
fn lean_proves_negated_constant_bool_dead_branch_vacuously() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = "\
def pick_not (xs : Vec Int 4) : Int :=
  if !(16 / 2 == 8) then
    xs[99]
  else
    xs[1]

def main : Int :=
  let v := [10, 20, 30, 40]
  pick_not v
";
    let tmp = std::env::temp_dir().join("ruchy_wave43_not_vc.ruchy");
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
