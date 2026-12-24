use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

#[test]
fn pure_pipeline_fusion_and_zero_dyn_fn_match_interpreter() {
    let src = r#"
def sq (x : f64) : f64 := x * x
def add (a : f64) (b : f64) : f64 := a + b
def main : f64 :=
  let xs : Vec f64 4 := [1.0, 2.0, 3.0, 4.0]
  let s1 : f64 := sum (map sq xs)
  let s2 : f64 := fold add 0.0 (map sq xs)
  s1 + s2
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let checked = ruchy::check::check(&ast).expect("check");
    let m = ruchy::lower::lower(&checked);
    let rs = ruchy::rust::emit(&m, "fusion.ruchy").expect("emit");

    // Verify fused `sum(map sq xs)` emits direct `f0(rt, x.clone())?` with zero `dyn Fn` closure invocation in map/fold.
    assert!(
        rs.contains("for x in xs.iter() { t += f0(rt, x.clone())?; }"),
        "expected fused sum(map(sq, xs)) loop in emitted Rust:\n{rs}"
    );
    assert!(
        rs.contains(
            "for x in xs.iter() { let mid = f0(rt, x.clone())?; acc = match f1(rt, acc, mid) { "
        ),
        "expected fused zero-alloc fold(map(sq, xs)) loop in emitted Rust:\n{rs}"
    );
    assert!(
        !rs.contains("dyn Fn") && !rs.contains("Vec::with_capacity"),
        "expected zero dyn Fn and zero intermediate Vec in emitted Rust:\n{rs}"
    );
    assert!(
        !rs.contains("rt.enter(") || rs.contains("if rt.depth >= MAX_CALL_DEPTH"),
        "expected leaf fast-path in emitted Rust"
    );

    // Compile and compare output with interpreter.
    let dir = std::env::temp_dir().join(format!("ruchy-m6-fusion-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rpath = dir.join("fusion.ruchy");
    let rspath = dir.join("fusion.rs");
    let exe = dir.join("fusion");
    std::fs::write(&rpath, src).unwrap();
    std::fs::write(&rspath, &rs).unwrap();

    let vm = Command::new(bin())
        .args(["run", "--engine", "vm"])
        .arg(&rpath)
        .output()
        .unwrap();
    assert!(
        vm.status.success(),
        "vm failed: {}",
        String::from_utf8_lossy(&vm.stderr)
    );

    let rc = Command::new("rustc")
        .args(["-O", "-o"])
        .arg(&exe)
        .arg(&rspath)
        .output()
        .unwrap();
    assert!(
        rc.status.success(),
        "rustc failed: {}",
        String::from_utf8_lossy(&rc.stderr)
    );
    let native = Command::new(&exe).output().unwrap();
    assert!(native.status.success());
    assert_eq!(vm.stdout, native.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn llm_inference_slice_matches_across_vm_jit_and_transpiled_rust() {
    let rpath = std::path::Path::new("examples/llm/tiny_transformer.ruchy");
    let vm = Command::new(bin())
        .args(["run", "--engine", "vm"])
        .arg(rpath)
        .output()
        .unwrap();
    assert!(
        vm.status.success(),
        "vm failed: {}",
        String::from_utf8_lossy(&vm.stderr)
    );

    let jit = Command::new(bin())
        .args(["run", "--engine", "jit"])
        .arg(rpath)
        .output()
        .unwrap();
    assert!(
        jit.status.success(),
        "jit failed: {}",
        String::from_utf8_lossy(&jit.stderr)
    );
    assert_eq!(
        vm.stdout, jit.stdout,
        "VM vs JIT mismatch on tiny_transformer"
    );

    let tr = Command::new(bin())
        .arg("transpile")
        .arg(rpath)
        .output()
        .unwrap();
    assert!(
        tr.status.success(),
        "transpile failed: {}",
        String::from_utf8_lossy(&tr.stderr)
    );

    let dir = std::env::temp_dir().join(format!("ruchy-m6-llm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rspath = dir.join("llm.rs");
    let exe = dir.join("llm");
    std::fs::write(&rspath, &tr.stdout).unwrap();
    let rc = Command::new("rustc")
        .args(["-O", "-o"])
        .arg(&exe)
        .arg(&rspath)
        .output()
        .unwrap();
    assert!(
        rc.status.success(),
        "rustc failed: {}",
        String::from_utf8_lossy(&rc.stderr)
    );
    let native = Command::new(&exe).output().unwrap();
    assert!(native.status.success());
    assert_eq!(
        vm.stdout, native.stdout,
        "VM vs transpiled Rust mismatch on tiny_transformer"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cholesky_and_lu_solve_transpile_and_match_interpreter() {
    let src = r#"
def main : f64 :=
  let a : Vec f64 4 := [4.0, 2.0, 2.0, 3.0]
  let b : Vec f64 2 := [6.0, 5.0]
  let fl : Result (Vec f64 ?) SolveError := cholesky a 2
  let r1 : f64 := match fl
    | Ok l =>
      let s1 : Result (Vec f64 ?) SolveError := cholesky_solve l 2 b
      match s1
        | Ok x => x[0] + x[1]
        | Err _ => -1.0
    | Err _ => -3.0
  let af : Vec f32 4 := [4.0, 2.0, 2.0, 3.0]
  let bf : Vec f32 2 := [6.0, 5.0]
  let s2 : Result (Vec f32 ?) SolveError := lu_solve af 2 bf
  let r2 : f64 := match s2
    | Ok x => f32_to_f64 (x[0] + x[1])
    | Err _ => -2.0
  r1 + r2
"#;
    let dir = std::env::temp_dir().join(format!("ruchy-m6-aprender-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rpath = dir.join("solve.ruchy");
    let rspath = dir.join("solve.rs");
    let exe = dir.join("solve");
    std::fs::write(&rpath, src).unwrap();

    let vm = Command::new(bin())
        .args(["run", "--engine", "vm"])
        .arg(&rpath)
        .output()
        .unwrap();
    assert!(
        vm.status.success(),
        "vm failed: {}",
        String::from_utf8_lossy(&vm.stderr)
    );

    let tr = Command::new(bin())
        .arg("transpile")
        .arg(&rpath)
        .output()
        .unwrap();
    assert!(
        tr.status.success(),
        "transpile failed: {}",
        String::from_utf8_lossy(&tr.stderr)
    );
    std::fs::write(&rspath, &tr.stdout).unwrap();

    let rc = Command::new("rustc")
        .args(["-O", "-o"])
        .arg(&exe)
        .arg(&rspath)
        .output()
        .unwrap();
    assert!(
        rc.status.success(),
        "rustc failed: {}",
        String::from_utf8_lossy(&rc.stderr)
    );
    let native = Command::new(&exe).output().unwrap();
    assert!(native.status.success());
    assert_eq!(
        vm.stdout, native.stdout,
        "VM vs transpiled Rust mismatch on cholesky_solve/lu_solve"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
