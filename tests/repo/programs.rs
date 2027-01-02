//! Every program of `examples/wasm` and every module of `examples/yaml`, those
//! in their tables of variants too.

use crate::four::{direct, fresh, lowered, ruchy, ruchy_says, rust_agrees, wasmtime};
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

/// Name and text of every program of a folder, sorted. `scripts/examples.ruchy`
/// writes the variants.
fn every(dir: &str) -> Vec<(String, String)> {
    let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .args(["run", "scripts/examples.ruchy", "--", dir])
        .output();
    let out = out.expect("ruchy starts");
    assert!(out.status.success(), "{out:?}");
    let all = String::from_utf8(out.stdout).expect("UTF-8");
    let named = all.split('\u{1}').skip(1);
    let mut all: Vec<(String, String)> = named
        .map(|one| one.split_once('\n').expect("a name, then the program"))
        .map(|(name, text)| (name.to_string(), text.to_string()))
        .collect();
    all.sort();
    assert!(
        all.windows(2).all(|two| two[0].0 != two[1].0),
        "a name twice"
    );
    all
}

/// One of ten parts of the programs, so that they run side by side. The
/// interpreter, machine code and direct WASM agree on each, to the last bit of
/// a float, and Rust can be written for it. Its WASM is less than 4 KiB and
/// asks the host for nothing.
fn tenth(part: usize) {
    let all = every("examples/wasm");
    assert!(all.len() >= 7000, "{} programs", all.len());
    let dir = fresh("programs");
    let mut script = String::new();
    for (name, src) in all.iter().skip(part).step_by(10) {
        let file = name.as_str();
        let module = lowered(src);
        let vm = run(&module).unwrap_or_else(|e| panic!("{file}: {e}"));
        let jit = run_with(&module, &mut Vec::new(), Engine::Jit);
        let jit = jit.unwrap_or_else(|e| panic!("{file}: {e}"));
        assert_eq!(vm, jit, "{file}: interpreter, then machine code");
        let path = dir.join(name);
        std::fs::write(&path, src).expect("write");
        let path = path.to_str().expect("UTF-8");
        let json = ["vm", "jit"].map(|engine| {
            let said = ruchy_says(&["run", "--engine", engine, path]);
            assert_eq!(said.trim(), vm.trim(), "{file}: {engine}");
            let said = ruchy_says(&["run", "--engine", engine, "--format", "json", path]);
            let name = format!("\"engine\":\"{engine}\"");
            assert!(said.contains(&name), "{file}: {said}");
            said.replace(&name, "")
        });
        assert_eq!(json[0], json[1], "{file}: as JSON");
        let rust = ruchy::rust::emit(&module, file).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(!rust.is_empty(), "{file}: no Rust");
        let wasm = direct(src);
        assert!(wasm.len() < 4096, "{file}: {} bytes of WASM", wasm.len());
        assert!(!wasm.windows(4).any(|w| w == b"wasi"), "{file}: WASI");
        script += &gives(file, src, &wasm, vm.trim());
    }
    std::fs::remove_dir_all(&dir).expect("remove");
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

macro_rules! parts {
    ($of:ident: $($name:ident $part:expr),*) => {
        $(#[test]
        fn $name() {
            $of($part);
        })*
    };
}

parts!(tenth: programs_0 0, programs_1 1, programs_2 2, programs_3 3, programs_4 4);
parts!(tenth: programs_5 5, programs_6 6, programs_7 7, programs_8 8, programs_9 9);
parts!(in_rust: in_rust_0 0, in_rust_1 1, in_rust_2 2, in_rust_3 3);

/// Programs whose Rust, compiled by `rustc -O`, has to give the same. `ruchy
/// bench` asks that of `EXPORTED`.
const IN_RUST: [&str; 31] = [
    "bellman_ford_path",
    "bezier_curve_eval",
    "bisection_root",
    "black_scholes_mc",
    "cellular_traffic",
    "conjugate_gradient",
    "crc32_checksum",
    "dft_spectrum",
    "floyd_warshall_4x4",
    "gaussian_elim_3x3",
    "huffman_tree_sum",
    "k_means_1d",
    "knapsack_01_dp",
    "levenshtein_edit",
    "mandelbrot_escape",
    "matrix_2d_stencil",
    "monte_carlo_pi",
    "newton_raphson_sys",
    "pagerank_graph",
    "particle_swarm_vec",
    "prime_sieve_count",
    "ray_sphere_trace",
    "rk4_orbital_2body",
    "runge_kutta_sir_age",
    "schrodinger_1d",
    "simpson_quadrature",
    "spring_cloth_1d",
    "state_machine_fsm",
    "verlet_pendulum_2d",
    "quinquemillennial_5000_sovereign_apex",
    "septemmillennial_7000_sovereign_apex",
];

/// One of four parts of them.
fn in_rust(part: usize) {
    for name in IN_RUST.iter().skip(part).step_by(4) {
        let file = format!("examples/wasm/{name}.ruchy");
        rust_agrees(&std::fs::read_to_string(file).expect("the program"));
    }
}

/// Programs and functions of theirs that their WASM exports next to `main`.
const EXPORTED: [(&str, &[&str]); 20] = [
    ("boids_1d", &["step"]),
    ("complex_oscillator", &[]),
    ("epidemic_sir", &["ds"]),
    ("game_of_life", &[]),
    ("gray_scott_rd", &["react_u", "react_v"]),
    ("heat_diffusion_2d", &[]),
    ("ising_2d", &["local_field"]),
    ("kalman_1d", &["kalman_gain"]),
    ("lattice_boltzmann_1d", &["collide"]),
    ("lorenz_attractor", &["dx", "dy", "dz"]),
    ("lotka_volterra", &[]),
    ("markov_chain", &["blend"]),
    ("nbody_gravity", &["inv_sqrt"]),
    ("option_binomial", &["call_payoff"]),
    ("pendulum_rk4", &["sin_approx"]),
    ("pid_controller", &["pid_step"]),
    ("rule110_ca", &[]),
    ("signal_fir_filter", &["gain"]),
    ("verlet_spring", &[]),
    ("wave_2d_fdtd", &["stencil"]),
];

/// Their WASM stays small with the exports and gives the same, and the Rust
/// that `ruchy bench` builds does too.
#[test]
fn programs_with_exports_agree_with_their_rust() {
    let mut script = String::new();
    for (name, exports) in EXPORTED {
        let file = format!("examples/wasm/{name}.ruchy");
        let said = ruchy_says(&["bench", "--runs", "1", "--rust", "--format", "json", &file]);
        assert!(said.contains("\"parity\":true"), "{file}: {said}");
        assert!(said.contains("\"rust_median_ms\":"), "{file}: {said}");
        let src = std::fs::read_to_string(&file).expect("the program");
        let wasm = ruchy::wasm::emit::emit_direct(&lowered(&src), exports);
        let wasm = wasm.unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(wasm.len() < 4096, "{file}: {} bytes of WASM", wasm.len());
        assert!(!wasm.windows(4).any(|w| w == b"wasi"), "{file}: WASI");
        let value = ruchy_says(&["run", "--engine", "vm", &file]);
        script += &gives(&file, &src, &wasm, value.trim());
    }
    in_one_wasmtime(&script);
}

/// Modules that are larger than 4 KiB as WASM.
const LARGE: [&str; 1] = ["kernel_lora_forward.wasm"];

/// Every YAML module is baked, checked again from its bundle, and small. Some
/// are baked by themselves too, which has to give the same bundle.
#[test]
fn yaml_modules_are_baked_and_verified() {
    let all = fresh("modules");
    let from = all.to_str().expect("UTF-8");
    let mut script = Command::new(env!("CARGO_BIN_EXE_ruchy"));
    let script = script.args(["run", "scripts/examples.ruchy", "--", "examples/yaml", from]);
    assert!(script.status().expect("ruchy starts").success());
    let modules = files(from, "yaml");
    let count = modules.len();
    assert!(count >= 1021, "{count} modules");
    let out = fresh("yaml");
    let dir = out.to_str().expect("UTF-8");
    let said = ruchy_says(&["bake", "--dir", from, "--out", dir]);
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
    let index = out.join("INDEX.txt");
    let mut bytes = std::fs::read(&index).expect("the index");
    bytes[0] ^= 1;
    std::fs::write(&index, bytes).expect("write");
    let bad = ruchy(&["bake", "--verify-dir", dir]);
    assert!(!bad.status.success(), "a changed index is found");
    for dir in [all, out] {
        std::fs::remove_dir_all(dir).expect("remove");
    }
}

/// What a release uploads as the dataset is made by a script, which has to write the modules of the table too.
#[test]
fn the_export_of_the_dataset_holds_every_module() {
    let dir = fresh("export_of_the_dataset");
    let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .args(["run", "scripts/export-hf-bundle.ruchy", "--", "--out"])
        .arg(&dir)
        .env("RUCHY", env!("CARGO_BIN_EXE_ruchy"))
        .env_remove("HF_TOKEN")
        .output()
        .expect("ruchy starts");
    assert!(out.status.success(), "{out:?}");
    let list = std::fs::read_to_string(dir.join("dataset/ruchy-source-corpus.jsonl"));
    let list = list.expect("the list of files");
    let modules = every("examples/yaml");
    let of_modules = "{\"path\":\"examples/yaml/";
    let listed = list.lines().filter(|l| l.starts_with(of_modules)).count();
    assert_eq!((listed, modules.len()), (1021, 1021));
    for (name, _) in modules {
        assert!(
            list.contains(&format!("{of_modules}{name}\"")),
            "{name} is not exported"
        );
    }
    std::fs::remove_dir_all(&dir).expect("remove");
}

/// A table that names a file or a number that is not there gives an error, not a program with a hole.
#[test]
fn a_wrong_table_of_variants_is_an_error() {
    let dir = fresh("a_wrong_table");
    std::fs::write(dir.join("k.ruchy"), "def main : Int := 1\n").expect("write");
    let by_table = |table: &str| {
        std::fs::write(dir.join("variants.txt"), table).expect("write");
        let mut script = Command::new(env!("CARGO_BIN_EXE_ruchy"));
        script
            .args(["run", "scripts/examples.ruchy", "--"])
            .arg(&dir);
        script.output().expect("ruchy starts")
    };
    // The second kind has fewer numbers than the first.
    std::fs::write(dir.join("two.ruchy"), "def main : Int := 1 + 2\n").expect("write");
    let left = by_table("= two.ruchy 1 2\na.ruchy 7 8\n= k.ruchy 2\nb.ruchy 9\n");
    assert!(!left.status.success(), "{left:?}");
    let right = by_table("= k.ruchy 1\na.ruchy 7\n");
    assert!(right.status.success(), "{right:?}");
    let text = String::from_utf8(right.stdout).expect("UTF-8");
    assert!(text.contains("def main : Int := 7"), "{text}");
    for wrong in [
        "",
        "= gone.ruchy 1\na.ruchy 7\n",
        "= k.ruchy 5\na.ruchy 7\n",
        "= k.ruchy 1\na.ruchy 7 8\n",
        "= k.ruchy 1\na.ruchy 7\na.ruchy 8\n",
        "= k.ruchy 1\nk.ruchy 7\n",
        "= k.ruchy 1\na.ruchy x\n",
        "= k.ruchy 1\na.ruchy 7\n./a.ruchy 8\n",
        "= k.ruchy 1\n../a.ruchy 7\n",
        "= k.ruchy 1\na.txt 7\n",
        "= k.ruchy 1\na\\b.ruchy 7\n",
        "= variants.txt 1\na.ruchy 7\n",
        "= k.ruchy 1 1\na.ruchy 7 8\n",
        "= k.ruchy 1\n",
        "= k.ruchy 1\n= k.ruchy 1\na.ruchy 7\n",
    ] {
        assert!(!by_table(wrong).status.success(), "{wrong}");
    }
    // A name that begins with a digit is a name, not a place.
    std::fs::write(dir.join("2d.ruchy"), "def main : Int := 1\n").expect("write");
    let digit = by_table("= 2d.ruchy 1\n3d.ruchy 7\n");
    assert!(digit.status.success(), "{digit:?}");
    // Byte 1 comes before each name, and not every awk reads a byte 0.
    for end in ["\u{1}", "\0"] {
        let text = format!("def main : Int := 1\n{end}");
        std::fs::write(dir.join("2d.ruchy"), text).expect("write");
        assert!(!by_table("= k.ruchy 1\na.ruchy 7\n").status.success());
    }
    std::fs::remove_file(dir.join("2d.ruchy")).expect("remove");
    // What an editor leaves, and a folder, are no programs.
    std::os::unix::fs::symlink("gone", dir.join(".#k.ruchy")).expect("link");
    std::fs::create_dir(dir.join("folder.yaml")).expect("folder");
    let other = by_table("= k.ruchy 1\na.ruchy 7\n");
    assert!(other.status.success(), "{other:?}");
    std::os::unix::fs::symlink("gone", dir.join("dead.ruchy")).expect("link");
    assert!(!by_table("= k.ruchy 1\na.ruchy 7\n").status.success());
    std::fs::remove_file(dir.join("dead.ruchy")).expect("remove");
    // As on a full disk: files can be made, and nothing written to them.
    std::fs::write(dir.join("variants.txt"), "= k.ruchy 1\na.ruchy 7\n").expect("write");
    let into = |before: &str, out: &str| {
        let mut script = Command::new("bash");
        script.arg("-c").arg(format!(
            "{before} exec \"$RUCHY\" run scripts/examples.ruchy -- \"$1\" {out}"
        ));
        script
            .env("RUCHY", env!("CARGO_BIN_EXE_ruchy"))
            .arg("_")
            .arg(&dir)
            .arg(dir.join("out\\t"));
        script.output().expect("bash starts").status.success()
    };
    assert!(into("", "\"$2\""));
    assert!(!into("trap '' XFSZ; ulimit -f 0;", "\"$2\""));
    assert!(!into("", "> /dev/full"));
    // One byte too long, and that is the last newline.
    let long = format!("def main : Int := 1\n-- {}\n", "x".repeat(1001));
    std::fs::write(dir.join("k.ruchy"), long).expect("write");
    assert!(into("", "\"$2\""));
    assert!(!into("trap '' XFSZ; ulimit -f 1;", "\"$2\""));
    std::fs::remove_dir_all(&dir).expect("remove");
}
