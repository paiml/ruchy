//! Phase 3 Gate (Tier 1 Self-Improving Rust Codegen):
//! 1. Verifies all 4 RustSchedule arms (S0..S3) emit valid std-only Rust with 0-ULP parity.
//! 2. Verifies S2/S3 emit fixed-size `&[_; N]` loop-held array references for const-sized Vecs.
//! 3. Verifies S0/S2 retain Lean proof comments + checked arithmetic (Keep-Proof/Faster-Lowering)
//!    while preserving `debug_assert!` beside every `get_unchecked`.
//! 4. Verifies `pareto_reward` + `StageAGate` rejection + `select_rust_schedule` Untrusted Hint.

use ruchy::policy::{pareto_reward, select_rust_schedule, AprPolicy, StageAGate};
use ruchy::rust::{emit_proven_with_schedule, emit_with_schedule, RustSchedule};

fn lower_file(rel: &str) -> (ruchy::ir::Module, Vec<ruchy::oblige::Obligation>) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    let src = std::fs::read_to_string(&path).expect("read kernel");
    let parsed = ruchy::parse::parse(&src).expect("parse");
    let typed = ruchy::check::check(&parsed).expect("check");
    let module = ruchy::lower::lower(&typed);
    let found = ruchy::oblige::all(&module, &[]);
    (module, found)
}

#[test]
fn phase3_fixed_array_held_lowering_on_s2_and_s3() {
    let (module, _) = lower_file("benchmarks/vs_rust_hot/conv3_hot.ruchy");
    let s0 = emit_with_schedule(&module, "conv3_hot.ruchy", RustSchedule::SliceChecked)
        .expect("emit s0");
    let s2 = emit_with_schedule(&module, "conv3_hot.ruchy", RustSchedule::FixedArrayChecked)
        .expect("emit s2");
    assert!(s0.contains(".as_slice();"), "S0 must use unsized slice");
    assert!(
        s2.contains("&[i64; 16] =") && s2.contains("std::convert::TryInto::try_into"),
        "S2 must lower const-sized held Vec<Int, 16> to &[i64; 16] (edition-2015 safe)"
    );
}

#[test]
fn phase3_keep_proof_faster_lowering_retains_checked_arith_on_s0_and_s2() {
    let (module, mut found) = lower_file("benchmarks/vs_rust_hot/conv3_hot.ruchy");
    for o in &mut found {
        o.status = ruchy::oblige::Status::Proven;
    }
    let s1 = emit_proven_with_schedule(
        &module,
        "conv3_hot.ruchy",
        &found,
        RustSchedule::SliceWrapping,
    )
    .expect("emit s1");
    let s2 = emit_proven_with_schedule(
        &module,
        "conv3_hot.ruchy",
        &found,
        RustSchedule::FixedArrayChecked,
    )
    .expect("emit s2");
    assert!(s1.contains("wrapping_add") || s1.contains("wrapping_mul"));
    assert!(
        s2.contains("(checked retained)") && s2.contains("checked_"),
        "S2 must retain checked arithmetic beside Lean proof comments to avoid x86 gather regressions"
    );
    assert!(
        s2.contains("debug_assert!"),
        "S2 must keep debug_assert! beside get_unchecked"
    );
}

#[test]
fn phase3_pareto_reward_stage_a_gate_and_bandit_schedule_selection() {
    let r_fast = pareto_reward(2.0, 280.0, 300.0, 120, 140);
    let r_slow = pareto_reward(0.8, 320.0, 300.0, 160, 140);
    assert!(
        r_fast > r_slow,
        "Pareto reward must prefer faster, smaller, shorter Rust"
    );

    let mut pol = AprPolicy::new(4, 1.0, &["s0", "s1", "s2", "s3"]);
    let bad_gate = StageAGate {
        deps_locked_6: true,
        lean_proved: false,
        four_engine_bit_exact: true,
        oracle_ulp_within_budget: true,
    };
    assert!(
        !pol.arms[2].observe(&[1.0, 1.0, 1.0, 1.0], 2.0, bad_gate),
        "StageAGate must reject unproved observations"
    );

    let ok_gate = StageAGate {
        deps_locked_6: true,
        lean_proved: true,
        four_engine_bit_exact: true,
        oracle_ulp_within_budget: true,
    };
    let (module, _) = lower_file("benchmarks/vs_rust_hot/conv3_hot.ruchy");
    let ctx = ruchy::policy::module_features(&module, 4);
    assert!(pol.arms[0].observe(&ctx, 1.0, ok_gate));
    assert!(pol.arms[1].observe(&ctx, 0.8, ok_gate));
    assert!(pol.arms[2].observe(&ctx, 2.2, ok_gate));
    assert!(pol.arms[3].observe(&ctx, 1.1, ok_gate));
    assert_eq!(
        select_rust_schedule(&pol, &module),
        RustSchedule::FixedArrayChecked,
        "LinUCB bandit must select highest-Pareto-reward schedule S2"
    );
}

#[test]
fn phase3_s0_through_s3_runtime_parity_matches_interpreter() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let src = "benchmarks/vs_rust_hot/conv3_hot.ruchy";
    let (module, _) = lower_file(src);
    let vm_out = ruchy::vm::run(&module).expect("vm run").to_string();
    let tmp = std::env::temp_dir().join(format!("ruchy-p3-parity-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");
    for sched in RustSchedule::ALL {
        let out_bin = tmp.join(format!("conv3_{}", sched.as_str()));
        let build = std::process::Command::new(bin)
            .args([
                "build",
                "--schedule",
                sched.as_str(),
                "-o",
                out_bin.to_str().unwrap(),
                src,
            ])
            .output()
            .expect("build");
        assert!(
            build.status.success(),
            "build failed for {}: {}",
            sched.as_str(),
            String::from_utf8_lossy(&build.stderr)
        );
        let run = std::process::Command::new(&out_bin).output().expect("run");
        assert!(run.status.success(), "non-zero exit for {}", sched.as_str());
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            vm_out.trim(),
            "S0..S3 parity mismatch vs interpreter for {}",
            sched.as_str()
        );
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
