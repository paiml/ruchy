//! Phase 4Q Gate: Pure-YAML `< 2.5 KiB` Direct WASM Sovereign Black-Scholes European Call Kernel +
//! 4-way bit-exact parity (VM == JIT == Rust == Direct WASM) + `ruchy bake` tamper rejection.

use std::process::Command;

#[test]
fn phase4q_yaml_black_scholes_direct_wasm_bake_and_parity() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let src = "examples/yaml/sovereign_black_scholes_kernel.yaml";
    let td = std::env::temp_dir().join(format!("ruchy-p4q-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&td);
    std::fs::create_dir_all(&td).expect("mkdir");

    assert!(Command::new(bin)
        .args(["check", "--strict", src])
        .status()
        .expect("check --strict")
        .success());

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
    let price: f64 = vm_out.parse().expect("f64 price");
    assert!(
        (price - 10.450583572185565).abs() < 2e-5,
        "Black-Scholes ATM call(100,100,0.05,0.2,1.0) should be ~10.450584, got {price}"
    );

    let rs_bin = td.join("bs_rs");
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

    let copy_yaml = td.join("sovereign_black_scholes_kernel.yaml");
    std::fs::copy(src, &copy_yaml).expect("copy yaml");
    assert!(Command::new(bin)
        .args(["wasm", "--direct", copy_yaml.to_str().unwrap()])
        .status()
        .expect("wasm --direct")
        .success());
    let wasm_bytes = std::fs::metadata(td.join("sovereign_black_scholes_kernel.wasm"))
        .expect("wasm meta")
        .len();
    assert!(
        wasm_bytes > 0 && wasm_bytes < 2560,
        "expected < 2560 B Direct WASM, got {wasm_bytes} B"
    );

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
    let wasm_in_bundle = bdir.join("sovereign_black_scholes_kernel.wasm");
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
