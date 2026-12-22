//! Fable52 P0/P1 Soundness Gate:
//! 1. `ruchy build`, `ruchy build --prove`, `ruchy bake`, and `lm::self_play::verify_bundle`
//!    MUST reject real `SECRET_DIV` programs at `oblige::secret` ("would tell of the secret") (P0-1).
//! 2. `ruchy build --strict` without `--prove` MUST fail loudly (P1-8).
//! 3. `ruchy lm --self-play --emit-dir` MUST label 0-obligation rounds `no-obligations` (never `proved`)
//!    and unchecked Rattle output `emitted-unchecked` (never `checked`) (P1-9).

use std::process::Command;

const SECRET_DIV: &str = "def f (k : secret Int) (d : Int) : secret Int := d / k\n\
                          def main : Int := 1\n";

#[test]
fn fable52_p0_build_rejects_secret_fault_and_strict_without_prove() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let td = std::env::temp_dir().join(format!("ruchy-f52-p0-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&td);
    std::fs::create_dir_all(&td).expect("mkdir");

    // 1. Real SECRET_DIV syntax must pass parse+check and fail specifically at oblige::secret
    let secret_src = td.join("secret_div.ruchy");
    std::fs::write(&secret_src, SECRET_DIV).expect("write secret_src");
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
    assert!(!b1.status.success(), "ruchy build MUST reject SECRET_DIV");
    let b1_err = String::from_utf8_lossy(&b1.stderr);
    assert!(
        b1_err.contains("would tell of the secret"),
        "ruchy build must fail at oblige::secret, got: {b1_err}"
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
            "ruchy build --prove MUST reject SECRET_DIV"
        );
        let b2_err = String::from_utf8_lossy(&b2.stderr);
        assert!(
            b2_err.contains("would tell of the secret"),
            "ruchy build --prove must fail at oblige::secret, got: {b2_err}"
        );
    }

    // bake must also reject SECRET_DIV at oblige::secret
    let bake_out = Command::new(bin)
        .args([
            "bake",
            secret_src.to_str().unwrap(),
            "--out",
            td.join("bake_secret").to_str().unwrap(),
        ])
        .output()
        .expect("bake secret");
    assert!(
        !bake_out.status.success(),
        "ruchy bake MUST reject SECRET_DIV"
    );
    let bake_err = String::from_utf8_lossy(&bake_out.stderr);
    assert!(
        bake_err.contains("would tell of the secret"),
        "ruchy bake must fail at oblige::secret, got: {bake_err}"
    );

    // self_play::verify_bundle must reject SECRET_DIV
    assert!(
        ruchy::lm::self_play::verify_bundle(SECRET_DIV, None, false).is_none(),
        "self_play::verify_bundle MUST reject SECRET_DIV"
    );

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

    // 3. Self-play honest trust labels (P1-9): 0-obligation => no-obligations, Rattle without a checker => emitted-unchecked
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
    let rattle = manifest
        .split_once("\"rattle\":{\"file\":\"round_1.rt\"")
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(entry, _)| entry)
        .expect("manifest has a rattle entry");
    assert!(
        rattle.ends_with("\"status\":\"emitted-unchecked\""),
        "Rattle output that no checker saw must record emitted-unchecked: {manifest}"
    );
    assert!(
        !manifest.contains("\"status\":\"checked\""),
        "Rattle must never claim checked: {manifest}"
    );

    let _ = std::fs::remove_dir_all(&td);
}
