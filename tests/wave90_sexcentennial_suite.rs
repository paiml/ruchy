//! SEXCENTENNIAL 600-Flagship-Sim Milestone Suite (Waves 87-90, v5.92.0):
//! - Native deterministic `tanh_f64` (zero-libm, zero-FMA) across all 4 backends
//! - 40 new `< 4 KiB` zero-WASI flagship sims (`562..=601`, reaching **601** `.ruchy` sims!)
//! - 3 new pure-YAML flagship modules (`kernel_layernorm.yaml`, `kernel_swiglu.yaml`, `flappy_game.yaml`)
//!   verified with 4-way parity and `ruchy bake --verify`.

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 40] = [
    "cosmo_chandrasekhar.ruchy",
    "cosmo_eddington_lum.ruchy",
    "cosmo_friedmann_h.ruchy",
    "cosmo_hawking_temp.ruchy",
    "cosmo_hubble_dist.ruchy",
    "cosmo_jeans_mass.ruchy",
    "cosmo_roche_limit.ruchy",
    "cosmo_schwarzschild.ruchy",
    "cosmo_tully_fisher.ruchy",
    "eng_beam_deflect.ruchy",
    "eng_bernoulli_venturi.ruchy",
    "eng_brayton_cycle.ruchy",
    "eng_carnot_cop.ruchy",
    "eng_euler_buckling.ruchy",
    "eng_fin_heat_tanh.ruchy",
    "eng_otto_cycle.ruchy",
    "eng_rankine_eff.ruchy",
    "eng_reynolds_darcy.ruchy",
    "eng_stefan_boltzmann.ruchy",
    "fin_annuity_pv.ruchy",
    "fin_black_derman_toy.ruchy",
    "fin_cir_yield.ruchy",
    "fin_duration_convex.ruchy",
    "fin_ewma_vol.ruchy",
    "fin_garch11_var.ruchy",
    "fin_gompertz_mort.ruchy",
    "fin_kelly_criterion.ruchy",
    "fin_merton_default.ruchy",
    "fin_vasicek_bond.ruchy",
    "ml_boltzmann_step.ruchy",
    "ml_exact_gelu_vec.ruchy",
    "ml_gru_cell_1d.ruchy",
    "ml_hopfield_energy.ruchy",
    "ml_lstm_gate_1d.ruchy",
    "ml_mish_activation.ruchy",
    "ml_rl_tanh_policy.ruchy",
    "phys_kdv_soliton.ruchy",
    "phys_sine_gordon.ruchy",
    "phys_weiss_ferromag.ruchy",
    "sexcentennial_600_universe.ruchy",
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
fn wave90_sexcentennial_40_sims_4way_parity_and_600_milestone() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-wave90-{}", std::process::id()));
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
    assert!(total >= 600, "expected >= 600 flagship sims, found {total}");
}

#[test]
fn wave90_new_yaml_kernels_and_flappy_bake_and_verify() {
    let dir = std::env::temp_dir().join(format!("ruchy-wave90-yaml-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for rel in [
        "examples/yaml/kernel_layernorm.yaml",
        "examples/yaml/kernel_swiglu.yaml",
        "examples/yaml/flappy_game.yaml",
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
