//! M4 (#455): Str byte indexing (`s[i] : Nat`, `s.len : Nat`) across
//! interpreter, JIT, and transpiled Rust + Rattle named contract clauses
//! + `ruchy check/prove --format json` & `ruchy prove --only <prefix>`.

use ruchy::cli::{run, FAULTED, OK};

fn run_cli(args: &[&str]) -> (u8, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = run(&args, &mut out, &mut err);
    (
        status,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn str_byte_indexing_and_len_match_across_vm_jit_and_transpiled_rust() {
    let dir = std::env::temp_dir().join(format!("ruchy-m4-str-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("str_idx.ruchy");
    std::fs::write(
        &f,
        "def sum_bytes (s : Str) : Nat :=\n  let mut acc : Nat := 0\n  for i in 0..s.len do\n    acc := acc + s[i]\n  acc\ndef main : Nat := sum_bytes \"ABC\"\n",
    )
    .unwrap();
    let fp = f.to_string_lossy().into_owned();
    let vm = run_cli(&["run", "--engine", "vm", &fp]);
    let jit = run_cli(&["run", "--engine", "jit", &fp]);
    // 'A'=65, 'B'=66, 'C'=67 -> 198
    assert_eq!(vm, (OK, "198\n".to_string(), String::new()));
    assert_eq!(vm, jit);

    // Transpile and run with rustc
    let tr = run_cli(&["transpile", &fp]);
    assert_eq!(tr.0, OK, "{}", tr.2);
    let rs = dir.join("str_idx.rs");
    let bin = dir.join("str_idx_bin");
    std::fs::write(&rs, &tr.1).unwrap();
    let st = std::process::Command::new("rustc")
        .arg(&rs)
        .arg("-o")
        .arg(&bin)
        .status()
        .unwrap();
    assert!(st.success());
    let out = std::process::Command::new(&bin).output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "198\n");

    // Out-of-bounds Str index faults identically across vm and jit
    let oob = dir.join("str_oob.ruchy");
    std::fs::write(&oob, "def main : Nat := \"hi\"[5]\n").unwrap();
    let op = oob.to_string_lossy().into_owned();
    let vm_f = run_cli(&["run", "--engine", "vm", &op]);
    let jit_f = run_cli(&["run", "--engine", "jit", &op]);
    assert_eq!(vm_f.0, FAULTED);
    assert_eq!(vm_f, jit_f);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rattle_named_contracts_and_json_only_diagnostics() {
    let dir = std::env::temp_dir().join(format!("ruchy-m4-ux-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("named.ruchy");
    std::fs::write(
        &f,
        "def inc (n : Int) : Int\n  requires small: n < 100\n  ensures bigger: result > n := n + 1\ndef other (x : Int) : Int := x + 2\ndef main : Int := inc 10 + other 5\n",
    )
    .unwrap();
    let fp = f.to_string_lossy().into_owned();
    let (st, out, err) = run_cli(&["run", &fp]);
    assert_eq!((st, out.as_str(), err.as_str()), (OK, "18\n", ""));

    let (st, out, err) = run_cli(&["check", "--format", "json", &fp]);
    assert_eq!(st, OK, "out={out} err={err}");
    let doc = ruchy::json::read(&out).expect("valid json");
    assert_eq!(doc.get("ok"), Some(&ruchy::json::Json::Bool(true)));

    let (st, out, err) = run_cli(&["prove", "--only", "inc", "--format", "json", &fp]);
    assert_eq!(st, OK, "out={out} err={err}");
    let doc = ruchy::json::read(&out).expect("valid json");
    let obs = match doc.get("obligations") {
        Some(ruchy::json::Json::Array(a)) => a,
        other => panic!("expected obligations array, got {other:?}"),
    };
    assert!(!obs.is_empty());
    for o in obs {
        assert_eq!(
            o.get("func").and_then(ruchy::json::Json::as_str),
            Some("inc")
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn demand_driven_runtime_emits_under_80_loc() {
    let src = "def main : Int := 0\n";
    let ast = ruchy::parse::parse(src).expect("parse");
    let checked = ruchy::check::check(&ast).expect("check");
    let m = ruchy::lower::lower(&checked);
    let rs = ruchy::rust::emit(&m, "trivial.ruchy").expect("emit");
    let lines = rs.lines().count();
    assert!(
        lines < 80,
        "expected demand-driven emitted Rust for `def main : Int := 0` to be < 80 LOC, got {lines}:\n{rs}"
    );
    assert!(
        !rs.contains("fn read_file"),
        "unused I/O helper should be omitted"
    );
    assert!(
        !rs.contains("fn zeros"),
        "unused vector helper should be omitted"
    );
}

#[test]
fn lean_proof_cache_key_is_content_addressed() {
    let k1 = ruchy::lean::cache_key("theorem a : True := trivial");
    let k2 = ruchy::lean::cache_key("theorem a : True := trivial");
    let k3 = ruchy::lean::cache_key("theorem b : True := trivial");
    assert_eq!(k1, k2);
    assert_ne!(k1, k3);
    assert_eq!(k1.len(), 64);
}
