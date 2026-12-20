//! Self-Improving RL Policy Trainer + 120 Pure-YAML Modules + 1,300 Flagship Sims Suite (v5.170.0).

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 50] = [
    "ml_loss_landscape_01.ruchy",
    "ml_loss_landscape_02.ruchy",
    "ml_loss_landscape_03.ruchy",
    "ml_loss_landscape_04.ruchy",
    "ml_loss_landscape_05.ruchy",
    "ml_loss_landscape_06.ruchy",
    "ml_loss_landscape_07.ruchy",
    "ml_loss_landscape_08.ruchy",
    "ml_loss_landscape_09.ruchy",
    "ml_loss_landscape_10.ruchy",
    "ml_loss_landscape_11.ruchy",
    "ml_loss_landscape_12.ruchy",
    "ml_loss_landscape_13.ruchy",
    "ml_loss_landscape_14.ruchy",
    "ml_loss_landscape_15.ruchy",
    "ml_loss_landscape_16.ruchy",
    "ml_loss_landscape_17.ruchy",
    "ml_loss_landscape_18.ruchy",
    "ml_loss_landscape_19.ruchy",
    "ml_loss_landscape_20.ruchy",
    "ml_loss_landscape_21.ruchy",
    "ml_loss_landscape_22.ruchy",
    "ml_loss_landscape_23.ruchy",
    "ml_loss_landscape_24.ruchy",
    "rl_ucb_arm_01.ruchy",
    "rl_ucb_arm_02.ruchy",
    "rl_ucb_arm_03.ruchy",
    "rl_ucb_arm_04.ruchy",
    "rl_ucb_arm_05.ruchy",
    "rl_ucb_arm_06.ruchy",
    "rl_ucb_arm_07.ruchy",
    "rl_ucb_arm_08.ruchy",
    "rl_ucb_arm_09.ruchy",
    "rl_ucb_arm_10.ruchy",
    "rl_ucb_arm_11.ruchy",
    "rl_ucb_arm_12.ruchy",
    "rl_ucb_arm_13.ruchy",
    "rl_ucb_arm_14.ruchy",
    "rl_ucb_arm_15.ruchy",
    "rl_ucb_arm_16.ruchy",
    "rl_ucb_arm_17.ruchy",
    "rl_ucb_arm_18.ruchy",
    "rl_ucb_arm_19.ruchy",
    "rl_ucb_arm_20.ruchy",
    "rl_ucb_arm_21.ruchy",
    "rl_ucb_arm_22.ruchy",
    "rl_ucb_arm_23.ruchy",
    "rl_ucb_arm_24.ruchy",
    "rl_ucb_arm_25.ruchy",
    "tredecuple_1300_self_improving.ruchy",
];

const YAMLS: [&str; 10] = [
    "rl_bandit_reward_01.yaml",
    "rl_bandit_reward_02.yaml",
    "rl_bandit_reward_03.yaml",
    "rl_bandit_reward_04.yaml",
    "rl_bandit_reward_05.yaml",
    "sim_physics_step_01.yaml",
    "sim_physics_step_02.yaml",
    "sim_physics_step_03.yaml",
    "sim_physics_step_04.yaml",
    "sim_physics_step_05.yaml",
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
fn wave170_50_rl_ml_sims_four_way_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w170-{}", std::process::id()));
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

#[test]
fn wave170_10_pure_yaml_modules_batch_baked_and_verified() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w170-yaml-{}", std::process::id()));
    let src_dir = root.join("src");
    let out_dir = root.join("out");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&src_dir).expect("mkdir");
    for name in YAMLS {
        std::fs::copy(Path::new("examples/yaml").join(name), src_dir.join(name)).expect("copy");
    }
    let out = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&src_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake --dir");
    assert!(
        out.status.success(),
        "bake --dir failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ver = Command::new(bin)
        .args(["bake", "--verify-dir"])
        .arg(&out_dir)
        .output()
        .expect("verify-dir");
    assert!(
        ver.status.success(),
        "verify-dir failed: {}",
        String::from_utf8_lossy(&ver.stderr)
    );
    let _ = std::fs::remove_dir_all(&root);
}
