//! End-to-end native execution & size gate for `ruchy build --size` / `--asm`:
//! Compiles representative `examples/vs_rust/` programs to standalone native ELF binaries,
//! runs them, asserts exact stdout parity with `ruchy run --engine vm`, and enforces < 512 KiB.

use std::path::PathBuf;
use std::process::Command;

fn ruchy_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ruchy"))
}

#[test]
fn native_build_size_matches_vm_stdout_and_emits_compact_elf_and_asm() {
    let tmp = std::env::temp_dir().join("ruchy_native_build_exec_gate");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");

    let cases = [
        "examples/vs_rust/gather_sum.ruchy",
        "examples/vs_rust/proven_dot4_bounds.ruchy",
        "examples/vs_rust/harmonic_div_safe.ruchy",
    ];
    for (idx, file) in cases.iter().enumerate() {
        let vm = Command::new(ruchy_bin())
            .args(["run", "--engine", "vm", file])
            .output()
            .expect("ruchy run --engine vm");
        assert!(vm.status.success(), "vm failed on {file}");
        let vm_out = String::from_utf8_lossy(&vm.stdout).trim().to_string();

        let bin_path = tmp.join(format!("bin_{idx}"));
        let built = Command::new(ruchy_bin())
            .args(["build", "--size", "-o", bin_path.to_str().unwrap(), file])
            .output()
            .expect("ruchy build --size");
        assert!(
            built.status.success(),
            "build --size failed on {file}: {}",
            String::from_utf8_lossy(&built.stderr)
        );
        let bytes = std::fs::metadata(&bin_path).expect("stat bin").len();
        assert!(
            bytes > 0 && bytes < 512 * 1024,
            "{file}: --size ELF must be < 512 KiB, got {bytes} B"
        );

        let native = Command::new(&bin_path).output().expect("exec native bin");
        assert!(native.status.success(), "native exec failed on {file}");
        let native_out = String::from_utf8_lossy(&native.stdout).trim().to_string();
        assert_eq!(vm_out, native_out, "VM != native ELF stdout on {file}");
    }

    // Verify --asm emits native assembly file cleanly
    let dotted_bin = tmp.join("gather.out");
    let asm_path = tmp.join("gather.out.s");
    let asm = Command::new(ruchy_bin())
        .args([
            "build",
            "--asm",
            "-o",
            dotted_bin.to_str().unwrap(),
            "examples/vs_rust/gather_sum.ruchy",
        ])
        .output()
        .expect("ruchy build --asm");
    assert!(
        asm.status.success(),
        "build --asm failed: {}",
        String::from_utf8_lossy(&asm.stderr)
    );
    let asm_text = std::fs::read_to_string(&asm_path).expect("read asm");
    assert!(asm_text.len() > 100, "asm output unexpectedly short");

    let _ = std::fs::remove_dir_all(&tmp);
}
