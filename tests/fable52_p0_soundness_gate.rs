//! Fable52 P0/P1 Soundness Gate:
//! 1. `ruchy build` and `ruchy build --prove` MUST reject secret-dependent fault programs (P0-1).
//! 2. `ruchy build --strict` without `--prove` MUST fail loudly (P1-8).
//! 3. `ruchy lm --self-play --emit-dir` MUST label 0-obligation rounds `no-obligations` (never `proved`)
//!    and Rattle stubs `stub-unchecked` (never `checked`) (P1-9), and reject secret-dependent faults.

use std::process::Command;

#[test]
fn fable52_p0_build_rejects_secret_fault_and_strict_without_prove() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let td = std::env::temp_dir().join(format!("ruchy-f52-p0-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&td);
    std::fs::create_dir_all(&td).expect("mkdir");

    // 1. Secret-dependent division by zero must be rejected by `ruchy build` (and `--prove`)
    let secret_src = td.join("secret_div.ruchy");
    std::fs::write(
        &secret_src,
        "def f (s : Secret Int) : Int := 10 / reveal s\ndef main : Int := f (secret 2)\n",
    )
    .expect("write secret_src");
    let out_bin = td.join("secret_bin");
    let b1 = Command::new(bin)
        .args([
            "build",
            secret_src.to_str().unwrap(),
            "-o",
            out_bin.to_str().unwrap(),
        ])
        .output()
        .expect("build secret");
    assert!(
        !b1.status.success(),
        "ruchy build MUST reject secret-dependent fault program"
    );

    if std::env::var_os("RUCHY_LEAN").is_some() {
        let b2 = Command::new(bin)
            .args([
                "build",
                "--prove",
                secret_src.to_str().unwrap(),
                "-o",
                out_bin.to_str().unwrap(),
            ])
            .output()
            .expect("build --prove secret");
        assert!(
            !b2.status.success(),
            "ruchy build --prove MUST reject secret-dependent fault program"
        );
    }

    // 2. `ruchy build --strict` without `--prove` must fail loudly (P1-8)
    let ok_src = td.join("ok.ruchy");
    std::fs::write(&ok_src, "def main : Int := 42\n").expect("write ok");
    let s1 = Command::new(bin)
        .args([
            "build",
            "--strict",
            ok_src.to_str().unwrap(),
            "-o",
            out_bin.to_str().unwrap(),
        ])
        .output()
        .expect("build --strict");
    assert!(
        !s1.status.success(),
        "ruchy build --strict without --prove MUST fail loudly"
    );
    assert!(
        String::from_utf8_lossy(&s1.stderr).contains("--strict requires --prove"),
        "expected clear error, got: {}",
        String::from_utf8_lossy(&s1.stderr)
    );

    // 3. Self-play honest trust labels (P1-9): 0-obligation => no-obligations, Rattle => stub-unchecked
    let init_apr = td.join("init.apr");
    let out_apr = td.join("out.apr");
    let emit_dir = td.join("triples");
    assert!(Command::new(bin)
        .args(["lm", "--init", init_apr.to_str().unwrap()])
        .status()
        .expect("init")
        .success());
    assert!(Command::new(bin)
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
            emit_dir.to_str().unwrap(),
        ])
        .status()
        .expect("self-play")
        .success());
    let manifest = std::fs::read_to_string(emit_dir.join("triples.jsonl")).expect("read triples");
    let b0 = ruchy::lm::self_play::verify_bundle("def main : Int := 42\n", Some("42"), false)
        .expect("0-obligation program verifies");
    assert_eq!(b0.total, 0);
    assert_eq!(b0.lean_status, "no-obligations");
    assert!(
        ruchy::lm::self_play::verify_bundle(
            "def f (s : Secret Int) : Int := 10 / reveal s\ndef main : Int := f (secret 2)\n",
            None,
            false
        )
        .is_none(),
        "self_play::verify_bundle MUST reject secret-dependent fault program"
    );
    assert!(
        manifest.contains("\"rattle\":{\"file\":\"round_1.rt\"")
            && manifest.contains("\"status\":\"stub-unchecked\""),
        "Rattle stub must record stub-unchecked: {manifest}"
    );
    assert!(
        !manifest.contains("\"status\":\"checked\""),
        "Rattle stub must never claim checked: {manifest}"
    );

    let _ = std::fs::remove_dir_all(&td);
}
