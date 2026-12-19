//! Wave 4 Pillar 6: Cross-skin parity (`.ruchy`, `.yaml`, `.en`) verifying
//! identical VM, JIT, obligation counts, and CLI JSON output across skins.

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
fn terse_yaml_and_english_skins_produce_identical_execution_and_obligations() {
    let dir = std::env::temp_dir().join(format!("ruchy_w4p6_skins_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);

    let terse = dir.join("prog.ruchy");
    std::fs::write(
        &terse,
        "def add (a : Int) (b : Int) : Int := a + b\ndef main : Int := add 20 22\n",
    )
    .unwrap();

    let yaml = dir.join("prog.yaml");
    std::fs::write(
        &yaml,
        "def: add\nargs:\n  a: Int\n  b: Int\nreturns: Int\nbody: a + b\n---\ndef: main\nreturns: Int\nbody: add 20 22\n",
    )
    .unwrap();

    let english = dir.join("prog.en");
    std::fs::write(
        &english,
        "define add taking a as Int and b as Int giving Int as a plus b\ndefine main giving Int as add of 20 and 22\n",
    )
    .unwrap();

    for path in [&terse, &yaml, &english] {
        let p = path.to_str().unwrap();
        let (c_vm, out_vm, err_vm) = run_cli(&["run", "--engine", "vm", p]);
        assert_eq!(c_vm, 0, "vm failed for {p}: {err_vm}");
        assert_eq!(out_vm.trim(), "42", "vm output mismatch for {p}");

        let (c_jit, out_jit, err_jit) = run_cli(&["run", "--engine", "jit", p]);
        assert_eq!(c_jit, 0, "jit failed for {p}: {err_jit}");
        assert_eq!(out_jit.trim(), "42", "jit output mismatch for {p}");

        let (c_pr, out_pr, err_pr) = run_cli(&["prove", "--format", "json", p]);
        assert_eq!(c_pr, 0, "prove json failed for {p}: {err_pr}");
        assert!(
            out_pr.contains(r#""total":1"#) && out_pr.contains(r#""checked_count":1"#),
            "prove json summary mismatch for {p}: {out_pr}"
        );
    }

    // Verify `wasm --direct --format json` works cleanly on terse program
    let (c_w, out_w, err_w) = run_cli(&[
        "wasm",
        "--direct",
        "--format",
        "json",
        "--export",
        "add",
        terse.to_str().unwrap(),
    ]);
    assert_eq!(c_w, 0, "wasm --direct --format json failed: {err_w}");
    assert!(
        out_w.contains(r#""wasi_imports":0"#)
            && out_w.contains(r#""bytes":"#)
            && out_w.contains(r#""exports":["main","add"]"#),
        "unexpected wasm --direct json output: {out_w}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
