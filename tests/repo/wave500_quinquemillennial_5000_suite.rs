//! QUINQUEMILLENNIAL 5,000 SIMS + SEXCENTENNIAL 600 PURE-YAML MODULES + PROVER POWER 64.0 (v5.500.0).

use std::process::Command;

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
            .args(["prove", "--strict", path])
            .output()
            .expect("ruchy prove");
        assert!(
            out.status.success(),
            "ruchy prove {path} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
