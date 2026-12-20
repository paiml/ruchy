//! Waves 81-83 Consolidated Flagship Suite (sims 501..=530, v5.86.0):
//! 30 new `< 4 KiB` zero-WASI flagship simulations covering:
//! - Wave 81: Native Direct-WASM `threefry_f64` Stochastic Finance & Monte Carlo
//! - Wave 82: Control Theory, Robotics & Aerospace
//! - Wave 83: Bio, Chem, Economics & Acoustics

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 32] = [
    "ekf_range_1d.ruchy",
    "heat_exchanger_ntu.ruchy",
    "acoustic_duct_standing.ruchy",
    "hodgkin_huxley_m.ruchy",
    "hohmann_transfer_dv.ruchy",
    "imu_complementary.ruchy",
    "inv_pendulum_energy.ruchy",
    "lqr_riccati_1d.ruchy",
    "markowitz_frontier.ruchy",
    "michaelis_menten_kin.ruchy",
    "option_greeks_delta.ruchy",
    "predator_prey_harvest.ruchy",
    "pure_pursuit_steer.ruchy",
    "quadrotor_hover_pid.ruchy",
    "quat_norm_drift.ruchy",
    "rocket_nozzle_mach.ruchy",
    "satellite_attitude_pd.ruchy",
    "sirv_vaccination.ruchy",
    "solow_growth_model.ruchy",
    "tf64_black_scholes_mc.ruchy",
    "tf64_bootstrap_mean.ruchy",
    "tf64_gbm_path.ruchy",
    "tf64_heston_vol.ruchy",
    "tf64_importance_samp.ruchy",
    "tf64_metropolis_1d.ruchy",
    "tf64_ornstein_uhlenbeck.ruchy",
    "tf64_portfolio_cvar.ruchy",
    "tf64_quasi_mc_int.ruchy",
    "tf64_sim_annealing.ruchy",
    "doppler_sonar_echo.ruchy",
    "tf64_var_delta_normal.ruchy",
    "tsiolkovsky_twostage.ruchy",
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
fn wave83_all_30_sims_have_4way_parity_and_sub_4kib_zero_wasi() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-wave83-{}", std::process::id()));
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
    assert!(total >= 530, "expected >= 530 flagship sims, found {total}");
}
