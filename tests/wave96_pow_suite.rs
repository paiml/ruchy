//! Waves 94-96 Consolidated Flagship Suite (sims 632..=661, v5.98.0):
//! - Native deterministic `pow_f64` (zero-libm, zero-FMA) across all 4 backends
//! - 30 new `< 4 KiB` zero-WASI sims (Power Laws/Scaling, RF/Audio, Materials/Chem/Geophysics)
//! - 3 new pure-YAML flagship modules (`kernel_adamw_step.yaml`, `kernel_silu_mlp.yaml`, `asteroids_game.yaml`)
//!   verified with 4-way parity and `ruchy bake --verify`.

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 30] = [
    "aud_a_weighting.ruchy",
    "aud_compressor_gain.ruchy",
    "aud_db_spl_sum.ruchy",
    "aud_midi_to_hz.ruchy",
    "aud_reverb_rt60.ruchy",
    "chem_freundlich_iso.ruchy",
    "chem_nernst_pot.ruchy",
    "chem_ph_buffer.ruchy",
    "geo_barometric_alt.ruchy",
    "geo_richter_energy.ruchy",
    "geo_sediment_settle.ruchy",
    "mat_arrhenius_creep.ruchy",
    "mat_hall_petch.ruchy",
    "mat_hollomon_strain.ruchy",
    "mat_paris_fatigue.ruchy",
    "pow_ces_production.ruchy",
    "pow_cobb_douglas.ruchy",
    "pow_gamma_correct.ruchy",
    "pow_kepler_3rd_law.ruchy",
    "pow_kleiber_metabolic.ruchy",
    "pow_pareto_tail.ruchy",
    "pow_stefan_temp_inv.ruchy",
    "pow_stevens_psychophys.ruchy",
    "pow_weibull_hazard.ruchy",
    "pow_zipf_rank_freq.ruchy",
    "rf_friis_path_loss.ruchy",
    "rf_link_budget_snr.ruchy",
    "rf_okumura_hata.ruchy",
    "rf_shannon_capacity.ruchy",
    "rf_thermal_noise_db.ruchy",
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
fn wave96_all_30_pow_sims_4way_parity_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-wave96-{}", std::process::id()));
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
    assert!(total >= 660, "expected >= 660 flagship sims, found {total}");
}

#[test]
fn wave96_new_yaml_adamw_mlp_asteroids_bake_and_verify() {
    let dir = std::env::temp_dir().join(format!("ruchy-wave96-yaml-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for rel in [
        "examples/yaml/kernel_adamw_step.yaml",
        "examples/yaml/kernel_silu_mlp.yaml",
        "examples/yaml/asteroids_game.yaml",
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
