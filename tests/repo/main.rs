//! The tests that need files only the repository has (examples, documents,
//! contracts, scripts), as one program. The package leaves them out.

mod asm;
mod bundles;
mod fable52_pre_release_audit_gate;
#[path = "../common/four.rs"]
mod four;
mod m4_yaml_game_and_kernels_gate;
mod m6_aprender_fusion_llm;
mod p3_rl_policy_gate;
mod phase0_five_artifact_schema_gate;
mod phase1a_native_prove_exec_gate;
mod phase1a_ruchy_build_gate;
mod phase3_rust_schedule_bandit_gate;
mod phase4_anti_hack_rlvr_and_scorecard_gate;
mod phase4_yaml_games_and_lora_gate;
mod phase4b_yaml_attention_and_wasm_gate;
mod phase5_sealed_scorecard_and_v2_cli_gate;
mod phase5b_policy_v2_closed_loop_gate;
mod phase6_embedded_lm_and_self_play_gate;
mod phase6e_self_play_5_artifact_gate;
mod phase6f_cross_arch_5_artifact_determinism_gate;
mod programs;
mod replace_example;
mod rustc_cache;
mod tracka_fetch_scripts_self_test_gate;
mod tracka_lean_asm_check_self_test_gate;
mod tracka_metrics_and_book_scripts_self_test_gate;
mod tracka_ops_scripts_self_test_gate;
mod tracka_policy_and_corpus_scripts_self_test_gate;
mod tracka_release_scripts_self_test_gate;
mod tracka_surface_and_snapshot_self_test_gate;
mod tracka_wasm_snapshot_prove_self_test_gate;
mod vs_rust_gate;
mod wasm_direct;
mod wave1000_grand_millennial_sovereign_gate;
mod wave11_suite;
mod wave1300_dogfood_scripts_self_test_gate;
mod wave13_suite;
mod wave15_suite;
mod wave160_batch_bake_and_f32_shader_suite;
mod wave180_policy_train_dir_and_1400_suite;
mod wave18_suite;
mod wave190_sesquimillennial_1500_suite;
mod wave19_suite;
mod wave200_bicentennial_yaml_1600_suite;
mod wave20_suite;
mod wave21_suite;
mod wave22_suite;
mod wave24_suite;
mod wave25_suite;
mod wave26_suite;
mod wave27_suite;
mod wave28_suite;
mod wave29_suite;
mod wave37_suite;
mod wave38_suite;
mod wave39_suite;
mod wave40_suite;
mod wave41_suite;
mod wave42_suite;
mod wave43_suite;
mod wave44_suite;
mod wave46_suite;
mod wave47_suite;
mod wave48_suite;
mod wave49_suite;
mod wave500_quinquemillennial_5000_suite;
mod wave50_suite;
mod wave51_suite;
mod wave52_suite;
mod wave53_suite;
mod wave54_suite;
mod wave55_suite;
mod wave56_suite;
mod wave57_suite;
mod wave58_suite;
mod wave59_suite;
mod wave5_p6_p9;
mod wave5_p6_sim_matrix;
mod wave600_rl_eval_diff_and_700_yaml_suite;
mod wave60_suite;
mod wave61_suite;
mod wave62_suite;
mod wave63_suite;
mod wave64_suite;
mod wave65_suite;
mod wave66_suite;
mod wave67_suite;
mod wave68_suite;
mod wave69_suite;
mod wave6_cli_json_matrix;
mod wave6_suite;
mod wave700_bake_stats_policy_promote_and_6000_sims;
mod wave70_suite;
mod wave71_suite;
mod wave72_suite;
mod wave73_suite;
mod wave74_suite;
mod wave75_suite;
mod wave77_suite;
mod wave7_p7_p9;
mod wave7_suite;
mod wave800_millennial_1000_yaml_and_7000_sims;
mod wave8_suite;
mod wave900_threat_model_and_diet_cap_gate;
mod wave9_suite;

/// Cargo is told each program of tests, and each program its files, so a file that neither names would never run.
#[test]
fn every_file_of_tests_is_in_a_program() {
    let read = |path: &str| std::fs::read_to_string(path).expect(path);
    let named = |folder: &str, list: &str, entry: &dyn Fn(&str) -> String| {
        for file in std::fs::read_dir(folder).expect(folder) {
            let file = file
                .expect("an entry")
                .file_name()
                .into_string()
                .expect("UTF-8");
            if let Some(name) = file.strip_suffix(".rs").filter(|name| *name != "main") {
                assert!(
                    list.contains(&entry(name)),
                    "{folder}/{file} is in no program"
                );
            }
        }
    };
    named("tests", &read("Cargo.toml"), &|name| {
        format!("path = \"tests/{name}.rs\"")
    });
    for folder in ["tests/suite", "tests/repo"] {
        let main = read(&format!("{folder}/main.rs"));
        named(folder, &main, &|name| format!("\nmod {name};"));
    }
}
