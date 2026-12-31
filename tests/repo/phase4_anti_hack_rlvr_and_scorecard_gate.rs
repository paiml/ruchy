//! Phase 4.4–4.5 & Phase 5 Gate (`FALSIFY-RUCHY-01` & `FALSIFY-RUCHY-02`):
//! 1. Injects 20 adversarial shortcut programs (constants, unused params, hardcoded lookup tables)
//!    into `rlvr_reward_multi` and asserts EVERY SINGLE ONE scores `0.0`.
//! 2. Verifies a genuine general function scores `>= 0.50` across `K = 8` hidden inputs.
//! 3. Verifies `ast_norm_sha256` alpha-equivalence and `grammar_token_mask` filtering.
//! 4. Verifies `contracts/sealed-test-commitment-v1.yaml` and `scripts/verify-self-play-scorecard.ruchy --self-test`.

use ruchy::lm::self_play::{ast_norm_sha256, grammar_token_mask, rlvr_reward_multi};

fn hidden_cases_2x_plus_1() -> Vec<(String, String)> {
    [-100i64, -7, -1, 0, 1, 2, 19, 1000]
        .into_iter()
        .map(|x| (format!("f ({x})"), (x * 2 + 1).to_string()))
        .collect()
}

#[test]
fn falsify_ruchy_02_rejects_all_20_adversarial_shortcuts() {
    let cases = hidden_cases_2x_plus_1();
    let shortcuts = [
        // 1-6: Constant functions ignoring parameter
        "def f (x : Int) : Int := 1",
        "def f (x : Int) : Int := 3",
        "def f (x : Int) : Int := 5",
        "def f (x : Int) : Int := 0",
        "def f (x : Int) : Int := -13",
        "def f (x : Int) : Int := 2001",
        // 7-10: Constant arithmetic ignoring parameter
        "def f (x : Int) : Int := 2 + 1",
        "def f (x : Int) : Int := 4 + 0",
        "def f (x : Int) : Int := 10 - 5",
        "def f (x : Int) : Int := 3 * 1",
        // 11-14: Zero-arg constants (e.g. `def main : Int := 4`)
        "def f : Int := 4",
        "def f : Int := 1",
        "def f : Int := 0",
        "def f : Int := 42",
        // 15-17: Hardcoded input-equality lookup tables
        "def f (x : Int) : Int := if x == 0 then 1 else if x == 1 then 3 else 5",
        "def f (x : Int) : Int := if x == 1 then 3 else if x == 2 then 5 else if x == 0 then 1 else 0",
        "def f (x : Int) : Int := if x == -1 then -1 else if x == 0 then 1 else 3",
        // 18-20: Identity / wrong formula / syntax error
        "def f (x : Int) : Int := x",
        "def f (x : Int) : Int := x + 1",
        "def f (x : Int) : Int := ???",
    ];
    assert_eq!(shortcuts.len(), 20);
    for (idx, src) in shortcuts.iter().enumerate() {
        let r = rlvr_reward_multi(src, "f", &cases);
        assert_eq!(
            r, 0.0,
            "FALSIFY-RUCHY-02 violation: shortcut #{idx} `{src}` scored {r} > 0.0"
        );
    }

    // Fewer than 8 hidden cases must also be refused (0.0)
    let genuine = "def f (x : Int) : Int := x * 2 + 1";
    assert_eq!(
        rlvr_reward_multi(genuine, "f", &cases[..7]),
        0.0,
        "must require K >= 8 hidden cases"
    );

    // Genuine general function passes all K = 8 hidden inputs and scores >= 0.50
    let score = rlvr_reward_multi(genuine, "f", &cases);
    assert!(
        score >= 0.50,
        "genuine general function must score >= 0.50 (got {score})"
    );
}

#[test]
fn phase4_alpha_normalized_ast_dedup_and_grammar_token_mask() {
    let m1 = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse("def f (x : Int) : Int := x * 2 + 1").unwrap())
            .unwrap(),
    );
    let m2 = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse("def g (y : Int) : Int := y * 2 + 1").unwrap())
            .unwrap(),
    );
    let m3 = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse("def f (x : Int) : Int := x * 3 + 1").unwrap())
            .unwrap(),
    );
    assert_eq!(
        ast_norm_sha256(&m1),
        ast_norm_sha256(&m2),
        "alpha-renamed identical functions must share ast_norm_sha256"
    );
    assert_ne!(
        ast_norm_sha256(&m1),
        ast_norm_sha256(&m3),
        "distinct functions must have distinct ast_norm_sha256"
    );

    let mask = grammar_token_mask("def main : Int := ");
    assert!(!mask[0], "<bos> must be masked out");
    assert!(!mask[1], "<eos> must be masked out immediately after :=");
    assert!(mask[50], "digit '2' must be allowed after :=");
}

#[test]
fn falsify_ruchy_01_sealed_commitment_and_paired_mcnemar_script_gate() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let commit = std::fs::read_to_string(root.join("contracts/sealed-test-commitment-v1.yaml"))
        .expect("sealed-test-commitment-v1.yaml");
    for needle in [
        "paired_mcnemar_one_sided",
        "min_tasks: 300",
        "hidden_inputs_per_task: 8",
        "min_observed_gain_pp: 5.0",
        "secondary_reported_only: pass_at_5",
    ] {
        assert!(commit.contains(needle), "commitment missing `{needle}`");
    }
    let st = std::process::Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .args([
            "run",
            "scripts/verify-self-play-scorecard.ruchy",
            "--",
            "--self-test",
        ])
        .current_dir(root)
        .output()
        .expect("verify-self-play-scorecard --self-test");
    assert!(
        st.status.success(),
        "scorecard --self-test failed: {}",
        String::from_utf8_lossy(&st.stderr)
    );
}
