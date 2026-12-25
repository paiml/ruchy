//! Wave 15+16 (v5.17.0) 20x consolidated mega-release test suite:
//! - Direct WASM 17.0: User-defined Records (`Ty::Named` Record, `Op::Record`, `Op::Get`, `Op::SetField`)
//! - Direct WASM 18.0: Tagged Enums / ADTs (`Op::Variant`, `Op::IsVariant`, `Op::Payload`, `match`, recursive ADTs)
//! - Direct WASM 18.1: Structural equality (`==`, `!=`) on Tuples, Records, and Enums
//! - Prover Power 15.0: Lean `Val::Fields` propagation through Tuples, Records, and `SetField`
//! - 23rd–26th flagship < 4 KiB zero-WASI sims (VM == JIT == WASM == rustc -O)

use crate::four::{by, by_rust, direct, engines, in_wasmtime};
use ruchy::cli;

#[test]
fn wave15_direct_wasm_records_and_setfield_immutability() {
    let src = r#"
type Pair a := { fst : a, snd : Int }
def main : Int :=
  let a : Pair Int := { fst := 10, snd := 20 }
  let mut b := a
  b.fst := 99
  a.fst * 1000 + b.fst * 10 + b.snd
"#;
    assert_eq!(engines(src), "11010");
}

#[test]
fn wave15_direct_wasm_enums_and_recursive_adt() {
    let src = r#"
type List := | Nil | Cons Int List
def build (n : Int) (acc : List) : List :=
  if n == 0 then acc else build (n - 1) (Cons n acc)
def sum_list (l : List) (acc : Int) : Int :=
  match l
    | Nil => acc
    | Cons x rest => sum_list rest (acc + x)
def main : Int := sum_list (build 50 Nil) 0
"#;
    assert_eq!(engines(src), "1275");
}

#[test]
fn wave15_direct_wasm_structural_eq_tuples_records_enums() {
    let src = r#"
type Pt := { x : Int, y : f64 }
type Res := | Empty | Val Int f64
def main : Int :=
  let t1 := (1, 2.5, true)
  let t2 := (1, 2.5, true)
  let t3 := (1, 3.5, true)
  let p1 := { x := 7, y := 1.25 }
  let p2 := { x := 7, y := 1.25 }
  let p3 := { x := 8, y := 1.25 }
  let r1 := Val 3 4.5
  let r2 := Val 3 4.5
  let r3 := Val 3 9.5
  let r4 := Empty
  let mut score := 0
  score := score + (if t1 == t2 then 1 else 0)
  score := score + (if t1 != t3 then 2 else 0)
  score := score + (if p1 == p2 then 4 else 0)
  score := score + (if p1 != p3 then 8 else 0)
  score := score + (if r1 == r2 then 16 else 0)
  score := score + (if r1 != r3 then 32 else 0)
  score := score + (if r1 != r4 then 64 else 0)
  score := score + (if r4 == Empty then 128 else 0)
  score
"#;
    assert_eq!(engines(src), "255");
}

#[test]
fn wave15_four_flagship_sims_four_way_bit_exact() {
    for file in [
        "examples/wasm/ray_sphere_trace.ruchy",
        "examples/wasm/state_machine_fsm.ruchy",
        "examples/wasm/schrodinger_1d.ruchy",
        "examples/wasm/cellular_traffic.ruchy",
        "examples/wasm/particle_swarm_vec.ruchy",
    ] {
        let src = std::fs::read_to_string(file).expect(file);
        let vm_out = by(ruchy::vm::Engine::Interpreter, &src);
        let jit_out = by(ruchy::vm::Engine::Jit, &src);
        let rs_out = by_rust(&src);
        let bytes = direct(&src);
        assert!(
            bytes.len() < 4096,
            "{file} wasm size {} >= 4096",
            bytes.len()
        );
        assert!(!bytes.windows(4).any(|w| w == b"wasi"));
        assert_eq!(jit_out, vm_out, "{file} JIT != VM");
        assert_eq!(rs_out, vm_out, "{file} rustc -O != VM");
        if let Some(w) = in_wasmtime(&bytes) {
            assert_eq!(w, vm_out, "{file} WASM != VM");
        }
    }
}

#[test]
fn wave15_prover_val_fields_through_tuple_record_setfield() {
    let src = r#"
type State := { idx : Nat, data : Vec f64 ? }
def read_via_record (i : Nat) : f64 requires i < 4 :=
  let v := zeros 4
  let mut st := { idx := 0, data := v }
  st.idx := i
  st.data[st.idx]

def read_via_tuple (i : Nat) : f64 requires i < 4 :=
  let p := (zeros 4, i)
  p.0[p.1]

def main : f64 := read_via_record 2 + read_via_tuple 3
"#;
    let dir = std::env::temp_dir().join(format!("ruchy-wave15-vc-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("fields_vc.ruchy");
    std::fs::write(&file, src).expect("write");

    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli::run(
        &[
            "lean".to_string(),
            "--only".to_string(),
            "read_via_".to_string(),
            file.to_str().unwrap().to_string(),
        ],
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "lean stderr: {}", String::from_utf8_lossy(&err));
    let lean_out = String::from_utf8_lossy(&out);
    assert!(
        lean_out.contains("read_via_record") && lean_out.contains("read_via_tuple"),
        "expected Lean theorems for tuple/record bounds:\n{lean_out}"
    );

    if std::env::var("RUCHY_LEAN").is_ok_and(|s| !s.is_empty()) {
        let mut pout = Vec::new();
        let mut perr = Vec::new();
        let pcode = cli::run(
            &[
                "prove".to_string(),
                "--only".to_string(),
                "read_via_".to_string(),
                "--format".to_string(),
                "json".to_string(),
                file.to_str().unwrap().to_string(),
            ],
            &mut pout,
            &mut perr,
        );
        assert_eq!(pcode, 0, "prove stderr: {}", String::from_utf8_lossy(&perr));
        let txt = String::from_utf8_lossy(&pout);
        assert!(
            txt.contains(r#""proven_count":2"#)
                && txt.contains(
                    r#""id":"read_via_record#1","func":"read_via_record","status":"proven""#
                )
                && txt.contains(
                    r#""id":"read_via_tuple#1","func":"read_via_tuple","status":"proven""#
                ),
            "expected all tuple/record bounds proven by Lean, got:\n{txt}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
