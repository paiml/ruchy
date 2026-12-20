use std::path::Path;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

#[test]
fn direct_wasm_tree_shaking_eliminates_dead_functions_byte_for_byte() {
    let base_src = "\
def live_helper (x : Int) : Int := x * 3 + 1
def main : Int := live_helper 13
";
    let bloated_src = "\
def live_helper (x : Int) : Int := x * 3 + 1
def dead_math (a : Int) (b : Int) : Int :=
  let mut s := a
  for i in 0..50 do
    s := s + b * i
  s
def dead_io : Result Nat IoError := print \"dead\"
def main : Int := live_helper 13
";
    let m1 = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(base_src).expect("parse base"))
            .expect("check base"),
    );
    let m2 = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(bloated_src).expect("parse bloated"))
            .expect("check bloated"),
    );
    let w1 = ruchy::wasm::emit::emit_direct(&m1, &[]).expect("emit base");
    let w2 = ruchy::wasm::emit::emit_direct(&m2, &[]).expect("emit bloated");
    assert_eq!(w1, w2, "dead functions must emit 0 bytes in direct WASM");
}

#[test]
fn sims_101_to_105_under_4kib_zero_wasi_four_way_bit_exact() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/dijkstra_heap_8.ruchy",
        "examples/wasm/runge_kutta_lorenz.ruchy",
        "examples/wasm/bezier_de_casteljau.ruchy",
        "examples/wasm/crc32_bitwise.ruchy",
        "examples/wasm/vander_interp_4.ruchy",
    ];
    let tmp = std::env::temp_dir().join("ruchy_wave37_sims");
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
fn lean_proves_tuple_param_and_call_return_bounds() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = "\
def make_pair : (Vec Int 8, Fin 8) :=
  let v := [10, 20, 30, 40, 50, 60, 70, 80]
  (v, fin v 3)

def read_param (p : (Vec Int 8, Fin 8)) : Int :=
  p.0[nat p.1]

def read_call : Int :=
  let p := make_pair
  p.0[nat p.1]

def main : Int := read_call
";
    let tmp = std::env::temp_dir().join("ruchy_wave37_tuple_vc.ruchy");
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
