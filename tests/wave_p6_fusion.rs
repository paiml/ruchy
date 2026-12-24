//! Wave v5.7.0 Pillar 6: Pure-pipeline fusion for fold(g, init, map(f, xs))
//! and map(g, map(f, xs)), verified for zero intermediate allocation and VM parity.

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::rust::emit;
use ruchy::vm::{run_with, Engine};
use std::process::Command;

fn compile_and_run_rust(rs: &str, tag: &str) -> String {
    let dir = std::env::temp_dir().join(format!("ruchy_p6_{}_{}", std::process::id(), tag));
    let _ = std::fs::create_dir_all(&dir);
    let src = dir.join("prog.rs");
    let bin = dir.join("prog");
    std::fs::write(&src, rs).unwrap();
    let status = Command::new("rustc")
        .args(["-O", "--edition=2021"])
        .arg(&src)
        .arg("-o")
        .arg(&bin)
        .status()
        .expect("rustc");
    assert!(status.success(), "rustc failed on {tag}:\n{rs}");
    let out = Command::new(&bin).output().expect("run binary");
    assert!(out.status.success(), "binary failed on {tag}");
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn vm_out(src: &str) -> String {
    let p = parse(src).unwrap();
    let c = check(&p).unwrap();
    let m = lower(&c);
    run_with(&m, &mut Vec::new(), Engine::Interpreter).unwrap()
}

#[test]
fn fold_map_fuses_with_zero_intermediate_vec_and_matches_vm() {
    let src = r#"
def sq (x : f64) : f64 := x * x
def acc (a : f64) (b : f64) : f64 := a + b * 0.5
def main : f64 :=
  let xs : Vec f64 4 := [1.0, 2.0, 3.0, 4.0]
  fold acc 10.0 (map sq xs)
"#;
    let p = parse(src).unwrap();
    let c = check(&p).unwrap();
    let m = lower(&c);
    let rs = emit(&m, "fold_map.ruchy").unwrap();
    assert!(
        !rs.contains("Vec::with_capacity"),
        "fold(g, init, map(f, xs)) must fuse with zero intermediate Vec:\n{rs}"
    );
    assert!(
        !rs.contains("dyn Fn"),
        "fused fold(map) must not box dyn Fn:\n{rs}"
    );
    let rust_res = compile_and_run_rust(&rs, "fold_map");
    let vm_res = vm_out(src);
    assert_eq!(rust_res, vm_res, "VM vs fused Rust mismatch");
    assert_eq!(rust_res, "25.0");
}

#[test]
fn map_map_fuses_into_single_vec_and_matches_vm() {
    let src = r#"
def sq (x : Int) : Int := x * x
def inc (x : Int) : Int := x + 1
def main : Vec Int 4 :=
  let xs : Vec Int 4 := [1, 2, 3, 4]
  map inc (map sq xs)
"#;
    let p = parse(src).unwrap();
    let c = check(&p).unwrap();
    let m = lower(&c);
    let rs = emit(&m, "map_map.ruchy").unwrap();
    let alloc_count = rs.matches("Vec::with_capacity").count();
    assert_eq!(
        alloc_count, 1,
        "map(g, map(f, xs)) must allocate exactly 1 Vec, found {alloc_count}:\n{rs}"
    );
    assert!(
        !rs.contains("dyn Fn"),
        "fused map(map) must not box dyn Fn:\n{rs}"
    );
    let rust_res = compile_and_run_rust(&rs, "map_map");
    let vm_res = vm_out(src);
    assert_eq!(rust_res, vm_res, "VM vs fused Rust mismatch");
    assert_eq!(rust_res, "[2, 5, 10, 17]");
}

/// Everything the program writes, from the interpreter and from the Rust.
fn both(src: &str, tag: &str) -> (String, String) {
    let m = lower(&check(&parse(src).unwrap()).unwrap());
    let mut out = Vec::new();
    let last = match run_with(&m, &mut out, Engine::Interpreter) {
        Ok(value) => value,
        Err(fault) => format!("p.ruchy: fault: {fault}"),
    };
    let interpreter = String::from_utf8(out).unwrap() + &last + "\n";
    let dir = std::env::temp_dir().join(format!("ruchy_order_{}_{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (rs, bin) = (dir.join("prog.rs"), dir.join("prog"));
    std::fs::write(&rs, ruchy::rust::emit(&m, "p.ruchy").unwrap()).unwrap();
    let mut rustc = Command::new("rustc");
    rustc
        .args(["-O", "--edition=2021", "-o"])
        .arg(&bin)
        .arg(&rs);
    assert!(rustc.status().expect("rustc").success(), "{src}");
    let ran = Command::new(&bin).output().expect("run binary");
    let _ = std::fs::remove_dir_all(&dir);
    let rust = [ran.stdout, ran.stderr].concat();
    (interpreter, String::from_utf8(rust).unwrap())
}

/// The first function runs on every element before the second sees one: what
/// is printed, and which of two faults is reported, tell.
#[test]
fn functions_share_a_loop_only_so_that_nobody_can_tell() {
    let print = "def f (x : Int) : Result Int IoError :=\n  let _ := (print \"f\")?\n  Ok x\n\
                 def g (x : Result Int IoError) : Result Int IoError :=\n  \
                   let _ := (print \"g\")?\n  x\n\
                 def main : Result Int IoError :=\n  let v := map g (map f [1, 2, 3])\n  v[0]\n";
    let divide = "def f (x : Int) : Int := 10 / x\n\
                  def g (x : Int) : Int := x + 9223372036854775807\n\
                  def main : Vec Int 2 := map g (map f [1, 0])\n";
    let fold = "def f (x : Int) : Int := 10 / x\ndef add (a : Int) (b : Int) : Int := a + b\n\
                def main : Int := fold add 9223372036854775807 (map f [1, 0])\n";
    let contracts = "def f (x : f64) : f64 requires x > 0.0 := x\n\
                     def g (x : f64) : f64 requires x < 5.0 := x\n\
                     def main : f64 := sum (map g (map f [9.0, -1.0]))\n";
    // Three in a row: the fault of the first comes before that of the last.
    let three = "def f (x : Int) : Int := 10 / x\ndef g (x : Int) : Int := x + 1\n\
                 def h (x : Int) : Int := x + 9223372036854775800\n\
                 def main : Vec Int 2 := map h (map g (map f [1, 0]))\n";
    // The second faults on the second element, the last on the first.
    let middle = "def f (x : Int) : Int := x - 1\ndef g (x : Int) : Int := 10 / x\n\
                  def h (a : Int) (x : Int) : Int := a + x\n\
                  def main : Int := fold h 9223372036854775807 (map g (map f [2, 1]))\n";
    // One more call is allowed there: `f` runs, and `g`, which calls `i`,
    // would be too many. But `f` faults first.
    let deep = "def f (x : Int) : Int := 10 / x\ndef i (x : Int) : Int := x + 1\n\
                def g (x : Int) : Int := i x\n\
                def down (n : Nat) : Int :=\n  \
                  if n == 0 then\n    let v := map g (map f [1, 0])\n    v[0]\n  \
                  else down (n - 1) + 1\n\
                def main : Int := down 99997\n";
    // What a function value does is not in the effects of who calls it, nor
    // in those of who calls that.
    let value = "def say (x : Int) : Result Int IoError :=\n  let _ := (print \"say\")?\n  Ok x\n\
                 def ask (g : Int -> Result Int IoError) : Result Int IoError := g 1\n\
                 def two (r : Result Int IoError) : Int := 10 / 0\n\
                 def main : Result Int IoError :=\n  let v := map two (map ask [say, say])\n  Ok v[0]\n";
    let within = "type Holder := { g : Int -> Result Int IoError }\n\
                  def say (x : Int) : Result Int IoError :=\n  let _ := (print \"say\")?\n  Ok x\n\
                  def ask (h : Holder) : Result Int IoError :=\n  let g := h.g\n  g 1\n\
                  def f (h : Holder) : Result Int IoError := ask h\n\
                  def two (r : Result Int IoError) : Int := 10 / 0\n\
                  def main : Result Int IoError :=\n  let h : Holder := { g := say }\n  \
                    let v := map two (map f [h, h])\n  Ok v[0]\n";
    // A function that never ends does not hide the fault of an earlier one.
    let endless = "def f (x : Int) : Int := 10 / x\ndef g (x : Int) : Int :=\n  let mut s := x\n  \
                   while s > 0 do\n    s := s + 0\n  s\n\
                   def main : Vec Int 2 := map g (map f [1, 0])\n";
    let round = "def f (x : Int) : Int := 10 / x\n\
                def g (x : Int) : Int := if x > 0 then h x else x\n\
                def h (x : Int) : Int := g x\n\
                def main : Vec Int 2 := map g (map f [1, 0])\n";
    // Without a fault everything is as it was.
    let fine = "def f (x : Int) : Int := x * x\ndef g (x : Int) : Int := x + 1\n\
                def h (a : Int) (x : Int) : Int := a + x\n\
                def main : Int := fold h 1 (map g (map f [1, 2, 3]))\n";
    for (tag, src, end) in [
        ("middle", middle, "division by zero\n"),
        ("deep", deep, "division by zero\n"),
        ("value", value, "division by zero\n"),
        (
            "within",
            within,
            "say\nsay\np.ruchy: fault: division by zero\n",
        ),
        ("endless", endless, "division by zero\n"),
        ("round", round, "division by zero\n"),
        ("fine", fine, "18\n"),
        ("print", print, "Ok 1\n"),
        ("divide", divide, "division by zero\n"),
        ("fold", fold, "division by zero\n"),
        ("contracts", contracts, "`f` does not hold\n"),
        ("three", three, "division by zero\n"),
    ] {
        let (interpreter, rust) = both(src, tag);
        assert_eq!(interpreter, rust, "{src}");
        assert!(interpreter.ends_with(end), "{interpreter}");
    }
}
