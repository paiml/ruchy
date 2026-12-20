//! MILLENNIAL 1,000+ PURE-YAML MODULES & SEPTEMMILLENNIAL 7,000+ SIMS + COMPLETE CLI HELP (v5.800.0).

use std::path::Path;
use std::process::Command;

fn wasmtime_bin() -> Option<String> {
    std::env::var("RUCHY_WASMTIME")
        .ok()
        .filter(|s| !s.is_empty())
}

#[test]
fn wave800_cli_help_documents_all_bake_policy_and_run_flags() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let run_h = Command::new(bin)
        .args(["run", "--help"])
        .output()
        .expect("run help");
    assert!(run_h.status.success());
    assert!(String::from_utf8_lossy(&run_h.stdout).contains("--policy"));

    let bake_h = Command::new(bin)
        .args(["bake", "--help"])
        .output()
        .expect("bake help");
    assert!(bake_h.status.success());
    let bh = String::from_utf8_lossy(&bake_h.stdout);
    for flag in ["--dir", "--verify-dir", "--stats"] {
        assert!(bh.contains(flag), "bake --help missing {flag}: {bh}");
    }

    let pol_h = Command::new(bin)
        .args(["policy", "--help"])
        .output()
        .expect("policy help");
    assert!(pol_h.status.success());
    let ph = String::from_utf8_lossy(&pol_h.stdout);
    for flag in [
        "--self-test",
        "--emit",
        "--verify",
        "--inspect",
        "--observe",
        "--select",
        "--train",
        "--train-dir",
        "--eval",
        "--diff",
        "--promote",
    ] {
        assert!(ph.contains(flag), "policy --help missing {flag}: {ph}");
    }
}

#[test]
fn wave800_millennial_1000_yaml_batch_baked_and_stats_verified() {
    let yaml_count = std::fs::read_dir("examples/yaml")
        .expect("read examples/yaml")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("yaml"))
        .count();
    assert!(
        yaml_count >= 1000,
        "expected >= 1000 yaml modules, got {yaml_count}"
    );

    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w800-yaml-{}", std::process::id()));
    let src_dir = root.join("src");
    let out_dir = root.join("out");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&src_dir).expect("mkdir");
    for i in 1..100 {
        let name = format!("yaml_mil_game_{i:03}.yaml");
        std::fs::copy(Path::new("examples/yaml").join(&name), src_dir.join(&name)).expect("copy");
    }
    for i in 1..=100 {
        let name = format!("yaml_mil_kernel_{i:03}.yaml");
        std::fs::copy(Path::new("examples/yaml").join(&name), src_dir.join(&name)).expect("copy");
    }
    let apex = "millennial_1000_yaml_sovereign_apex.yaml";
    std::fs::copy(Path::new("examples/yaml").join(apex), src_dir.join(apex)).expect("copy apex");

    let bk = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&src_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake --dir");
    assert!(
        bk.status.success() && String::from_utf8_lossy(&bk.stdout).contains("baked 200 bundles"),
        "bake failed: {}",
        String::from_utf8_lossy(&bk.stderr)
    );
    let st = Command::new(bin)
        .args(["bake", "--stats"])
        .arg(&out_dir)
        .output()
        .expect("bake --stats");
    let st_out = String::from_utf8_lossy(&st.stdout);
    assert!(
        st.status.success(),
        "stats failed: {}",
        String::from_utf8_lossy(&st.stderr)
    );
    assert!(st_out.contains("\"bundles\":200"), "stdout={st_out}");
    assert!(st_out.contains("\"all_sub_4kib\":true"), "stdout={st_out}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn wave800_septemmillennial_7000_sims_and_apex_four_way_bit_exact() {
    let sim_count = std::fs::read_dir("examples/wasm")
        .expect("read examples/wasm")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("ruchy"))
        .count();
    assert!(sim_count >= 7000, "expected >= 7000 sims, got {sim_count}");

    let mut names: Vec<String> = (1..1000)
        .map(|i| format!("septem_sim_{i:03}.ruchy"))
        .collect();
    names.push("septemmillennial_7000_sovereign_apex.ruchy".to_string());
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w800-sims-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");

    for (idx, name) in names.iter().enumerate() {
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
        if let Some(ref wt_bin) = wt {
            if idx % 50 == 0 || idx == 999 {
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

    // 4th engine (transpiled Rust with rustc -O) on Apex #7000
    let apex_src =
        std::fs::read_to_string("examples/wasm/septemmillennial_7000_sovereign_apex.ruchy")
            .expect("read");
    let apex_mod = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(&apex_src).expect("parse")).expect("check"),
    );
    let vm_val: f64 = ruchy::vm::run(&apex_mod)
        .expect("vm")
        .trim()
        .parse()
        .expect("f64");
    let rs = ruchy::rust::emit(&apex_mod, "septemmillennial_7000_sovereign_apex.ruchy")
        .expect("emit rs");
    let rs_path = dir.join("apex7000.rs");
    let exe_path = dir.join("apex7000");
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
        "VM != Rust on Apex #7000"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
