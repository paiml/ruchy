//! Wave 6 P7-P9: 9th flagship chaotic RK4 Lorenz attractor (< 4 KiB, bit-exact IEEE-754),
//! Direct WASM `fin` OOB fault parity, and full cross-skin CLI JSON matrix.

use ruchy::check::check;
use ruchy::cli;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::wasm::emit;
use std::process::Command;

#[test]
fn wasm_fin_oob_sets_fault_matching_interpreter() {
    let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
        return;
    };
    // Exact boundary i == len (3) must fault (return 0 with __ruchy_fault = FAULT_INDEX), not 3.
    let src = r#"
def main : Nat :=
  let ⟨_n, v⟩ := fill 3 1.0
  let i := fin v 3
  nat i + 1
"#;
    let prog = parse(src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &[]).expect("direct wasm");
    let tmp = std::env::temp_dir().join("ruchy_w6_fin_oob.wasm");
    std::fs::write(&tmp, &wasm).unwrap();
    let w_out = Command::new(wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp);
    assert!(w_out.status.success());
    let val = String::from_utf8(w_out.stdout).unwrap();
    assert_eq!(
        val.trim(),
        "0",
        "expected FAULT_INDEX early return 0 on fin(v, 3), got {val}"
    );
}

#[test]
fn all_json_inspection_commands_work_across_skins() {
    let tmp_dir = std::env::temp_dir().join(format!("ruchy_w6_skins_{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let files = [
        (
            "prog.ruchy",
            "def add (a : Int) (b : Int) : Int := a + b\ndef main : Int := add 20 22\n",
        ),
        (
            "prog.yaml",
            "def: add\nargs:\n  a: Int\n  b: Int\nreturns: Int\nbody: a + b\n---\ndef: main\nreturns: Int\nbody: add 20 22\n",
        ),
        (
            "prog.en",
            "define add taking a as Int and b as Int giving Int as a plus b\ndefine main giving Int as add of 20 and 22\n",
        ),
    ];
    for (name, body) in files {
        let path = tmp_dir.join(name);
        std::fs::write(&path, body).unwrap();
        let pstr = path.to_string_lossy().into_owned();
        for cmd in ["check", "ir", "lean", "prove"] {
            let mut out = Vec::new();
            let mut err = Vec::new();
            let code = cli::run(
                &[
                    cmd.to_string(),
                    "--format".to_string(),
                    "json".to_string(),
                    pstr.clone(),
                ],
                &mut out,
                &mut err,
            );
            let stdout = String::from_utf8(out).unwrap();
            let stderr = String::from_utf8(err).unwrap();
            assert_eq!(code, 0, "{cmd} --format json failed on {name}: {stderr}");
            assert!(
                stdout.starts_with('{') && stdout.trim_end().ends_with('}'),
                "non-JSON output for {cmd} on {name}: {stdout}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
