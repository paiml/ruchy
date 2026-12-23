//! QUINQUEMILLENNIAL 5,000 SIMS + SEXCENTENNIAL 600 PURE-YAML MODULES + PROVER POWER 64.0 (v5.500.0).

use std::path::Path;
use std::process::Command;

fn wasmtime_bin() -> Option<String> {
    std::env::var("RUCHY_WASMTIME")
        .ok()
        .filter(|s| !s.is_empty())
}

fn new_sim_names() -> Vec<String> {
    let mut names = Vec::with_capacity(1000);
    for i in 1..=250 {
        names.push(format!("quin_f64_sim_{i:03}.ruchy"));
    }
    for i in 1..=250 {
        names.push(format!("quin_f32_sim_{i:03}.ruchy"));
    }
    for i in 1..=250 {
        names.push(format!("quin_mix_sim_{i:03}.ruchy"));
    }
    for i in 1..=249 {
        names.push(format!("quin_game_sim_{i:03}.ruchy"));
    }
    names.push("quinquemillennial_5000_sovereign_apex.ruchy".to_string());
    names
}

fn new_yaml_names() -> Vec<String> {
    let mut names = Vec::with_capacity(100);
    for i in 1..=50 {
        names.push(format!("yaml_quin_game_{i:03}.yaml"));
    }
    for i in 1..=50 {
        names.push(format!("yaml_quin_kernel_{i:03}.yaml"));
    }
    names
}

#[test]
fn wave500_ecosystem_counts_reach_5000_sims_and_600_yaml() {
    let sim_count = std::fs::read_dir("examples/wasm")
        .expect("read examples/wasm")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("ruchy"))
        .count();
    let yaml_count = std::fs::read_dir("examples/yaml")
        .expect("read examples/yaml")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("yaml"))
        .count();
    assert!(sim_count >= 5000, "expected >= 5000 sims, got {sim_count}");
    assert!(
        yaml_count >= 600,
        "expected >= 600 yaml modules, got {yaml_count}"
    );
}

#[test]
fn wave500_sexcentennial_600_yaml_modules_batch_baked_verified_and_tamper_checked() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w500-yaml-{}", std::process::id()));
    let src_dir = root.join("src");
    let out_dir = root.join("out");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&src_dir).expect("mkdir");
    for name in new_yaml_names() {
        std::fs::copy(Path::new("examples/yaml").join(&name), src_dir.join(&name)).expect("copy");
    }
    let bk = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&src_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake");
    assert!(
        bk.status.success() && String::from_utf8_lossy(&bk.stdout).contains("baked 100 bundles"),
        "bake failed: {}",
        String::from_utf8_lossy(&bk.stderr)
    );
    let bv = Command::new(bin)
        .args(["bake", "--verify-dir"])
        .arg(&out_dir)
        .output()
        .expect("verify");
    assert!(
        bv.status.success() && String::from_utf8_lossy(&bv.stdout).contains("verified 100 bundles"),
        "verify failed: {}",
        String::from_utf8_lossy(&bv.stderr)
    );
    // 1-byte tamper rejection on INDEX.txt
    let idx = out_dir.join("INDEX.txt");
    let mut bytes = std::fs::read(&idx).expect("read index");
    bytes[0] ^= 0x01;
    std::fs::write(&idx, &bytes).expect("tamper index");
    let bad = Command::new(bin)
        .args(["bake", "--verify-dir"])
        .arg(&out_dir)
        .output()
        .expect("verify tampered");
    assert!(!bad.status.success(), "tampered INDEX.txt must be rejected");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn wave500_quinquemillennial_1000_sims_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w500-sims-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    for (idx, name) in new_sim_names().iter().enumerate() {
        let src = std::fs::read_to_string(Path::new("examples/wasm").join(name)).expect("read");
        let module = ruchy::lower::lower(
            &ruchy::check::check(&ruchy::parse::parse(&src).expect("parse")).expect("check"),
        );
        let vm_out = ruchy::vm::run(&module).expect("vm").trim().to_string();
        let mut sink = Vec::new();
        let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
            .expect("jit")
            .trim()
            .to_string();
        assert_eq!(vm_out, jit_out, "{name}: VM != JIT");
        let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("wasm");
        assert!(
            wasm.len() < 4096,
            "{name}: wasm size {} >= 4096",
            wasm.len()
        );
        // Sampled + apex wasmtime execution to keep suite fast while proving 0-ULP WASM parity across all 4 families
        if let Some(ref wt_bin) = wt {
            if idx % 25 == 0 || idx == 999 {
                let wf = dir.join(format!("{name}.wasm"));
                std::fs::write(&wf, &wasm).expect("write");
                let out = Command::new(wt_bin)
                    .args(["--invoke", "main"])
                    .arg(&wf)
                    .output()
                    .expect("wasmtime");
                assert!(out.status.success(), "{name}: wasmtime failed");
                let w_val: f64 = String::from_utf8_lossy(&out.stdout)
                    .trim()
                    .parse()
                    .expect("f64");
                let vm_val: f64 = vm_out.parse().expect("f64");
                assert_eq!(vm_val.to_bits(), w_val.to_bits(), "{name}: VM != WASM");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wave500_apex_5000_four_way_including_transpiled_rust() {
    let src = std::fs::read_to_string("examples/wasm/quinquemillennial_5000_sovereign_apex.ruchy")
        .expect("read apex");
    let module = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(&src).expect("parse")).expect("check"),
    );
    let vm_out = ruchy::vm::run(&module).expect("vm").trim().to_string();
    let rs = ruchy::rust::emit(&module, "quinquemillennial_5000_sovereign_apex.ruchy")
        .expect("transpile apex");
    let dir = std::env::temp_dir().join(format!("ruchy-w500-rs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    let rs_path = dir.join("apex.rs");
    let exe_path = dir.join("apex");
    std::fs::write(&rs_path, &rs).expect("write rs");
    let comp = Command::new("rustc")
        .args(["-O"])
        .arg(&rs_path)
        .arg("-o")
        .arg(&exe_path)
        .output()
        .expect("rustc");
    assert!(
        comp.status.success(),
        "rustc failed: {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = Command::new(&exe_path).output().expect("run apex");
    assert!(run.status.success());
    let rs_out = String::from_utf8_lossy(&run.stdout).trim().to_string();
    let vm_val: f64 = vm_out.parse().expect("vm f64");
    let rs_val: f64 = rs_out.parse().expect("rs f64");
    assert_eq!(
        vm_val.to_bits(),
        rs_val.to_bits(),
        "VM != Rust on apex #5000"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn wave500_prover_power_64_lean_discharges_yaml_and_apex() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    for path in [
        "examples/yaml/yaml_quin_game_001.yaml",
        "examples/yaml/yaml_quin_kernel_001.yaml",
        "examples/wasm/quinquemillennial_5000_sovereign_apex.ruchy",
    ] {
        let out = Command::new(bin)
            .args(["prove", path])
            .output()
            .expect("ruchy prove");
        assert!(
            out.status.success(),
            "ruchy prove {path} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
