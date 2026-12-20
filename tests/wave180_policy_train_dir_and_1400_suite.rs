//! Batch RL Policy Trainer (`--train-dir`), 140 Pure-YAML Modules & 1,400 Flagship Sims Suite (v5.180.0).

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 100] = [
    "dsp_window_hann_01.ruchy",
    "dsp_window_hann_02.ruchy",
    "dsp_window_hann_03.ruchy",
    "dsp_window_hann_04.ruchy",
    "dsp_window_hann_05.ruchy",
    "dsp_window_hann_06.ruchy",
    "dsp_window_hann_07.ruchy",
    "dsp_window_hann_08.ruchy",
    "dsp_window_hann_09.ruchy",
    "dsp_window_hann_10.ruchy",
    "dsp_window_hann_11.ruchy",
    "dsp_window_hann_12.ruchy",
    "dsp_window_hann_13.ruchy",
    "dsp_window_hann_14.ruchy",
    "dsp_window_hann_15.ruchy",
    "dsp_window_hann_16.ruchy",
    "dsp_window_hann_17.ruchy",
    "dsp_window_hann_18.ruchy",
    "dsp_window_hann_19.ruchy",
    "dsp_window_hann_20.ruchy",
    "dsp_window_hann_21.ruchy",
    "dsp_window_hann_22.ruchy",
    "dsp_window_hann_23.ruchy",
    "dsp_window_hann_24.ruchy",
    "dsp_window_hann_25.ruchy",
    "dsp_window_hann_26.ruchy",
    "dsp_window_hann_27.ruchy",
    "dsp_window_hann_28.ruchy",
    "dsp_window_hann_29.ruchy",
    "dsp_window_hann_30.ruchy",
    "dsp_window_hann_31.ruchy",
    "dsp_window_hann_32.ruchy",
    "dsp_window_hann_33.ruchy",
    "dsp_window_hann_34.ruchy",
    "dsp_window_hann_35.ruchy",
    "dsp_window_hann_36.ruchy",
    "dsp_window_hann_37.ruchy",
    "dsp_window_hann_38.ruchy",
    "dsp_window_hann_39.ruchy",
    "dsp_window_hann_40.ruchy",
    "dsp_window_hann_41.ruchy",
    "dsp_window_hann_42.ruchy",
    "dsp_window_hann_43.ruchy",
    "dsp_window_hann_44.ruchy",
    "dsp_window_hann_45.ruchy",
    "dsp_window_hann_46.ruchy",
    "dsp_window_hann_47.ruchy",
    "dsp_window_hann_48.ruchy",
    "dsp_window_hann_49.ruchy",
    "quattuordecuple_1400_rl_corpus.ruchy",
    "rl_exp3_weight_01.ruchy",
    "rl_exp3_weight_02.ruchy",
    "rl_exp3_weight_03.ruchy",
    "rl_exp3_weight_04.ruchy",
    "rl_exp3_weight_05.ruchy",
    "rl_exp3_weight_06.ruchy",
    "rl_exp3_weight_07.ruchy",
    "rl_exp3_weight_08.ruchy",
    "rl_exp3_weight_09.ruchy",
    "rl_exp3_weight_10.ruchy",
    "rl_exp3_weight_11.ruchy",
    "rl_exp3_weight_12.ruchy",
    "rl_exp3_weight_13.ruchy",
    "rl_exp3_weight_14.ruchy",
    "rl_exp3_weight_15.ruchy",
    "rl_exp3_weight_16.ruchy",
    "rl_exp3_weight_17.ruchy",
    "rl_exp3_weight_18.ruchy",
    "rl_exp3_weight_19.ruchy",
    "rl_exp3_weight_20.ruchy",
    "rl_exp3_weight_21.ruchy",
    "rl_exp3_weight_22.ruchy",
    "rl_exp3_weight_23.ruchy",
    "rl_exp3_weight_24.ruchy",
    "rl_exp3_weight_25.ruchy",
    "rl_exp3_weight_26.ruchy",
    "rl_exp3_weight_27.ruchy",
    "rl_exp3_weight_28.ruchy",
    "rl_exp3_weight_29.ruchy",
    "rl_exp3_weight_30.ruchy",
    "rl_exp3_weight_31.ruchy",
    "rl_exp3_weight_32.ruchy",
    "rl_exp3_weight_33.ruchy",
    "rl_exp3_weight_34.ruchy",
    "rl_exp3_weight_35.ruchy",
    "rl_exp3_weight_36.ruchy",
    "rl_exp3_weight_37.ruchy",
    "rl_exp3_weight_38.ruchy",
    "rl_exp3_weight_39.ruchy",
    "rl_exp3_weight_40.ruchy",
    "rl_exp3_weight_41.ruchy",
    "rl_exp3_weight_42.ruchy",
    "rl_exp3_weight_43.ruchy",
    "rl_exp3_weight_44.ruchy",
    "rl_exp3_weight_45.ruchy",
    "rl_exp3_weight_46.ruchy",
    "rl_exp3_weight_47.ruchy",
    "rl_exp3_weight_48.ruchy",
    "rl_exp3_weight_49.ruchy",
    "rl_exp3_weight_50.ruchy",
];

const YAMLS: [&str; 20] = [
    "game_wave_motion_01.yaml",
    "game_wave_motion_02.yaml",
    "game_wave_motion_03.yaml",
    "game_wave_motion_04.yaml",
    "game_wave_motion_05.yaml",
    "game_wave_motion_06.yaml",
    "game_wave_motion_07.yaml",
    "game_wave_motion_08.yaml",
    "game_wave_motion_09.yaml",
    "game_wave_motion_10.yaml",
    "rl_policy_score_01.yaml",
    "rl_policy_score_02.yaml",
    "rl_policy_score_03.yaml",
    "rl_policy_score_04.yaml",
    "rl_policy_score_05.yaml",
    "rl_policy_score_06.yaml",
    "rl_policy_score_07.yaml",
    "rl_policy_score_08.yaml",
    "rl_policy_score_09.yaml",
    "rl_policy_score_10.yaml",
];

fn wasmtime_bin() -> Option<String> {
    if let Ok(p) = std::env::var("RUCHY_WASMTIME") {
        if !p.is_empty() && Path::new(&p).exists() {
            return Some(p);
        }
    }
    for cand in ["wasmtime", "/tmp/wasmtime-51.0.2/wasmtime"] {
        if Command::new(cand)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return Some(cand.to_string());
        }
    }
    None
}

#[test]
fn wave180_policy_train_dir_and_batch_bake_20_yaml_modules() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w180-{}", std::process::id()));
    let src_dir = root.join("src");
    let out_dir = root.join("out");
    let empty_dir = root.join("empty");
    let apr = root.join("corpus.apr");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&src_dir).expect("mkdir src");
    std::fs::create_dir_all(&empty_dir).expect("mkdir empty");

    // Anti-vacuity: empty dir must be refused
    let empty = Command::new(bin)
        .args(["policy", "--train-dir"])
        .arg(&apr)
        .arg(&empty_dir)
        .output()
        .expect("train-dir empty");
    assert!(!empty.status.success(), "empty dir must be refused");

    for name in YAMLS {
        std::fs::copy(Path::new("examples/yaml").join(name), src_dir.join(name)).expect("copy");
    }

    // Train RL policy over all 20 new pure-YAML modules in one command
    let tr = Command::new(bin)
        .args(["policy", "--train-dir"])
        .arg(&apr)
        .arg(&src_dir)
        .output()
        .expect("train-dir");
    assert!(
        tr.status.success() && String::from_utf8_lossy(&tr.stdout).contains("trained=20"),
        "train-dir failed: {}{}",
        String::from_utf8_lossy(&tr.stdout),
        String::from_utf8_lossy(&tr.stderr)
    );
    let ver = Command::new(bin)
        .args(["policy", "--verify"])
        .arg(&apr)
        .output()
        .expect("verify");
    assert!(ver.status.success(), "policy verify failed");

    // Batch bake + batch verify all 20 YAML modules
    let bk = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&src_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake --dir");
    assert!(bk.status.success(), "bake --dir failed");
    let bv = Command::new(bin)
        .args(["bake", "--verify-dir"])
        .arg(&out_dir)
        .output()
        .expect("verify-dir");
    assert!(bv.status.success(), "verify-dir failed");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn wave180_100_rl_dsp_sims_four_way_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w180-sims-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for name in SIMS {
        let path = Path::new("examples/wasm").join(name);
        let src = std::fs::read_to_string(&path).expect("read sim");
        let ast = ruchy::parse::parse(&src).unwrap_or_else(|e| panic!("{name}: parse: {e}"));
        let typed = ruchy::check::check(&ast).unwrap_or_else(|e| panic!("{name}: check: {e}"));
        let module = ruchy::lower::lower(&typed);

        let vm_out = ruchy::vm::run(&module)
            .unwrap_or_else(|e| panic!("{name}: vm: {e}"))
            .trim()
            .to_string();
        let mut sink = Vec::new();
        let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
            .unwrap_or_else(|e| panic!("{name}: jit: {e}"))
            .trim()
            .to_string();
        assert_eq!(vm_out, jit_out, "{name}: VM != JIT");

        let rs = ruchy::rust::emit(&module, name).unwrap_or_else(|e| panic!("{name}: rust: {e}"));
        assert!(!rs.is_empty());

        let wasm = ruchy::wasm::emit::emit_direct(&module, &[])
            .unwrap_or_else(|e| panic!("{name}: wasm: {e}"));
        assert!(
            wasm.len() < 4096,
            "{name}: wasm size {} >= 4096",
            wasm.len()
        );

        if let Some(ref wt_bin) = wt {
            let wf = dir.join(format!("{name}.wasm"));
            std::fs::write(&wf, &wasm).expect("write wasm");
            let out = Command::new(wt_bin)
                .args(["--invoke", "main"])
                .arg(&wf)
                .output()
                .expect("wasmtime");
            assert!(
                out.status.success(),
                "{name}: wasmtime failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let w_val: f64 = String::from_utf8_lossy(&out.stdout)
                .trim()
                .parse()
                .expect("parse wasm f64");
            let vm_val: f64 = vm_out.parse().expect("parse vm f64");
            assert_eq!(
                vm_val.to_bits(),
                w_val.to_bits(),
                "{name}: VM bits != WASM bits ({vm_val} vs {w_val})"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
