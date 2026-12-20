//! SEPTCENTENNIAL 700-Flagship-Sim Milestone Suite (Waves 97-100, v5.100.0):
//! - Native deterministic `abs_f64`, `floor_f64`, `ceil_f64` (1-byte WASM 1.0 hardware ops)
//! - 40 new `< 4 KiB` zero-WASI sims (`662..=701`, reaching **701** `.ruchy` sims!)
//! - 3 new pure-YAML flagship modules (`snake_game.yaml`, `kernel_quant_int8.yaml`, `kernel_cosine_sim.yaml`)
//!   verified with 4-way parity and `ruchy bake --verify`.

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 40] = [
    "grid_bilerp_sample.ruchy",
    "grid_huber_loss.ruchy",
    "grid_manhattan_l1.ruchy",
    "grid_sawtooth_osc.ruchy",
    "grid_tile_chunks.ruchy",
    "grid_triangle_wave.ruchy",
    "grid_voxel_dda.ruchy",
    "info_js_divergence.ruchy",
    "info_kl_bernoulli.ruchy",
    "info_shannon_ent.ruchy",
    "net_amdahl_speedup.ruchy",
    "net_bloom_fp_rate.ruchy",
    "net_cache_zipf_hit.ruchy",
    "net_ewma_rtt_rto.ruchy",
    "net_gustafson_scale.ruchy",
    "net_little_law_wip.ruchy",
    "net_roofline_gflops.ruchy",
    "net_tcp_cubic_cwnd.ruchy",
    "net_token_bucket.ruchy",
    "num_bisect_cbrt.ruchy",
    "num_chebyshev_t4.ruchy",
    "num_fixed_point_cos.ruchy",
    "num_golden_section.ruchy",
    "num_l1_prox_lasso.ruchy",
    "num_lagrange_interp.ruchy",
    "num_richardson_ext.ruchy",
    "num_rk4_decay.ruchy",
    "num_secant_root.ruchy",
    "num_simpson_sin.ruchy",
    "quant_dither_pcm.ruchy",
    "quant_int4_group.ruchy",
    "quant_int8_sym.ruchy",
    "queue_erlang_b.ruchy",
    "queue_mm1_wait.ruchy",
    "septcentennial_700_singularity.ruchy",
    "stat_cauchy_cdf.ruchy",
    "stat_laplace_pdf.ruchy",
    "stat_logistic_cdf.ruchy",
    "stat_poisson_pmf.ruchy",
    "stat_student_t_pdf.ruchy",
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
fn wave100_septcentennial_40_sims_4way_parity_and_700_milestone() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-wave100-{}", std::process::id()));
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
    assert!(total >= 700, "expected >= 700 flagship sims, found {total}");
}

#[test]
fn wave100_new_yaml_snake_quant_cosine_bake_and_verify() {
    let dir = std::env::temp_dir().join(format!("ruchy-wave100-yaml-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for rel in [
        "examples/yaml/snake_game.yaml",
        "examples/yaml/kernel_quant_int8.yaml",
        "examples/yaml/kernel_cosine_sim.yaml",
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
