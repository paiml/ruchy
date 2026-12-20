//! Automated Diet-Cap, Threat-Model, Version-Sync & Apex 4-Way Integrity Gate (v5.900.0).

use std::path::Path;
use std::process::Command;

fn count_rs_lines(dir: &Path, total: &mut usize, max_file: &mut (String, usize)) {
    for ent in std::fs::read_dir(dir).expect("read_dir").flatten() {
        let p = ent.path();
        if p.is_dir() {
            count_rs_lines(&p, total, max_file);
        } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
            let lines = std::fs::read_to_string(&p)
                .expect("read rs")
                .lines()
                .count();
            *total += lines;
            if lines > max_file.1 {
                *max_file = (p.display().to_string(), lines);
            }
        }
    }
}

#[test]
fn wave900_diet_caps_strictly_enforced() {
    let mut total = 0usize;
    let mut max_file = (String::new(), 0usize);
    count_rs_lines(Path::new("src"), &mut total, &mut max_file);
    assert!(
        total < 45_000,
        "diet cap exceeded: src/ has {total} LOC (cap < 45,000)"
    );
    assert!(
        max_file.1 <= 2_000,
        "single-file diet cap exceeded: {} has {} LOC (cap <= 2,000)",
        max_file.0,
        max_file.1
    );
}

#[test]
fn wave900_threat_model_and_claims_json_are_current() {
    let tm = std::fs::read_to_string("THREAT_MODEL.md").expect("read THREAT_MODEL.md");
    assert!(
        !tm.contains("as of the 5.0.1 release"),
        "THREAT_MODEL.md header is stale"
    );
    for needle in [
        "ruchy policy --eval",
        "ruchy policy --promote",
        "ruchy bake --stats",
        "v5.900.0",
    ] {
        assert!(tm.contains(needle), "THREAT_MODEL.md missing `{needle}`");
    }

    let cargo = std::fs::read_to_string("Cargo.toml").expect("read Cargo.toml");
    let pkg_ver = cargo
        .lines()
        .find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"'))
        .expect("Cargo.toml version");
    let claims =
        std::fs::read_to_string("contracts/ruchy-readme-claims.json").expect("read claims json");
    assert!(
        claims.contains(&format!("\"version\": \"{pkg_ver}\"")),
        "contracts/ruchy-readme-claims.json out of sync with Cargo.toml version {pkg_ver}"
    );
}

#[test]
fn wave900_policy_self_test_and_apex_yaml_four_way_bit_exact() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let st = Command::new(bin)
        .args(["policy", "--self-test"])
        .output()
        .expect("policy --self-test");
    assert!(
        st.status.success(),
        "policy --self-test failed: {}",
        String::from_utf8_lossy(&st.stderr)
    );

    let path = "examples/yaml/millennial_1000_yaml_sovereign_apex.yaml";
    let src = std::fs::read_to_string(path).expect("read yaml apex");
    let module = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::yaml::parse(&src).expect("yaml parse")).expect("check"),
    );
    let vm_val: f64 = ruchy::vm::run(&module)
        .expect("vm")
        .trim()
        .parse()
        .expect("f64");
    let mut sink = Vec::new();
    let jit_val: f64 = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
        .expect("jit")
        .trim()
        .parse()
        .expect("f64");
    assert_eq!(
        vm_val.to_bits(),
        jit_val.to_bits(),
        "VM != JIT on YAML apex #1000"
    );

    let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("wasm");
    assert!(wasm.len() < 4096, "YAML apex wasm {} >= 4096", wasm.len());

    let rs = ruchy::rust::emit(&module, path).expect("transpile yaml apex");
    let dir = std::env::temp_dir().join(format!("ruchy-w900-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    let rs_path = dir.join("apex_yaml.rs");
    let exe_path = dir.join("apex_yaml");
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
    let run = Command::new(&exe_path).output().expect("run");
    assert!(run.status.success());
    let rs_val: f64 = String::from_utf8_lossy(&run.stdout)
        .trim()
        .parse()
        .expect("f64");
    assert_eq!(
        vm_val.to_bits(),
        rs_val.to_bits(),
        "VM != Rust on YAML apex #1000"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
