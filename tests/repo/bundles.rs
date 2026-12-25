//! What Ruchy makes of one YAML module, for sixteen of them: the same value
//! from every engine, a small WASM, a page, and a bundle that knows when it was
//! changed.

use crate::four::{fresh, in_wasmtime, ruchy, ruchy_says};

/// A module, the size its WASM stays below, and whether it is baked as a page.
const MODULES: [(&str, usize, bool); 16] = [
    ("sovereign_adamw_finetune_step", 2048, false),
    ("sovereign_black_scholes_kernel", 2560, false),
    ("sovereign_boids_flocking_sim", 2048, true),
    ("sovereign_breakout_game", 2048, true),
    ("sovereign_flash_online_softmax", 2048, false),
    ("sovereign_grpo_rlvr_loss", 2048, false),
    ("sovereign_kalman_pid_sim", 2048, true),
    ("sovereign_nbody_leapfrog_sim", 2048, true),
    ("sovereign_q4k_dot_kernel", 2048, false),
    ("sovereign_raymarch_sdf_shader", 2048, true),
    ("sovereign_rk4_pendulum_sim", 4096, true),
    ("sovereign_rmsnorm_kernel", 2048, false),
    ("sovereign_rope_kv_cache_dot", 2048, false),
    ("sovereign_sampling_temp_logit", 2048, false),
    ("sovereign_swiglu_ffn_layer", 2048, false),
    ("sovereign_wave_sim_shader", 2048, true),
];

#[test]
fn modules_become_programs_pages_and_bundles() {
    std::thread::scope(|scope| {
        for (name, limit, page) in MODULES {
            scope.spawn(move || one(name, limit, page));
        }
    });
}

fn one(name: &str, limit: usize, page: bool) {
    let file = format!("examples/yaml/{name}.yaml");
    let dir = fresh(name);
    let at = |end: &str| {
        let path = dir.join(format!("{name}{end}"));
        path.to_str().expect("UTF-8").to_string()
    };
    ruchy_says(&["check", "--strict", &file]);
    let vm = ruchy_says(&["run", "--engine", "vm", &file]);
    assert_eq!(vm, ruchy_says(&["run", "--engine", "jit", &file]), "{name}");
    close(name, vm.trim().parse().expect("a number"));

    ruchy_says(&["build", &file, "-o", &at("")]);
    let built = std::process::Command::new(at("")).output();
    let built = built.expect("the program starts");
    assert!(built.status.success(), "{name}: {built:?}");
    assert_eq!(vm.as_bytes(), built.stdout, "{name}");

    std::fs::copy(&file, at(".yaml")).expect("copy");
    ruchy_says(&["wasm", "--direct", &at(".yaml")]);
    let wasm = std::fs::read(at(".wasm")).expect("the WASM");
    assert!(wasm.len() < limit, "{name}: {} bytes", wasm.len());
    if let Some(out) = in_wasmtime(&wasm) {
        let bits = |s: &str| s.trim().parse::<f64>().expect("a number").to_bits();
        assert_eq!(bits(&out), bits(&vm), "{name}: {out}, {vm}");
    }

    if page {
        for end in ["1.html", "2.html"] {
            ruchy_says(&["bake", "--strict", "--html", &at(end), &file]);
        }
        let html = std::fs::read_to_string(at("1.html")).expect("a page");
        let again = std::fs::read_to_string(at("2.html")).expect("a page");
        assert!(html == again, "{name}: two pages differ");
        assert!(html.contains("<canvas"), "{name}");
        assert!(html.contains("WebAssembly.instantiate"), "{name}");
        assert!(html.contains("REPLAY_LOG"), "{name}");
    }

    let bundle = at("-bundle");
    ruchy_says(&["bake", &file, "--out", &bundle]);
    ruchy_says(&["bake", "--verify", &bundle]);
    let inside = format!("{bundle}/{name}.wasm");
    let mut bytes = std::fs::read(&inside).expect("the WASM");
    bytes[0] ^= 1;
    std::fs::write(&inside, bytes).expect("write");
    let changed = ruchy(&["bake", "--verify", &bundle]);
    assert!(
        !changed.status.success(),
        "{name}: a changed byte is not noticed"
    );
    std::fs::remove_dir_all(&dir).expect("remove");
}

/// The value itself, where it is known from elsewhere.
fn close(name: &str, value: f64) {
    let (known, off) = match name {
        // call(100, 100, 0.05, 0.2, 1.0)
        "sovereign_black_scholes_kernel" => (10.450583572185565, 2e-5),
        // The energy at the start, which RK4 keeps.
        "sovereign_rk4_pendulum_sim" => (9.81 * (1.0 - 0.75_f64.cos()), 1e-6),
        _ => return,
    };
    assert!((value - known).abs() < off, "{name}: {value}, not {known}");
}
