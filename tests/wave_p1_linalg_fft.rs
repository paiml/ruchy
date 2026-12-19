use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

#[test]
fn linalg_lu_qr_and_fft_transpile_and_match_interpreter() {
    let src = r#"
def main : Int :=
  let a : Vec f32 4 := [4.0, 2.0, 2.0, 3.0]
  let b : Vec f32 2 := [6.0, 5.0]
  let qrs : Result (Vec f32 ?) SolveError := qr_solve a 2 2 b
  let q_ok : Int := match qrs
    | Ok x => if x[0] > 0.9 && x[0] < 1.1 && x[1] > 0.9 && x[1] < 1.1 then 1 else 0
    | Err _ => 0
  let lul : Result (Vec f32 ?) SolveError := lu_l a 2
  let l_ok : Int := match lul
    | Ok l => if l[0] == 1.0 && l[3] == 1.0 then 1 else 0
    | Err _ => 0
  let xre : Vec f32 4 := [1.0, 2.0, 3.0, 4.0]
  let xim : Vec f32 4 := [0.0, 0.0, 0.0, 0.0]
  let f : Result (Vec f32 ?, Vec f32 ?) FftError := fft xre xim
  let f_ok : Int := match f
    | Ok pair =>
      let back : Result (Vec f32 ?, Vec f32 ?) FftError := ifft pair.0 pair.1
      match back
        | Ok bp => if bp.0[0] > 0.99 && bp.0[0] < 1.01 && bp.0[3] > 3.99 && bp.0[3] < 4.01 then 1 else 0
        | Err _ => 0
    | Err _ => 0
  let rf : Result (Vec f32 ?, Vec f32 ?) FftError := rfft xre
  let r_ok : Int := match rf
    | Ok pair =>
      let back : Result (Vec f32 ?) FftError := irfft pair.0 pair.1 4
      match back
        | Ok bv => if bv[0] > 0.99 && bv[0] < 1.01 && bv[3] > 3.99 && bv[3] < 4.01 then 1 else 0
        | Err _ => 0
    | Err _ => 0
  q_ok + l_ok + f_ok + r_ok
"#;
    let dir = std::env::temp_dir().join(format!("ruchy-p1-linalg-fft-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rpath = dir.join("p1.ruchy");
    let rspath = dir.join("p1.rs");
    let exe = dir.join("p1");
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
    assert_eq!(String::from_utf8_lossy(&vm.stdout).trim(), "4");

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
    assert_eq!(vm.stdout, native.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn philox_and_threefry_transpile_bit_exact_with_interpreter() {
    let src = r#"
def main : Vec Nat 4 :=
  let a : Vec Nat 4 := threefry [1, 2, 3, 4] [5, 6, 7, 8]
  let p : Option (Vec Nat 4) := philox [42, 99] [0, 1, 2, 3]
  match p
    | Some b => [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
    | None => [0, 0, 0, 0]
"#;
    let dir = std::env::temp_dir().join(format!("ruchy-p2-rand-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rpath = dir.join("rand.ruchy");
    let rspath = dir.join("rand.rs");
    let exe = dir.join("rand");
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
        "Philox/Threefry bit-exact mismatch!"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
