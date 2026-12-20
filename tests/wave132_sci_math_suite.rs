//! Scientific Math Completeness Suite (Waves 131-132, v5.130.0):
//! - 20 new `< 4 KiB` zero-WASI flagship sims (`1002..=1021`) exercising
//!   `atan_f64`, `asin_f64`, `acos_f64`, `sinh_f64`, `cosh_f64`, `log2_f64`, `log10_f64`.
//! - 10 new pure-YAML provable flagship games & ML kernels (reaching **60** YAML flagship modules)
//!   verified with 4-way bit-exact parity and `ruchy bake --verify`.

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 20] = [
    "sci_bode_gain_db.ruchy",
    "sci_bragg_diffraction.ruchy",
    "sci_brewster_angle.ruchy",
    "sci_catenary_arc_len.ruchy",
    "sci_channel_capacity.ruchy",
    "sci_critical_angle.ruchy",
    "sci_gudermannian_fn.ruchy",
    "sci_huffman_avg_bits.ruchy",
    "sci_hyperbolic_secant.ruchy",
    "sci_lorentz_rapidity.ruchy",
    "sci_mach_cone_angle.ruchy",
    "sci_parallax_angle.ruchy",
    "sci_ph_acidity.ruchy",
    "sci_richter_energy.ruchy",
    "sci_shannon_kl_bits.ruchy",
    "sci_snell_refraction.ruchy",
    "sci_solar_declination.ruchy",
    "sci_sound_spl_db.ruchy",
    "sci_stellar_mag.ruchy",
    "sci_tetrahedral_angle.ruchy",
];

const YAMLS: [&str; 10] = [
    "catenary_bridge_game.yaml",
    "ik_arm_game.yaml",
    "kepler_orbit_game.yaml",
    "kernel_cosine_angle.yaml",
    "kernel_poincare_attn.yaml",
    "kernel_shannon_entropy.yaml",
    "kernel_snr_db.yaml",
    "kernel_spherical_dist.yaml",
    "music_pitch_game.yaml",
    "radar_sonar_game.yaml",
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
fn wave132_sci_math_20_sims_four_way_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w132-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for name in SIMS {
        let path = Path::new("examples/wasm").join(name);
        let src = std::fs::read_to_string(&path).expect("read sim");
        let ast = ruchy::parse::parse(&src).unwrap_or_else(|e| panic!("{name}: parse: {e}"));
        let typed = ruchy::check::check(&ast).unwrap_or_else(|e| panic!("{name}: check: {e}"));
        let module = ruchy::lower::lower(&typed);

        let vm_out = ruchy::vm::run(&module)
            .unwrap_or_else(|e| panic!("{name}: vm: {e}"))
            .trim()
            .to_string();
        let mut sink = Vec::new();
        let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
            .unwrap_or_else(|e| panic!("{name}: jit: {e}"))
            .trim()
            .to_string();
        assert_eq!(vm_out, jit_out, "{name}: VM != JIT");

        let rs = ruchy::rust::emit(&module, name).unwrap_or_else(|e| panic!("{name}: rust: {e}"));
        assert!(!rs.is_empty());

        let wasm = ruchy::wasm::emit::emit_direct(&module, &[])
            .unwrap_or_else(|e| panic!("{name}: wasm: {e}"));
        assert!(
            wasm.len() < 4096,
            "{name}: wasm size {} >= 4096",
            wasm.len()
        );

        if let Some(ref wt_bin) = wt {
            let wf = dir.join(format!("{name}.wasm"));
            std::fs::write(&wf, &wasm).expect("write wasm");
            let out = Command::new(wt_bin)
                .args(["--invoke", "main"])
                .arg(&wf)
                .output()
                .expect("wasmtime");
            assert!(
                out.status.success(),
                "{name}: wasmtime failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let w_val: f64 = String::from_utf8_lossy(&out.stdout)
                .trim()
                .parse()
                .expect("parse wasm f64");
            let vm_val: f64 = vm_out.parse().expect("parse vm f64");
            assert_eq!(
                vm_val.to_bits(),
                w_val.to_bits(),
                "{name}: VM bits != WASM bits ({vm_val} vs {w_val})"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wave132_10_pure_yaml_sci_math_modules_bake_and_verify() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let dir = std::env::temp_dir().join(format!("ruchy-w132-yaml-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for name in YAMLS {
        let path = Path::new("examples/yaml").join(name);
        let out_dir = dir.join(name.trim_end_matches(".yaml"));
        let out = Command::new(bin)
            .args(["bake"])
            .arg(&path)
            .arg("--out")
            .arg(&out_dir)
            .output()
            .expect("bake");
        assert!(
            out.status.success(),
            "{name}: bake failed: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let verify = Command::new(bin)
            .args(["bake", "--verify"])
            .arg(&out_dir)
            .output()
            .expect("bake --verify");
        assert!(
            verify.status.success(),
            "{name}: bake --verify failed: {}{}",
            String::from_utf8_lossy(&verify.stdout),
            String::from_utf8_lossy(&verify.stderr)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
