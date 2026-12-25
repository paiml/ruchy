//! Phase 6D — Full CLI contract gate for `ruchy lm` (`--help`, `--init`, `--pretrain`,
//! `--eval`, `--complete` with UTF-8, empty-dir anti-vacuity refusal, and 1-byte tamper refusal).

use std::path::PathBuf;
use std::process::Command;

fn ruchy_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ruchy"))
}

#[test]
fn phase6d_lm_cli_eval_complete_utf8_anti_vacuity_and_tamper_guards() {
    let tmp = std::env::temp_dir().join("ruchy_phase6d_lm_cli");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("empty")).expect("mkdir empty");

    // 1. --help
    let h = Command::new(ruchy_bin())
        .args(["lm", "--help"])
        .output()
        .expect("lm --help");
    assert!(h.status.success());
    assert!(String::from_utf8_lossy(&h.stdout).contains("--self-play"));

    // 2. --init + --eval before pretrain
    let init = tmp.join("init.apr");
    let pre = tmp.join("pre.apr");
    assert!(Command::new(ruchy_bin())
        .args(["lm", "--init", init.to_str().unwrap(), "--seed", "101"])
        .output()
        .expect("init")
        .status
        .success());

    let ev0 = Command::new(ruchy_bin())
        .args(["lm", "--eval", init.to_str().unwrap(), "corpus"])
        .output()
        .expect("eval before");
    assert!(ev0.status.success());
    let j0 = ruchy::json::read(&String::from_utf8_lossy(&ev0.stdout)).expect("ev0 json");
    let ppl0 = match j0.get("perplexity") {
        Some(ruchy::json::Json::Float(v)) => *v,
        other => panic!("missing perplexity: {other:?}"),
    };

    // 3. --pretrain + --eval after pretrain (perplexity strictly drops)
    assert!(Command::new(ruchy_bin())
        .args([
            "lm",
            "--pretrain",
            init.to_str().unwrap(),
            "corpus",
            "--steps",
            "20",
            "--out",
            pre.to_str().unwrap(),
        ])
        .output()
        .expect("pretrain")
        .status
        .success());

    let ev1 = Command::new(ruchy_bin())
        .args(["lm", "--eval", pre.to_str().unwrap(), "corpus"])
        .output()
        .expect("eval after");
    assert!(ev1.status.success());
    let j1 = ruchy::json::read(&String::from_utf8_lossy(&ev1.stdout)).expect("ev1 json");
    let ppl1 = match j1.get("perplexity") {
        Some(ruchy::json::Json::Float(v)) => *v,
        other => panic!("missing perplexity: {other:?}"),
    };
    assert!(
        ppl1 < ppl0,
        "pretraining must reduce held-out corpus perplexity: before={ppl0} after={ppl1}"
    );

    // 4. --complete on both ASCII and non-ASCII UTF-8 prompts
    for prompt in ["def main : Int := ", "é🚀 def main : Int := "] {
        let comp = Command::new(ruchy_bin())
            .args(["lm", "--complete", pre.to_str().unwrap(), prompt])
            .output()
            .expect("complete");
        assert!(
            comp.status.success(),
            "complete failed for `{prompt}`: {}",
            String::from_utf8_lossy(&comp.stderr)
        );
        let cj = ruchy::json::read(&String::from_utf8_lossy(&comp.stdout)).expect("comp json");
        assert!(cj.get("completion").is_some());
    }

    // 5. Anti-vacuity: --eval on empty directory MUST fail
    let empty_ev = Command::new(ruchy_bin())
        .args([
            "lm",
            "--eval",
            pre.to_str().unwrap(),
            tmp.join("empty").to_str().unwrap(),
        ])
        .output()
        .expect("eval empty");
    assert!(!empty_ev.status.success(), "empty dir eval MUST fail");

    // 6. 1-byte tamper refusal on --eval
    let mut tampered = std::fs::read_to_string(&pre).expect("read pre");
    tampered.replace_range(0..1, "Z");
    let bad = tmp.join("bad.apr");
    std::fs::write(&bad, tampered).expect("write bad");
    let bad_ev = Command::new(ruchy_bin())
        .args(["lm", "--eval", bad.to_str().unwrap(), "corpus"])
        .output()
        .expect("eval bad");
    assert!(!bad_ev.status.success(), "tampered .apr MUST fail");

    let _ = std::fs::remove_dir_all(&tmp);
}
