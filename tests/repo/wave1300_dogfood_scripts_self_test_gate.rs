//! Self-Testing PAIML Dogfood & Verifier Scripts Gate (v5.1300.0).

use std::process::Command;

fn assert_ruchy_script_passes(rscript: &str) {
    let bin = env!("CARGO_BIN_EXE_ruchy");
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

macro_rules! wave1300_ruchy_script_gate {
    ($($name:ident => $path:literal),+ $(,)?) => {
        $(
            #[test]
            fn $name() {
                assert_ruchy_script_passes($path);
            }
        )+
    };
}

#[test]
fn wave1300_all_paiml_dogfood_and_verifier_scripts_pass_syntax_and_self_test() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    for script in [
        "scripts/check-paiml-versions.sh",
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

wave1300_ruchy_script_gate! {
    wave1300_wasm32_build => "scripts/wasm32-build.ruchy",
    wave1300_verify_vs_rust => "scripts/verify-vs-rust.ruchy",
    wave1300_probar_wasm_smoke => "scripts/probar-wasm-smoke.ruchy",
    wave1300_verify_loc_budget => "scripts/verify-loc-budget.ruchy",
    wave1300_dogfood_gates => "scripts/dogfood-gates.ruchy",
    wave1300_verify_sh_count_ratchet => "scripts/verify-sh-count-ratchet.ruchy",
    wave1300_verify_tutorials => "scripts/verify-tutorials.ruchy",
    wave1300_verify_vs_rust_speedup => "scripts/verify-vs-rust-speedup.ruchy",
    wave1300_verify_self_play_scorecard => "scripts/verify-self-play-scorecard.ruchy",
    wave1300_bench_vs_rust_hot => "scripts/bench-vs-rust-hot.ruchy",
    wave1300_verify_readme_shacl => "scripts/verify-readme-shacl.ruchy",
    wave1300_verify_lang_next_corpus => "scripts/verify-lang-next-corpus.ruchy",
    wave1300_verify_release_caps_ratchet => "scripts/verify-release-caps-ratchet.ruchy",
    wave1300_verify_getting_started_3steps => "scripts/verify-getting-started-3steps.ruchy",
    wave1300_verify_ptx_timing_receipts => "scripts/verify-ptx-timing-receipts.ruchy",
    wave1300_verify_r3_r4_r5_frozen => "scripts/verify-r3-r4-r5-frozen.ruchy",
    wave1300_verify_tdg_hotspots => "scripts/verify-tdg-hotspots.ruchy",
    wave1300_verify_det_math_reference => "scripts/verify-det-math-reference.ruchy",
    wave1300_verify_sealed_eval_scorecard => "scripts/verify-sealed-eval-scorecard.ruchy",
    wave1300_verify_lambda_runtime_demo => "scripts/verify-lambda-runtime-demo.ruchy",
    wave1300_verify_replace_definition_search => "scripts/verify-replace-definition-search.ruchy",
    wave1300_verify_self_check_browser_demo => "scripts/verify-self-check-browser-demo.ruchy",
    wave1300_verify_judge_ptx_parity => "scripts/verify-judge-ptx-parity.ruchy",
    wave1300_verify_aprender_hot_kernels => "scripts/verify-aprender-hot-kernels.ruchy",
    wave1300_verify_apr_v2_f64_codec => "scripts/verify-apr-v2-f64-codec.ruchy",
    wave1300_verify_build_cost_r13 => "scripts/verify-build-cost-r13.ruchy",
    wave1300_verify_qwen4_35b_scale_validator => "scripts/verify-qwen4-35b-scale-validator.ruchy",
    wave1300_verify_neuro_symbolic_oracle => "scripts/verify-neuro-symbolic-oracle.ruchy",
    wave1300_verify_aprender_leaves_audit => "scripts/verify-aprender-leaves-audit.ruchy",
    wave1300_verify_cot_selfplay_pipeline => "scripts/verify-cot-selfplay-pipeline.ruchy",
    wave1300_verify_type_depth_guard_demo => "scripts/verify-type-depth-guard-demo.ruchy",
    wave1300_verify_lang_next_compiler_demo => "scripts/verify-lang-next-compiler-demo.ruchy",
    wave1300_verify_diet_spec_ledger => "scripts/verify-diet-spec-ledger.ruchy",
    wave1300_verify_error_oracle_demo => "scripts/verify-error-oracle-demo.ruchy",
    wave1300_verify_fin_bound_witness_demo => "scripts/verify-fin-bound-witness-demo.ruchy",
    wave1300_verify_lean_proof_obligations => "scripts/verify-lean-proof-obligations.ruchy",
    wave1300_validate_ruchy_book => "scripts/validate-ruchy-book.ruchy",
    wave1300_build_pages => "scripts/build-pages.ruchy",
    wave1300_check_emitted => "scripts/check-emitted.ruchy",
    wave1300_record_metric => "scripts/record-metric.ruchy",
    wave1300_book_corpus => "scripts/book-corpus.ruchy",
    wave1300_check_caps => "scripts/check-caps.ruchy",
    wave1300_check_double_build => "scripts/check-double-build.ruchy",
    wave1300_check_paiml_versions => "scripts/check-paiml-versions.ruchy",
    wave1300_examples => "scripts/examples.ruchy",
    wave1300_file_ticket => "scripts/file-ticket.ruchy",
    wave1300_lint_no_nightly_binary => "scripts/lint-no-nightly-binary.ruchy",
    wave1300_measure_caps => "scripts/measure-caps.ruchy",
    wave1300_measure_ci_time => "scripts/measure-ci-time.ruchy",
    wave1300_release_policy => "scripts/release-policy.ruchy",
    wave1300_release_check => "scripts/release-check.ruchy",
    wave1300_rustc_cache => "scripts/rustc-cache.ruchy",
    wave1300_binary_snapshot => "scripts/binary_snapshot.ruchy",
    wave1300_binary_snapshot_fresh => "scripts/binary_snapshot_fresh.ruchy",
    wave1300_binary_snapshot_test => "scripts/binary_snapshot_test.ruchy",
    wave1300_deploy_cadence_gate => "scripts/deploy-cadence-gate.ruchy",
    wave1300_export_hf_bundle => "scripts/export-hf-bundle.ruchy",
    wave1300_publish_crates => "scripts/publish-crates.ruchy",
    wave1300_bench_vs_rust_c_verify => "bench/vs_rust_c/verify.ruchy",
    wave1300_file_ticket_test => "scripts/tests/file-ticket_test.ruchy",
    wave1300_prelude_surface => "prelude/surface.ruchy",
    wave1300_fleet_verify_no_bare_ruchy => "scripts/fleet/verify-no-bare-ruchy.ruchy",
    wave1300_fleet_verify_ruchy4_isolation => "scripts/fleet/verify-ruchy4-isolation.ruchy",
    wave1300_fleet_check_no_zero_byte_models => "scripts/fleet/check-no-zero-byte-models.ruchy",
    wave1300_readme_mutation_pmat_254 => "docs/audits/readme-mutation-PMAT-254.ruchy",
    wave1300_prove_ruchy_5 => "examples/prove/prove-ruchy-5.ruchy",
    wave1300_wasm_build => "wasm/build.ruchy",
    wave1300_lean_asm_arm64_check => "lean/asm/arm64/check.ruchy",
    wave1300_lean_asm_x86_64_check => "lean/asm/x86_64/check.ruchy",
}
