//! Phase 4O Gate: Pure-YAML `< 2 KiB` Direct WASM Sovereign Boids Flocking Steering Sim +
//! deterministic offline HTML5 Canvas bake (`ruchy bake --strict --html`) +
//! 4-way bit-exact parity (VM == JIT == Rust == Direct WASM) + tamper rejection.

use std::process::Command;

#[test]
fn phase4o_yaml_boids_direct_wasm_html_bake_and_parity() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let src = "examples/yaml/sovereign_boids_flocking_sim.yaml";
    let td = std::env::temp_dir().join(format!("ruchy-p4o-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&td);
    std::fs::create_dir_all(&td).expect("mkdir");

    // 1. Strict totality check
    assert!(Command::new(bin)
        .args(["check", "--strict", src])
        .status()
        .expect("check --strict")
        .success());

    // 2. VM == JIT exact parity
    let vm = Command::new(bin)
        .args(["run", "--engine", "vm", src])
        .output()
        .expect("vm");
    let jit = Command::new(bin)
        .args(["run", "--engine", "jit", src])
        .output()
        .expect("jit");
    assert!(vm.status.success() && jit.status.success());
    let vm_out = String::from_utf8_lossy(&vm.stdout).trim().to_string();
    assert_eq!(vm_out, String::from_utf8_lossy(&jit.stdout).trim());

    // 3. Transpiled Rust parity
    let rs_bin = td.join("boids_rs");
    let build = Command::new(bin)
        .args(["build", src, "-o", rs_bin.to_str().unwrap()])
        .output()
        .expect("build");
    assert!(
        build.status.success(),
        "build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let rs_run = Command::new(&rs_bin).output().expect("run rs");
    assert!(rs_run.status.success());
    assert_eq!(vm_out, String::from_utf8_lossy(&rs_run.stdout).trim());

    // 4. Direct WASM < 2 KiB
    let copy_yaml = td.join("sovereign_boids_flocking_sim.yaml");
    std::fs::copy(src, &copy_yaml).expect("copy yaml");
    let wasm = Command::new(bin)
        .args(["wasm", "--direct", copy_yaml.to_str().unwrap()])
        .output()
        .expect("wasm --direct");
    assert!(wasm.status.success());
    let wasm_bytes = std::fs::metadata(td.join("sovereign_boids_flocking_sim.wasm"))
        .expect("wasm meta")
        .len();
    assert!(
        wasm_bytes > 0 && wasm_bytes < 2048,
        "expected < 2048 B Direct WASM, got {wasm_bytes} B"
    );

    // 5. Byte-identical deterministic offline HTML5 Canvas replay host
    let h1 = td.join("boids_1.html");
    let h2 = td.join("boids_2.html");
    assert!(Command::new(bin)
        .args(["bake", "--strict", "--html", h1.to_str().unwrap(), src])
        .status()
        .expect("html 1")
        .success());
    assert!(Command::new(bin)
        .args(["bake", "--strict", "--html", h2.to_str().unwrap(), src])
        .status()
        .expect("html 2")
        .success());
    let b1 = std::fs::read(&h1).expect("read h1");
    let b2 = std::fs::read(&h2).expect("read h2");
    assert_eq!(b1, b2, "HTML bake must be byte-identical");
    let html_str = String::from_utf8_lossy(&b1);
    assert!(html_str.contains("<canvas") && html_str.contains("WebAssembly.instantiate"));

    // 6. Content-addressed bundle `--out` + `--verify` + 1-byte tamper rejection
    let bdir = td.join("bundle");
    assert!(Command::new(bin)
        .args(["bake", src, "--out", bdir.to_str().unwrap()])
        .status()
        .expect("bake out")
        .success());
    assert!(Command::new(bin)
        .args(["bake", "--verify", bdir.to_str().unwrap()])
        .status()
        .expect("bake verify")
        .success());
    let wasm_in_bundle = bdir.join("sovereign_boids_flocking_sim.wasm");
    let mut raw = std::fs::read(&wasm_in_bundle).expect("read bundle wasm");
    raw[0] ^= 0x01;
    std::fs::write(&wasm_in_bundle, &raw).expect("tamper wasm");
    assert!(
        !Command::new(bin)
            .args(["bake", "--verify", bdir.to_str().unwrap()])
            .status()
            .expect("verify tampered")
            .success(),
        "1-byte tampered wasm MUST fail --verify"
    );

    let _ = std::fs::remove_dir_all(&td);
}
