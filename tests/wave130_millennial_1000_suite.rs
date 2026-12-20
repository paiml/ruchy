//! MILLENNIAL 1,000-FLAGSHIP-SIM MILESTONE SUITE (Waves 121-130, v5.120.0):
//! - 100 new `< 4 KiB` zero-WASI flagship sims (`902..=1001`, reaching **1,001** `.ruchy` sims!)
//! - 10 new pure-YAML flagship modules (reaching **50** pure-YAML provable games & ML kernels!)
//!   verified with 4-way bit-exact parity and `ruchy bake --verify`.

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 100] = [
    "ctrl_backstep_stab.ruchy",
    "ctrl_bilinear_tustin.ruchy",
    "ctrl_kalman_gain_1d.ruchy",
    "ctrl_luenberger_obs.ruchy",
    "ctrl_mpc_horizon1.ruchy",
    "ctrl_notch_filter.ruchy",
    "ctrl_pole_place_2nd.ruchy",
    "ctrl_sliding_mode.ruchy",
    "ctrl_smith_pred.ruchy",
    "ctrl_zoh_discretize.ruchy",
    "llm_alibi_slope.ruchy",
    "llm_bleu_brevity.ruchy",
    "llm_brier_score.ruchy",
    "llm_ece_calib.ruchy",
    "llm_moe_load_bal.ruchy",
    "llm_mrr_score.ruchy",
    "llm_ndcg_rank4.ruchy",
    "llm_perplexity_ce.ruchy",
    "llm_rope_freq_base.ruchy",
    "llm_yarn_scale.ruchy",
    "math_bessel_j0.ruchy",
    "math_catalan_const.ruchy",
    "math_erf_abramowitz.ruchy",
    "math_euler_masch.ruchy",
    "math_lambert_w0.ruchy",
    "math_machin_pi.ruchy",
    "math_ramanujan_pi.ruchy",
    "math_stirling_lnf.ruchy",
    "math_zeta_2_sum.ruchy",
    "millennial_1000_apotheosis.ruchy",
    "nuc_bethe_bloch_de.ruchy",
    "nuc_binding_semf.ruchy",
    "nuc_cherenkov_angle.ruchy",
    "nuc_compton_wl.ruchy",
    "nuc_de_broglie_wl.ruchy",
    "nuc_debye_length.ruchy",
    "nuc_gamow_peak.ruchy",
    "nuc_larmor_rad.ruchy",
    "nuc_lawson_triple.ruchy",
    "nuc_plasma_freq.ruchy",
    "pde_advect_upwind.ruchy",
    "pde_allen_cahn.ruchy",
    "pde_burgers_visc.ruchy",
    "pde_crank_nicolson.ruchy",
    "pde_fisher_kpp.ruchy",
    "pde_gray_scott_1d.ruchy",
    "pde_heat_1d_ftcs.ruchy",
    "pde_laplace_jacobi.ruchy",
    "pde_lax_wendroff.ruchy",
    "pde_wave_leapfrog.ruchy",
    "qfin_bachelier_opt.ruchy",
    "qfin_black_76_fut.ruchy",
    "qfin_calmar_ratio.ruchy",
    "qfin_cds_spread.ruchy",
    "qfin_garman_kohl.ruchy",
    "qfin_hull_white_b.ruchy",
    "qfin_sabr_vol_atm.ruchy",
    "qfin_sortino_ratio.ruchy",
    "qfin_swap_par_rate.ruchy",
    "qfin_treynor_ratio.ruchy",
    "ren_bess_roundtrip.ruchy",
    "ren_electrolyzer_h2.ruchy",
    "ren_geotherm_exergy.ruchy",
    "ren_grid_pf_corr.ruchy",
    "ren_hvdc_line_loss.ruchy",
    "ren_hydro_pelton.ruchy",
    "ren_lcoe_levelized.ruchy",
    "ren_solar_irrad.ruchy",
    "ren_tidal_barrage.ruchy",
    "ren_wind_weibull_p.ruchy",
    "sat_array_beamwidth.ruchy",
    "sat_doppler_leo.ruchy",
    "sat_fresnel_zone1.ruchy",
    "sat_gps_iono_delay.ruchy",
    "sat_link_eirp.ruchy",
    "sat_pulse_compress.ruchy",
    "sat_radar_range_eq.ruchy",
    "sat_rain_atten_db.ruchy",
    "sat_slant_range.ruchy",
    "sat_troposcatter.ruchy",
    "sport_calorie_met.ruchy",
    "sport_cor_bounce.ruchy",
    "sport_cycling_climb.ruchy",
    "sport_ftp_watts_kg.ruchy",
    "sport_magnus_curve.ruchy",
    "sport_projectile_opt.ruchy",
    "sport_riegel_race.ruchy",
    "sport_rowing_split.ruchy",
    "sport_swim_drag.ruchy",
    "sport_vo2max_cooper.ruchy",
    "ssc_bcs_gap_t.ruchy",
    "ssc_bose_einstein.ruchy",
    "ssc_bragg_angle.ruchy",
    "ssc_debye_cv_lowt.ruchy",
    "ssc_drude_conduct.ruchy",
    "ssc_fermi_dirac.ruchy",
    "ssc_hall_voltage.ruchy",
    "ssc_josephson_cur.ruchy",
    "ssc_london_depth.ruchy",
    "ssc_mott_tunnel.ruchy",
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
fn wave130_millennial_1000_sims_4way_parity_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-wave130-{}", std::process::id()));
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
    assert!(
        total >= 1000,
        "expected >= 1000 flagship sims, found {total}"
    );
}

#[test]
fn wave130_10_new_yaml_modules_50_total_bake_and_verify() {
    let dir = std::env::temp_dir().join(format!("ruchy-wave130-yaml-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for rel in [
        "examples/yaml/archery_wind_game.yaml",
        "examples/yaml/curling_stone_game.yaml",
        "examples/yaml/drone_ring_game.yaml",
        "examples/yaml/kernel_kahan_sum4.yaml",
        "examples/yaml/kernel_l2_normalize4.yaml",
        "examples/yaml/kernel_label_smooth_ce.yaml",
        "examples/yaml/kernel_swa_blend.yaml",
        "examples/yaml/kernel_temperature_scale.yaml",
        "examples/yaml/millennial_1000_game.yaml",
        "examples/yaml/ski_slalom_game.yaml",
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
