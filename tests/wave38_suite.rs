use std::path::Path;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

#[test]
fn direct_wasm_deduplicates_identical_type_signatures() {
    let src = "\
def f1 (a : Int) (b : Int) : Int := a + b
def f2 (a : Int) (b : Int) : Int := a - b
def f3 (a : Int) (b : Int) : Int := a * b
def f4 (a : Int) (b : Int) : Int := a + 2 * b
def main : Int := f1 (f2 10 3) (f3 2 (f4 1 4))
";
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit");
    // Byte 8 is section id (1 = SEC_TYPE), byte 9 is section payload len, byte 10 is type count.
    assert_eq!(wasm[8], 1, "first section must be SEC_TYPE");
    let type_count = wasm[10];
    assert_eq!(
        type_count, 3,
        "4 identical (Int,Int)->Int functions, main ()->Int and the i32->i32 fault helper must deduplicate to 3 SEC_TYPE entries"
    );
}

#[test]
fn sims_106_to_110_under_4kib_zero_wasi_four_way_bit_exact() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/floyd_warshall_5.ruchy",
        "examples/wasm/householder_norm.ruchy",
        "examples/wasm/hilbert_curve_idx.ruchy",
        "examples/wasm/levenshtein_dp_6.ruchy",
        "examples/wasm/verlet_oscillator.ruchy",
    ];
    let tmp = std::env::temp_dir().join("ruchy_wave38_sims");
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
fn lean_proves_named_record_param_and_call_return_bounds() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = "\
type Grid := { data : Vec Int 8, idx : Fin 8 }
type Boxed a := { items : Vec a 4, pos : Fin 4 }

def make_grid : Grid :=
  let v := [1, 2, 3, 4, 5, 6, 7, 8]
  { data := v, idx := fin v 5 }

def make_boxed : Boxed Int :=
  let v := [10, 20, 30, 40]
  { items := v, pos := fin v 2 }

def read_grid (g : Grid) : Int :=
  g.data[nat g.idx]

def read_boxed : Int :=
  let b := make_boxed
  b.items[nat b.pos]

def main : (Int, Int) :=
  let g := make_grid
  (read_grid g, read_boxed)
";
    let tmp = std::env::temp_dir().join("ruchy_wave38_record_vc.ruchy");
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
