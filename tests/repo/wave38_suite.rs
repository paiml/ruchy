use crate::four::{bin, lowered};
use std::process::Command;

#[test]
fn direct_wasm_deduplicates_identical_type_signatures() {
    let src = "\
def f1 (a : Int) (b : Int) : Int := a + b
def f2 (a : Int) (b : Int) : Int := a - b
def f3 (a : Int) (b : Int) : Int := a * b
def f4 (a : Int) (b : Int) : Int := a + 2 * b
def main : Int := f1 (f2 10 3) (f3 2 (f4 1 4))
";
    let module = lowered(src);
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
#[ignore = "requires RUCHY_LEAN"]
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
