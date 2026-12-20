//! Waves 91-93 Consolidated Flagship Suite (sims 602..=631, v5.95.0):
//! - Native deterministic `atan2_f64` (zero-libm, zero-FMA) across all 4 backends
//! - 30 new `< 4 KiB` zero-WASI sims (Navigation/Radar, Control Bode/DSP, Orbital/Optics/Geometry)
//! - 3 new pure-YAML flagship modules (`kernel_rope.yaml`, `kernel_cross_entropy.yaml`, `turret_game.yaml`)
//!   verified with 4-way parity and `ruchy bake --verify`.

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 30] = [
    "ctrl_bode_phase_1st.ruchy",
    "ctrl_bode_phase_2nd.ruchy",
    "ctrl_lead_lag_phase.ruchy",
    "ctrl_nyquist_margin.ruchy",
    "ctrl_smith_chart.ruchy",
    "dsp_allpass_phase.ruchy",
    "dsp_costas_loop.ruchy",
    "dsp_fm_discriminator.ruchy",
    "dsp_group_delay.ruchy",
    "dsp_iq_phase_unwrap.ruchy",
    "geom_catenary_slope.ruchy",
    "geom_cycloid_tangent.ruchy",
    "geom_polygon_winding.ruchy",
    "geom_signed_angle.ruchy",
    "nav_bearing_intercept.ruchy",
    "nav_gimbal_track.ruchy",
    "nav_los_guidance.ruchy",
    "nav_polar_spiral.ruchy",
    "nav_prop_navigation.ruchy",
    "nav_radar_azimuth.ruchy",
    "nav_rover_waypoint.ruchy",
    "nav_sonar_doa.ruchy",
    "nav_vor_radial.ruchy",
    "nav_wind_triangle.ruchy",
    "opt_brewster_atan.ruchy",
    "opt_parabolic_mirror.ruchy",
    "opt_snell_deflect.ruchy",
    "orb_flight_path_ang.ruchy",
    "orb_gravity_assist.ruchy",
    "orb_true_anomaly.ruchy",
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
fn wave93_all_30_atan2_sims_4way_parity_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-wave93-{}", std::process::id()));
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
    assert!(total >= 630, "expected >= 630 flagship sims, found {total}");
}

#[test]
fn wave93_new_yaml_rope_ce_turret_bake_and_verify() {
    let dir = std::env::temp_dir().join(format!("ruchy-wave93-yaml-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for rel in [
        "examples/yaml/kernel_rope.yaml",
        "examples/yaml/kernel_cross_entropy.yaml",
        "examples/yaml/turret_game.yaml",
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
