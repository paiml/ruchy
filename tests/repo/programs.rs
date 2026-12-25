//! Every program of `examples/wasm` and every module of `examples/yaml`.

use crate::four::{direct, fresh, lowered, ruchy_says, wasmtime};
use ruchy::vm::{run, run_with, Engine};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The files of a directory with this ending, sorted.
fn files(dir: &str, ending: &str) -> Vec<PathBuf> {
    let all = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{dir}: {e}"));
    let mut all: Vec<PathBuf> = all.map(|entry| entry.expect("an entry").path()).collect();
    all.retain(|path| path.extension().is_some_and(|e| e == ending));
    all.sort();
    all
}

/// One of ten parts of the programs, so that they run side by side. The
/// interpreter, machine code and direct WASM agree on each, to the last bit of
/// a float, and Rust can be written for it. Its WASM is less than 4 KiB and
/// asks the host for nothing.
fn tenth(part: usize) {
    let all = files("examples/wasm", "ruchy");
    assert!(all.len() >= 7000, "{} programs", all.len());
    let mut script = String::new();
    for (i, path) in all.iter().skip(part).step_by(10).enumerate() {
        let file = path.to_str().expect("UTF-8");
        let src = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{file}: {e}"));
        let module = lowered(&src);
        let vm = run(&module).unwrap_or_else(|e| panic!("{file}: {e}"));
        let jit = run_with(&module, &mut Vec::new(), Engine::Jit);
        let jit = jit.unwrap_or_else(|e| panic!("{file}: {e}"));
        assert_eq!(vm, jit, "{file}: interpreter, then machine code");
        if i % 10 == 0 {
            for engine in ["vm", "jit"] {
                let said = ruchy_says(&["run", "--engine", engine, file]);
                assert_eq!(said.trim(), vm.trim(), "{file}: {engine}");
            }
        }
        let rust = ruchy::rust::emit(&module, file).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(!rust.is_empty(), "{file}: no Rust");
        let wasm = direct(&src);
        assert!(wasm.len() < 4096, "{file}: {} bytes of WASM", wasm.len());
        assert!(!wasm.windows(4).any(|w| w == b"wasi"), "{file}: WASI");
        script += &gives(file, &src, &wasm, vm.trim());
    }
    in_one_wasmtime(&script);
}

/// The lines of a WebAssembly script that say: this module's `main` gives
/// this value. A float is compared by its bits.
fn gives(file: &str, src: &str, wasm: &[u8], value: &str) -> String {
    let float = src.contains("def main : f64") || src.contains("def main : f32");
    let finite = value.parse::<f64>().is_ok_and(f64::is_finite);
    assert!(finite, "{file} gives {value}");
    let kind = match () {
        () if src.contains("def main : f64") => "f64",
        () if src.contains("def main : f32") => "f32",
        () => "i64",
    };
    assert!(
        float || value.parse::<i128>().is_ok(),
        "{file} gives {value}"
    );
    let bytes: String = wasm.iter().map(|b| format!("\\{b:02x}")).collect();
    format!(
        "(module binary \"{bytes}\") ;; {file}\n\
         (assert_return (invoke \"main\") ({kind}.const {value})) ;; {file}\n"
    )
}

/// Runs a WebAssembly script: one process for many modules.
fn in_one_wasmtime(script: &str) {
    let Some(wasmtime) = wasmtime() else { return };
    let dir = fresh("script");
    let file = dir.join("all.wast");
    std::fs::write(&file, script).expect("write");
    let out = Command::new(wasmtime).arg("wast").arg(&file).output();
    let out = out.expect("wasmtime starts");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    std::fs::remove_dir_all(&dir).expect("remove");
}

/// The script does find a wrong value, also by one bit.
#[test]
fn a_wrong_value_is_found() {
    if wasmtime().is_none() {
        return;
    }
    let src = "def main : f64 := 0.1 + 0.2\n";
    let wasm = direct(src);
    in_one_wasmtime(&gives("right", src, &wasm, "0.30000000000000004"));
    let wrong = gives("wrong", src, &wasm, "0.3");
    std::panic::catch_unwind(|| in_one_wasmtime(&wrong)).expect_err("one bit less");
}

macro_rules! tenths {
    ($($name:ident $part:expr),*) => {
        $(#[test]
        fn $name() {
            tenth($part);
        })*
    };
}

tenths!(programs_0 0, programs_1 1, programs_2 2, programs_3 3, programs_4 4);
tenths!(programs_5 5, programs_6 6, programs_7 7, programs_8 8, programs_9 9);

/// Modules that are larger than 4 KiB as WASM.
const LARGE: [&str; 1] = ["kernel_lora_forward.wasm"];

/// Every YAML module is baked, checked again from its bundle, and small. Some
/// are baked by themselves too, which has to give the same bundle.
#[test]
fn yaml_modules_are_baked_and_verified() {
    let modules = files("examples/yaml", "yaml");
    let count = modules.len();
    assert!(count >= 1021, "{count} modules");
    let out = fresh("yaml");
    let dir = out.to_str().expect("UTF-8");
    let said = ruchy_says(&["bake", "--dir", "examples/yaml", "--out", dir]);
    assert!(said.contains(&format!("baked {count} bundles")), "{said}");
    let said = ruchy_says(&["bake", "--verify-dir", dir]);
    assert!(
        said.contains(&format!("verified {count} bundles")),
        "{said}"
    );
    let said = ruchy_says(&["bake", "--stats", dir]);
    assert!(said.contains(&format!("\"bundles\":{count}")), "{said}");
    let mut large = Vec::new();
    for (i, module) in modules.iter().enumerate() {
        let name = module.file_stem().and_then(|s| s.to_str()).expect("a name");
        let bundle = out.join(name);
        let wasm = files(bundle.to_str().expect("UTF-8"), "wasm");
        assert_eq!(wasm.len(), 1, "{name}: {wasm:?}");
        if std::fs::metadata(&wasm[0]).expect("its size").len() >= 4096 {
            large.push(format!("{name}.wasm"));
        }
        if i % 50 == 0 {
            let alone = fresh("alone");
            let (file, to) = (
                module.to_str().expect("UTF-8"),
                alone.to_str().expect("UTF-8"),
            );
            ruchy_says(&["bake", file, "--out", to]);
            ruchy_says(&["bake", "--verify", to]);
            for entry in std::fs::read_dir(&bundle).expect("a bundle") {
                let entry = entry.expect("an entry");
                let of = |dir: &Path| std::fs::read(dir.join(entry.file_name())).expect("a file");
                assert!(of(&bundle) == of(&alone), "{name}: {:?}", entry.file_name());
            }
            std::fs::remove_dir_all(&alone).expect("remove");
        }
    }
    assert_eq!(large, LARGE);
    std::fs::remove_dir_all(&out).expect("remove");
}
