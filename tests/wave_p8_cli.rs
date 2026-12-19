//! Wave v5.7.0 Pillar 8: `ruchy test --format json` and `ruchy bench`.

use ruchy::cli::run;

fn run_cli(args: &[&str]) -> (u8, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, &mut out, &mut err);
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

#[test]
fn test_format_json_reports_pass_and_fail_counts() {
    let dir = std::env::temp_dir().join(format!("ruchy_p8_test_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("t.ruchy");
    std::fs::write(
        &file,
        "def test_ok : Bool := 2 + 2 == 4\ndef test_bad : Bool := 2 + 2 == 5\ndef main : Int := 0\n",
    )
    .unwrap();
    let path = file.to_str().unwrap();
    let (code, out, err) = run_cli(&["test", "--format", "json", path]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        code, 3,
        "expected FAULTED exit code on failing test; err={err}"
    );
    assert!(
        out.contains(r#""ok":false"#)
            && out.contains(r#""passed":1"#)
            && out.contains(r#""failed":1"#)
            && out.contains(r#""name":"test_ok""#)
            && out.contains(r#""name":"test_bad""#),
        "unexpected json test output: {out}"
    );
}

#[test]
fn bench_runs_vm_and_jit_with_parity_in_text_and_json() {
    let dir = std::env::temp_dir().join(format!("ruchy_p8_bench_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("b.ruchy");
    std::fs::write(
        &file,
        "def fib (n : Int) : Int := if n <= 1 then n else fib (n - 1) + fib (n - 2)\ndef main : Int := fib 12\n",
    )
    .unwrap();
    let path = file.to_str().unwrap();

    let (code, out, err) = run_cli(&["bench", "--runs", "3", path]);
    assert_eq!(code, 0, "bench text failed: {err}");
    assert!(
        out.contains("vm:") && out.contains("jit:") && out.contains("parity: ok"),
        "unexpected bench text output: {out}"
    );

    let (code_j, out_j, err_j) = run_cli(&["bench", "--runs=3", "--format=json", path]);
    assert_eq!(code_j, 0, "bench json failed: {err_j}");
    assert!(
        out_j.contains(r#""runs":3"#)
            && out_j.contains(r#""vm_median_ms":"#)
            && out_j.contains(r#""jit_median_ms":"#)
            && out_j.contains(r#""parity":true"#),
        "unexpected bench json output: {out_j}"
    );

    let (code_h, out_h, _) = run_cli(&["bench", "--help"]);
    assert_eq!(code_h, 0);
    assert!(out_h.contains("usage: ruchy bench"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bench_rust_flag_compares_vm_jit_and_transpiled_rust_with_parity() {
    let dir = std::env::temp_dir().join(format!("ruchy_w2p8_rust_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("b.ruchy");
    std::fs::write(
        &file,
        "def fib (n : Int) : Int := if n <= 1 then n else fib (n - 1) + fib (n - 2)\ndef main : Int := fib 12\n",
    )
    .unwrap();
    let path = file.to_str().unwrap();

    let (code, out, err) = run_cli(&["bench", "--runs", "3", "--rust", path]);
    assert_eq!(code, 0, "bench --rust failed: {err}");
    assert!(
        out.contains("vm:")
            && out.contains("jit:")
            && out.contains("rust:")
            && out.contains("parity: ok"),
        "unexpected bench --rust text output: {out}"
    );

    let (code_j, out_j, err_j) = run_cli(&["bench", "--runs=3", "--rust", "--format=json", path]);
    assert_eq!(code_j, 0, "bench --rust json failed: {err_j}");
    assert!(
        out_j.contains(r#""rust_median_ms":"#)
            && out_j.contains(r#""rust_speedup":"#)
            && out_j.contains(r#""parity":true"#),
        "unexpected bench --rust json output: {out_j}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_format_json_includes_functions_and_obligations_counts() {
    let dir = std::env::temp_dir().join(format!("ruchy_w3p8_chk_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("c.ruchy");
    std::fs::write(
        &file,
        "def inc (x : Int) : Int := x + 1\ndef main : Int := inc 41\n",
    )
    .unwrap();
    let path = file.to_str().unwrap();
    let (code, out, err) = run_cli(&["check", "--format", "json", path]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(code, 0, "check --format json failed: {err}");
    assert!(
        out.contains(r#""ok":true"#)
            && out.contains(r#""functions":2"#)
            && out.contains(r#""obligations":1"#),
        "unexpected check json output: {out}"
    );
}
