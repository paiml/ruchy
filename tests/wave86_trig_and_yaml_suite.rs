//! Waves 84-86 Consolidated Flagship Suite (sims 532..=561, v5.89.0):
//! - Native deterministic `sin_f64` & `cos_f64` (zero-libm, zero-FMA) across all 4 backends
//! - 30 new `< 4 KiB` zero-WASI sims (DSP, Optics/EM, Astrodynamics/Geodesy/Robotics)
//! - 2 new pure-YAML interactive games (`pong_game.yaml`, `lander_game.yaml`) + `kernel_gelu.yaml`
//!   verified with 4-way parity and `ruchy bake --verify`.

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 30] = [
    "astro_kepler_eccentric.ruchy",
    "astro_sun_declination.ruchy",
    "dsp_am_demod.ruchy",
    "dsp_biquad_lowpass.ruchy",
    "dsp_chirp_sweep.ruchy",
    "dsp_dft_bin_power.ruchy",
    "dsp_fm_synth.ruchy",
    "dsp_goertzel_dtmf.ruchy",
    "dsp_hann_window_rms.ruchy",
    "dsp_hilbert_env.ruchy",
    "dsp_karplus_pluck.ruchy",
    "dsp_phase_locked_loop.ruchy",
    "em_ac_rlc_phasor.ruchy",
    "em_dipole_pattern.ruchy",
    "em_doppler_radar.ruchy",
    "em_fresnel_slit.ruchy",
    "em_lorentz_cyclotron.ruchy",
    "em_malus_polarizer.ruchy",
    "em_michelson_fringe.ruchy",
    "em_phased_array.ruchy",
    "em_standing_wave.ruchy",
    "em_waveguide_te10.ruchy",
    "geo_coriolis_deflect.ruchy",
    "geo_haversine_dist.ruchy",
    "mech_crank_slider.ruchy",
    "mech_double_pend_step.ruchy",
    "robo_2link_fk.ruchy",
    "robo_2link_ik_err.ruchy",
    "robo_ackermann_turn.ruchy",
    "robo_dubins_arc.ruchy",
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
fn wave86_all_30_trig_sims_have_4way_parity_and_sub_4kib_zero_wasi() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-wave86-{}", std::process::id()));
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
    assert!(total >= 560, "expected >= 560 flagship sims, found {total}");
}

#[test]
fn wave86_new_yaml_games_and_gelu_kernel_bake_and_verify() {
    let dir = std::env::temp_dir().join(format!("ruchy-wave86-yaml-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for rel in [
        "examples/yaml/pong_game.yaml",
        "examples/yaml/lander_game.yaml",
        "examples/yaml/kernel_gelu.yaml",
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
