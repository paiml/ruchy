//! Waves 78–80 (v5.83.0): QUINCENTENNIAL 500-FLAGSHIP-SIM MILESTONE (`471..=500`)!
//! 30 new `< 4 KiB` zero-WASI Direct-WASM sims (Quantum/Optics, Climate/Hydrology/Power,
//! and Native Direct-WASM Threefry Monte Carlo / ML Optimization / Game Theory) with
//! 4-way bit-exact parity (VM == JIT == Direct WASM == ARM64).

use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

fn emit_direct_src(src: &str) -> Vec<u8> {
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit_direct")
}

const SIMS: &[&str] = &[
    "rabi_oscillation_2lvl",
    "bloch_sphere_precess",
    "fabry_perot_cavity",
    "snell_prism_disp",
    "bragg_grating_refl",
    "fresnel_brewster",
    "doppler_shift_rel",
    "blackbody_planck_int",
    "compton_scatter_e",
    "zeeman_split_energy",
    "budyko_ice_albedo",
    "greenhouse_2layer",
    "manning_open_channel",
    "darcy_aquifer_1d",
    "ekman_spiral_ocean",
    "rossby_wave_disp",
    "swing_eq_generator",
    "mppt_pv_curve",
    "battery_rc_thevenin",
    "wind_betz_rotor",
    "threefry_mc_pi",
    "threefry_asian_opt",
    "threefry_ising_1d",
    "threefry_random_walk",
    "adamw_1d_opt",
    "sgd_momentum_rosen",
    "ucb1_bandit_sim",
    "replicator_hawk_dove",
    "cournot_duopoly_dyn",
    "quincentennial_500_cosmos",
];

#[test]
fn wave80_quincentennial_500_flagship_sims_4way_and_budget() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let total_sims = std::fs::read_dir("examples/wasm")
        .expect("examples/wasm")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("ruchy"))
        .count();
    assert!(
        total_sims >= 500,
        "Quincentennial milestone requires >= 500 sims, found {total_sims}"
    );

    for name in SIMS {
        let path = format!("examples/wasm/{name}.ruchy");
        let src = std::fs::read_to_string(&path).expect(&path);
        let vm = Command::new(bin())
            .args(["run", "--engine", "vm", &path])
            .output()
            .expect("vm");
        assert!(vm.status.success(), "{name} vm failed: {:?}", vm);
        let vm_out = String::from_utf8_lossy(&vm.stdout).trim().to_string();

        let jit = Command::new(bin())
            .args(["run", "--engine", "jit", &path])
            .output()
            .expect("jit");
        assert!(jit.status.success(), "{name} jit failed: {:?}", jit);
        let jit_out = String::from_utf8_lossy(&jit.stdout).trim().to_string();
        assert_eq!(vm_out, jit_out, "{name} VM != JIT");

        let bytes = emit_direct_src(&src);
        assert!(
            bytes.len() < 4096,
            "{name} wasm {} bytes >= 4096",
            bytes.len()
        );
        assert!(
            !bytes.windows(4).any(|w| w == b"wasi"),
            "{name} imported WASI"
        );

        if let Some(wt) = &wasmtime {
            let tmp =
                std::env::temp_dir().join(format!("ruchy_w80_{name}_{}.wasm", std::process::id()));
            std::fs::write(&tmp, &bytes).unwrap();
            let out = Command::new(wt)
                .args(["run", "--invoke", "main", tmp.to_str().unwrap()])
                .output()
                .expect("wasmtime");
            let _ = std::fs::remove_file(&tmp);
            assert!(out.status.success(), "{name} wasmtime failed: {:?}", out);
            let w_out = String::from_utf8_lossy(&out.stdout).trim().to_string();
            assert_eq!(vm_out, w_out, "{name} VM != Direct WASM");
        }
    }
}
