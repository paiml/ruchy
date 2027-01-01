//! Self-Testing PAIML Dogfood & Verifier Scripts Gate (v5.1300.0).

use std::process::Command;

#[test]
fn wave1300_all_paiml_dogfood_and_verifier_scripts_pass_syntax_and_self_test() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    for script in [
        "scripts/check-paiml-versions.sh",
        "scripts/deploy-cadence-gate.sh",
        "scripts/export-hf-bundle.sh",
        "scripts/check-caps.sh",
        "scripts/build-pages.sh",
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

    for rscript in [
        "scripts/wasm32-build.ruchy",
        "scripts/verify-vs-rust.ruchy",
        "scripts/probar-wasm-smoke.ruchy",
        "scripts/verify-loc-budget.ruchy",
        "scripts/dogfood-gates.ruchy",
        "scripts/verify-sh-count-ratchet.ruchy",
        "scripts/verify-tutorials.ruchy",
        "scripts/verify-vs-rust-speedup.ruchy",
        "scripts/verify-self-play-scorecard.ruchy",
        "scripts/bench-vs-rust-hot.ruchy",
        "scripts/verify-readme-shacl.ruchy",
        "scripts/verify-lang-next-corpus.ruchy",
        "scripts/verify-release-caps-ratchet.ruchy",
        "scripts/verify-getting-started-3steps.ruchy",
        "scripts/verify-ptx-timing-receipts.ruchy",
        "scripts/verify-r3-r4-r5-frozen.ruchy",
        "scripts/verify-tdg-hotspots.ruchy",
        "scripts/verify-det-math-reference.ruchy",
        "scripts/verify-sealed-eval-scorecard.ruchy",
        "scripts/verify-lambda-runtime-demo.ruchy",
        "scripts/verify-replace-definition-search.ruchy",
        "scripts/verify-self-check-browser-demo.ruchy",
        "scripts/verify-judge-ptx-parity.ruchy",
        "scripts/verify-aprender-hot-kernels.ruchy",
        "scripts/verify-apr-v2-f64-codec.ruchy",
        "scripts/verify-build-cost-r13.ruchy",
        "scripts/verify-qwen4-35b-scale-validator.ruchy",
        "scripts/verify-neuro-symbolic-oracle.ruchy",
        "scripts/verify-aprender-leaves-audit.ruchy",
        "scripts/verify-cot-selfplay-pipeline.ruchy",
    ] {
        let chk = Command::new(bin)
            .args(["check", rscript])
            .output()
            .expect("ruchy check");
        assert!(
            chk.status.success(),
            "ruchy check {rscript} failed: stdout={} stderr={}",
            String::from_utf8_lossy(&chk.stdout),
            String::from_utf8_lossy(&chk.stderr)
        );
        let st = Command::new(bin)
            .args(["run", rscript, "--", "--self-test"])
            .env("RUCHY", bin)
            .output()
            .expect("ruchy run --self-test");
        assert!(
            st.status.success(),
            "ruchy run {rscript} -- --self-test failed: stdout={} stderr={}",
            String::from_utf8_lossy(&st.stdout),
            String::from_utf8_lossy(&st.stderr)
        );
    }

    let ratchet = Command::new(bin)
        .args(["run", "scripts/verify-sh-count-ratchet.ruchy"])
        .output()
        .expect("verify-sh-count-ratchet.ruchy");
    assert!(
        ratchet.status.success(),
        "verify-sh-count-ratchet.ruchy failed: stdout={} stderr={}",
        String::from_utf8_lossy(&ratchet.stdout),
        String::from_utf8_lossy(&ratchet.stderr)
    );
}
