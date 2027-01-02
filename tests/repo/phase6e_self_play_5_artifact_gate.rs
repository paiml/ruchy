//! Phase 6E Gate: Teacher/Student `--self-play --emit-dir` emits all 5 artifacts
//! (`.ruchy`, `.rs`, `.lean`, `.rt`, `.contract.yaml`) + SHA-256-sealed `triples.jsonl`,
//! closing all 7 Fable52 adversarial findings (per-artifact status, proof-bound elision,
//! Lean live check + non-vacuous mutation gate, symlink refusal, release rustc -O parity).

use std::process::Command;

#[test]
fn phase6e_self_play_5_artifact_emission_mutation_and_security_gate() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let td = std::env::temp_dir().join(format!("ruchy-p6e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&td);
    std::fs::create_dir_all(&td).expect("mkdir");

    let init_apr = td.join("init.apr");
    let out_apr = td.join("out.apr");
    let emit_dir = td.join("triples");

    assert!(Command::new(bin)
        .args(["lm", "--init", init_apr.to_str().unwrap()])
        .status()
        .expect("init")
        .success());

    // 1. Symlink refusal on --emit-dir (Fable52 #3)
    #[cfg(unix)]
    {
        let real_target = td.join("real_target");
        std::fs::create_dir_all(&real_target).expect("mkdir target");
        let sym = td.join("sym_emit");
        std::os::unix::fs::symlink(&real_target, &sym).expect("symlink");
        let bad = Command::new(bin)
            .args([
                "lm",
                "--self-play",
                init_apr.to_str().unwrap(),
                init_apr.to_str().unwrap(),
                "--rounds",
                "1",
                "--out",
                out_apr.to_str().unwrap(),
                "--emit-dir",
                sym.to_str().unwrap(),
            ])
            .output()
            .expect("symlink run");
        assert!(
            !bad.status.success(),
            "symlink --emit-dir must be refused: {:?}",
            bad
        );
    }

    // 2. Proof-bound elision without RUCHY_LEAN (Fable52 #1 & #2): lean_status must be emitted-unchecked, proved=0
    let no_lean_dir = td.join("triples_no_lean");
    let sp_no_lean = Command::new(bin)
        .env_remove("RUCHY_LEAN")
        .args([
            "lm",
            "--self-play",
            init_apr.to_str().unwrap(),
            init_apr.to_str().unwrap(),
            "--rounds",
            "1",
            "--out",
            td.join("out_nl.apr").to_str().unwrap(),
            "--emit-dir",
            no_lean_dir.to_str().unwrap(),
        ])
        .output()
        .expect("self-play no lean");
    assert!(sp_no_lean.status.success());
    let nl_manifest =
        std::fs::read_to_string(no_lean_dir.join("triples.jsonl")).expect("read nl triples");
    assert!(
        nl_manifest.contains("\"lean\":{\"file\":\"round_1.lean\"")
            && nl_manifest.contains("\"status\":\"emitted-unchecked\"")
            && nl_manifest.contains("\"proved\":0"),
        "without RUCHY_LEAN, must record emitted-unchecked and proved=0: {nl_manifest}"
    );
    // --strict without RUCHY_LEAN must fail closed
    let strict_no_lean = Command::new(bin)
        .env_remove("RUCHY_LEAN")
        .args([
            "lm",
            "--self-play",
            init_apr.to_str().unwrap(),
            init_apr.to_str().unwrap(),
            "--rounds",
            "1",
            "--out",
            td.join("out_snl.apr").to_str().unwrap(),
            "--emit-dir",
            td.join("triples_snl").to_str().unwrap(),
            "--strict",
        ])
        .output()
        .expect("strict no lean");
    assert!(
        !strict_no_lean.status.success(),
        "--strict without RUCHY_LEAN must fail closed"
    );

    // 3. Full 3-round self-play with current environment (live RUCHY_LEAN on intel/CI)
    let sp = Command::new(bin)
        .args([
            "lm",
            "--self-play",
            init_apr.to_str().unwrap(),
            init_apr.to_str().unwrap(),
            "--rounds",
            "3",
            "--out",
            out_apr.to_str().unwrap(),
            "--emit-dir",
            emit_dir.to_str().unwrap(),
        ])
        .output()
        .expect("lm --self-play --emit-dir");
    assert!(
        sp.status.success(),
        "self-play failed: stdout={} stderr={}",
        String::from_utf8_lossy(&sp.stdout),
        String::from_utf8_lossy(&sp.stderr)
    );
    let sp_out = String::from_utf8_lossy(&sp.stdout);
    assert!(
        sp_out.contains("\"emitted_bundles\":3"),
        "expected emitted_bundles:3, got {sp_out}"
    );

    let manifest = std::fs::read_to_string(emit_dir.join("triples.jsonl")).expect("read triples");
    assert_eq!(manifest.lines().count(), 3, "expected 3 JSONL rows");

    let lean_bin = std::env::var_os("RUCHY_LEAN");
    for k in 1..=3 {
        let ruchy_p = emit_dir.join(format!("round_{k}.ruchy"));
        let rs_p = emit_dir.join(format!("round_{k}.rs"));
        let lean_p = emit_dir.join(format!("round_{k}.lean"));
        let rt_p = emit_dir.join(format!("round_{k}.rt"));
        let pv_p = emit_dir.join(format!("round_{k}.contract.yaml"));

        for p in [&ruchy_p, &rs_p, &lean_p, &rt_p, &pv_p] {
            assert!(p.exists(), "missing {}", p.display());
            assert!(
                !std::fs::read_to_string(p).unwrap().trim().is_empty(),
                "empty {}",
                p.display()
            );
        }

        // Release rustc -O execution parity against ruchy run (Fable52 #2)
        let r_run = Command::new(bin)
            .args(["run", ruchy_p.to_str().unwrap()])
            .output()
            .expect("ruchy run");
        assert!(r_run.status.success(), "ruchy run round_{k} failed");
        let exe_p = td.join(format!("round_{k}_bin"));
        let rc = Command::new("rustc")
            .args(["-O", rs_p.to_str().unwrap(), "-o", exe_p.to_str().unwrap()])
            .output()
            .expect("rustc");
        assert!(
            rc.status.success(),
            "rustc -O round_{k}.rs failed: {}",
            String::from_utf8_lossy(&rc.stderr)
        );
        let rs_run = Command::new(&exe_p).output().expect("run compiled rs");
        assert!(rs_run.status.success());
        assert_eq!(
            String::from_utf8_lossy(&r_run.stdout).trim(),
            String::from_utf8_lossy(&rs_run.stdout).trim(),
            "round_{k} Ruchy vs rustc -O stdout mismatch"
        );

        // Live Lean proof check when RUCHY_LEAN is set
        if let Some(ref lean) = lean_bin {
            let lc = Command::new(lean).arg(&lean_p).output().expect("lean");
            assert!(
                lc.status.success(),
                "Lean failed on round_{k}.lean: stdout={} stderr={}",
                String::from_utf8_lossy(&lc.stdout),
                String::from_utf8_lossy(&lc.stderr)
            );
        }
    }

    // 4. Without the `if` guard of round_2 nothing may count as proven (Fable52 #4)
    if let Some(ref lean) = lean_bin {
        assert!(
            manifest.contains("\"status\":\"proved\""),
            "with RUCHY_LEAN set, triples.jsonl must record status:proved"
        );
        let unguarded = td.join("unguarded.ruchy");
        std::fs::write(
            &unguarded,
            "def f (x : Int) : Int := x + 1\ndef main : Int := f 41\n",
        )
        .expect("write unguarded");
        let lean_out = Command::new(bin)
            .args(["lean", unguarded.to_str().unwrap()])
            .output()
            .expect("ruchy lean");
        assert!(lean_out.status.success());
        let bad_lean = td.join("unguarded.lean");
        std::fs::write(&bad_lean, &lean_out.stdout).expect("write bad lean");
        // Nothing is stated of the `+`, so Lean has nothing to prove, and
        // the report says that it is checked when the program runs.
        let text = String::from_utf8_lossy(&lean_out.stdout);
        assert!(text.contains("-- f#0 the result of a `+` fits\n-- not stated"));
        assert!(!text.contains("theorem ob_"), "{text}");
        let check = Command::new(lean).arg(&bad_lean).output().expect("lean");
        assert!(check.status.success(), "a file with no theorem");
        let report = Command::new(bin)
            .args(["prove", "--strict", unguarded.to_str().unwrap()])
            .output()
            .expect("ruchy prove");
        let said = String::from_utf8_lossy(&report.stdout);
        assert!(!report.status.success(), "{said}");
        assert!(
            said.contains("1 obligations: 0 proven, 1 checked at run time"),
            "{said}"
        );
    }

    // 5. End-to-end HF bundle export with --triples re-verifies all 15 file SHA-256s on disk
    let hf_out = td.join("hf_bundle");
    let hf = Command::new(bin)
        .env("RUCHY", bin)
        .env_remove("HF_TOKEN")
        .env_remove("HF_REPO")
        .args([
            "run",
            "scripts/export-hf-bundle.ruchy",
            "--",
            "--out",
            hf_out.to_str().unwrap(),
            "--lm",
            out_apr.to_str().unwrap(),
            "--triples",
            emit_dir.to_str().unwrap(),
        ])
        .output()
        .expect("export-hf-bundle");
    assert!(
        hf.status.success(),
        "export-hf-bundle --triples failed: stdout={} stderr={}",
        String::from_utf8_lossy(&hf.stdout),
        String::from_utf8_lossy(&hf.stderr)
    );
    assert!(hf_out.join("MANIFEST.sha256").exists());
    assert!(hf_out.join("model/MANIFEST.sha256").exists());
    assert!(hf_out.join("dataset/MANIFEST.sha256").exists());
    assert!(hf_out.join("dataset/ruchy-source-corpus.jsonl").exists());
    assert!(
        String::from_utf8_lossy(&hf.stderr).contains("schema=legacy-v0"),
        "expected legacy-v0 triples report in stderr"
    );

    let _ = std::fs::remove_dir_all(&td);
}
