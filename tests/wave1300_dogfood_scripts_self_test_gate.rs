//! Self-Testing PAIML Dogfood & Verifier Scripts Gate (v5.1300.0).

use std::process::Command;

#[test]
fn wave1300_all_paiml_dogfood_and_verifier_scripts_pass_syntax_and_self_test() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    for script in [
        "scripts/check-paiml-versions.sh",
        "scripts/deploy-cadence-gate.sh",
        "scripts/export-hf-bundle.sh",
        "scripts/dogfood-gates.sh",
        "scripts/probar-wasm-smoke.sh",
        "scripts/verify-readme-shacl.sh",
        "scripts/verify-loc-budget.sh",
        "scripts/check-caps.sh",
        "scripts/verify-self-play-scorecard.sh",
        "scripts/build-pages.sh",
        "scripts/verify-tutorials.sh",
        "scripts/verify-vs-rust.sh",
        "scripts/bench-vs-rust-hot.sh",
        "scripts/verify-vs-rust-speedup.sh",
    ] {
        let syn = Command::new("bash")
            .args(["-n", script])
            .output()
            .expect("bash -n");
        assert!(
            syn.status.success(),
            "bash -n {script} failed: {}",
            String::from_utf8_lossy(&syn.stderr)
        );
        let st = Command::new("bash")
            .args([script, "--self-test"])
            .env("RUCHY", bin)
            .output()
            .expect("script --self-test");
        assert!(
            st.status.success(),
            "{script} --self-test failed: stdout={} stderr={}",
            String::from_utf8_lossy(&st.stdout),
            String::from_utf8_lossy(&st.stderr)
        );
    }
}
