//! OCTOCENTENNIAL 800-Flagship-Sim Milestone Suite (Waves 106-110, v5.110.0):
//! - Native deterministic `nearest_f64` (0x9e) & `copysign_f64` (0xa6) — completing the
//!   entire WebAssembly 1.0 MVP floating-point hardware instruction set!
//! - 50 new `< 4 KiB` zero-WASI sims reaching **801** `.ruchy` flagship sims total!
//! - 5 new pure-YAML flagship modules (30 total pure-YAML provable games & ML kernels)
//!   verified with `ruchy bake --verify`.

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 50] = [
    "bank_fx_pip_round.ruchy",
    "bank_round_ledger.ruchy",
    "bank_tax_bracket.ruchy",
    "earth_coriolis_ross.ruchy",
    "earth_dew_point_mag.ruchy",
    "earth_heat_index.ruchy",
    "earth_lapse_rate_t.ruchy",
    "earth_snell_seismic.ruchy",
    "earth_solar_zenith.ruchy",
    "earth_tide_harmonic.ruchy",
    "earth_tsunami_speed.ruchy",
    "earth_wind_chill.ruchy",
    "elec_boost_conv_v.ruchy",
    "elec_buck_conv_v.ruchy",
    "elec_diode_shockley.ruchy",
    "elec_lc_tank_freq.ruchy",
    "elec_mosfet_ids.ruchy",
    "elec_opamp_slew.ruchy",
    "elec_pcb_trace_r.ruchy",
    "elec_rc_lowpass_db.ruchy",
    "elec_thermal_junc.ruchy",
    "elec_wheatstone_v.ruchy",
    "med_bmi_bsa_most.ruchy",
    "med_ecg_qt_bazett.ruchy",
    "med_egfr_ckd_epi.ruchy",
    "med_half_life_wash.ruchy",
    "med_hill_dose_resp.ruchy",
    "med_mean_art_press.ruchy",
    "med_oxygen_dissoc.ruchy",
    "med_pk_one_comp.ruchy",
    "med_pk_two_comp.ruchy",
    "med_windkessel_bp.ruchy",
    "octocentennial_800_omega.ruchy",
    "qc_bell_chsh_corr.ruchy",
    "qc_bloch_fidelity.ruchy",
    "qc_depolar_noise.ruchy",
    "qc_grover_amp.ruchy",
    "qc_hadamard_prob.ruchy",
    "qc_phase_kickback.ruchy",
    "qc_rx_gate_amp.ruchy",
    "qc_ry_gate_amp.ruchy",
    "qc_t1_t2_decohere.ruchy",
    "qc_vqe_ansatz_e.ruchy",
    "sig_a_law_compand.ruchy",
    "sig_deadzone_ctrl.ruchy",
    "sig_hysteresis_cmp.ruchy",
    "sig_mu_law_compand.ruchy",
    "sig_quant_mid_tread.ruchy",
    "sig_sign_bit_agc.ruchy",
    "sig_zero_cross_cnt.ruchy",
];

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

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
fn wave110_octocentennial_50_sims_4way_parity_and_800_milestone() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-wave110-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);

    for name in SIMS {
        let path = Path::new("examples/wasm").join(name);
        let src = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let ast = ruchy::parse::parse(&src).unwrap_or_else(|e| panic!("parse {name}: {e}"));
        let typed = ruchy::check::check(&ast).unwrap_or_else(|e| panic!("check {name}: {e}"));
        let module = ruchy::lower::lower(&typed);

        let vm_out = ruchy::vm::run(&module)
            .unwrap_or_else(|e| panic!("vm {name}: {e}"))
            .trim()
            .to_string();
        let mut sink = Vec::new();
        let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
            .unwrap_or_else(|e| panic!("jit {name}: {e}"))
            .trim()
            .to_string();
        assert_eq!(vm_out, jit_out, "{name}: VM != JIT");

        let rs = ruchy::rust::emit(&module, name).unwrap_or_else(|e| panic!("rust {name}: {e}"));
        assert!(!rs.is_empty(), "{name}: empty rust");

        let wasm = ruchy::wasm::emit::emit_direct(&module, &[])
            .unwrap_or_else(|e| panic!("wasm {name}: {e}"));
        assert!(
            wasm.len() < 4096,
            "{name}: wasm {} bytes >= 4096",
            wasm.len()
        );

        if let Some(ref wt_bin) = wt {
            let wp = dir.join(format!("{name}.wasm"));
            std::fs::write(&wp, &wasm).expect("write wasm");
            let out = Command::new(wt_bin)
                .args(["--invoke", "main"])
                .arg(&wp)
                .output()
                .expect("run wasmtime");
            assert!(
                out.status.success(),
                "{name}: wasmtime failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let got = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let vm_f: f64 = vm_out.parse().expect("vm f64");
            let wt_f: f64 = got.parse().expect("wasmtime f64");
            assert!(vm_f.is_finite(), "{name}: non-finite {vm_f}");
            assert_eq!(
                vm_f.to_bits(),
                wt_f.to_bits(),
                "{name}: VM ({vm_f}) != WASM ({wt_f})"
            );
        } else if std::env::var("RUCHY_REQUIRE_WASMTIME").as_deref() == Ok("1") {
            panic!("RUCHY_REQUIRE_WASMTIME=1 but wasmtime not found");
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
    let total = std::fs::read_dir("examples/wasm")
        .expect("read_dir")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "ruchy"))
        .count();
    assert!(total >= 800, "expected >= 800 flagship sims, found {total}");
}

#[test]
fn wave110_5_new_yaml_modules_30_total_bake_and_verify() {
    let dir = std::env::temp_dir().join(format!("ruchy-wave110-yaml-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for rel in [
        "examples/yaml/kernel_round_quant_nf4.yaml",
        "examples/yaml/kernel_kl_rlhf.yaml",
        "examples/yaml/kernel_gqa_score.yaml",
        "examples/yaml/space_invaders_game.yaml",
        "examples/yaml/pinball_flipper_game.yaml",
    ] {
        let stem = Path::new(rel).file_stem().unwrap().to_str().unwrap();
        let out_dir = dir.join(stem);
        let bake = Command::new(bin())
            .args(["bake", rel, "--out"])
            .arg(&out_dir)
            .output()
            .expect("run bake");
        assert!(
            bake.status.success(),
            "{rel}: bake failed: {}",
            String::from_utf8_lossy(&bake.stderr)
        );
        let verify = Command::new(bin())
            .args(["bake", "--verify"])
            .arg(&out_dir)
            .output()
            .expect("run bake --verify");
        assert!(
            verify.status.success(),
            "{rel}: bake --verify failed: {}",
            String::from_utf8_lossy(&verify.stderr)
        );
        let wasm_bytes = std::fs::read(out_dir.join(format!("{stem}.wasm"))).expect("read wasm");
        assert!(
            wasm_bytes.len() < 4096,
            "{rel}: baked wasm {} >= 4096",
            wasm_bytes.len()
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
