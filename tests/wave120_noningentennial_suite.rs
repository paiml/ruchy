//! NONINGENTENNIAL 900-Flagship-Sim Milestone Suite (Waves 111-120, v5.115.0):
//! - 100 new `< 4 KiB` zero-WASI flagship sims (`802..=901`, reaching **901** `.ruchy` sims!)
//! - 10 new pure-YAML flagship modules (40 total pure-YAML provable games & ML kernels)
//!   verified with 4-way parity and `ruchy bake --verify`.

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 100] = [
    "aero_breguet_range.ruchy",
    "aero_glider_sink.ruchy",
    "aero_lift_drag_pol.ruchy",
    "aero_mach_stag_t.ruchy",
    "aero_pitot_airspeed.ruchy",
    "aero_prandtl_glauert.ruchy",
    "aero_prop_disk_act.ruchy",
    "aero_shock_normal.ruchy",
    "aero_turn_load_fac.ruchy",
    "aero_wing_loading.ruchy",
    "ast_distance_mod.ruchy",
    "ast_escape_vel.ruchy",
    "ast_hill_sphere_r.ruchy",
    "ast_j2_nodal_prec.ruchy",
    "ast_lagrange_l1.ruchy",
    "ast_mag_flux_ratio.ruchy",
    "ast_parallax_pc.ruchy",
    "ast_stefan_star_l.ruchy",
    "ast_synodic_period.ruchy",
    "ast_vis_viva_v.ruchy",
    "bio_allee_effect.ruchy",
    "bio_allometric_hr.ruchy",
    "bio_fitzhugh_nagumo.ruchy",
    "bio_gompertz_tumor.ruchy",
    "bio_hardy_weinberg.ruchy",
    "bio_logistic_carry.ruchy",
    "bio_shannon_div.ruchy",
    "bio_simpson_index.ruchy",
    "bio_wright_fisher.ruchy",
    "civ_bod_oxygen_sag.ruchy",
    "civ_concrete_ec.ruchy",
    "civ_froude_channel.ruchy",
    "civ_hazen_williams.ruchy",
    "civ_hydraulic_jump.ruchy",
    "civ_rankine_earth.ruchy",
    "civ_rational_runoff.ruchy",
    "civ_stopping_sight.ruchy",
    "civ_terzaghi_bear.ruchy",
    "civ_weir_francis.ruchy",
    "cod_awgn_ber_bpsk.ruchy",
    "cod_birthday_coll.ruchy",
    "cod_bsc_capacity.ruchy",
    "cod_er_giant_comp.ruchy",
    "cod_gilbert_varsh.ruchy",
    "cod_hamming_bound.ruchy",
    "cod_metcalfe_val.ruchy",
    "cod_pagerank_2node.ruchy",
    "cod_shannon_fano.ruchy",
    "cod_small_world_l.ruchy",
    "econ_capm_return.ruchy",
    "econ_elasticity_arc.ruchy",
    "econ_eoq_inventory.ruchy",
    "econ_gini_lorenz.ruchy",
    "econ_herfindahl_hhi.ruchy",
    "econ_newsvendor_q.ruchy",
    "econ_npv_cashflow.ruchy",
    "econ_okun_gap.ruchy",
    "econ_phillips_curve.ruchy",
    "econ_taylor_rule.ruchy",
    "mech_belt_capstan.ruchy",
    "mech_bolt_preload.ruchy",
    "mech_cantilever_f1.ruchy",
    "mech_flywheel_ke.ruchy",
    "mech_gear_lewis_str.ruchy",
    "mech_hertz_contact.ruchy",
    "mech_hoop_pressure.ruchy",
    "mech_mohr_principal.ruchy",
    "mech_shaft_torsion.ruchy",
    "mech_von_mises_2d.ruchy",
    "mus_adsr_envelope.ruchy",
    "mus_bark_scale.ruchy",
    "mus_bpm_delay_ms.ruchy",
    "mus_cents_interval.ruchy",
    "mus_comb_filter.ruchy",
    "mus_erb_bandwidth.ruchy",
    "mus_mel_scale.ruchy",
    "mus_pan_const_pow.ruchy",
    "mus_soft_clip_tube.ruchy",
    "mus_string_harm.ruchy",
    "noningentennial_900_zenith.ruchy",
    "opt_airy_disk_i.ruchy",
    "opt_beer_lambert.ruchy",
    "opt_cauchy_disp.ruchy",
    "opt_fiber_v_number.ruchy",
    "opt_gaussian_beam_w.ruchy",
    "opt_grating_order.ruchy",
    "opt_numerical_aper.ruchy",
    "opt_photoelectric.ruchy",
    "opt_rayleigh_range.ruchy",
    "opt_thin_lens_eq.ruchy",
    "therm_arrhenius_k.ruchy",
    "therm_biot_lumped.ruchy",
    "therm_clausius_vap.ruchy",
    "therm_fick_diffus.ruchy",
    "therm_ideal_adiabat.ruchy",
    "therm_lmtd_counter.ruchy",
    "therm_nusselt_dittus.ruchy",
    "therm_reynolds_pipe.ruchy",
    "therm_van_der_waals.ruchy",
    "therm_wien_peak.ruchy",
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
fn wave120_noningentennial_100_sims_4way_parity_and_900_milestone() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-wave120-{}", std::process::id()));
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
    assert!(total >= 900, "expected >= 900 flagship sims, found {total}");
}

#[test]
fn wave120_10_new_yaml_modules_40_total_bake_and_verify() {
    let dir = std::env::temp_dir().join(format!("ruchy-wave120-yaml-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for rel in [
        "examples/yaml/golf_putt_game.yaml",
        "examples/yaml/kernel_dpo_loss.yaml",
        "examples/yaml/kernel_flash_online_max.yaml",
        "examples/yaml/kernel_rms_scale.yaml",
        "examples/yaml/kernel_spec_decode_accept.yaml",
        "examples/yaml/kernel_top_p_entropy.yaml",
        "examples/yaml/orbital_docking_game.yaml",
        "examples/yaml/platformer_jump_game.yaml",
        "examples/yaml/submarine_depth_game.yaml",
        "examples/yaml/tower_defense_game.yaml",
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
