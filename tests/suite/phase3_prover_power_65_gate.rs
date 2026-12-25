//! Phase 3 — Prover Power 65.0 gate:
//! 1. Modularity: every `src/vc*.rs` file is strictly < 1,000 LOC.
//! 2. Soundness: `#print axioms` allowlist rejects `sorryAx`, `Lean.ofReduceBool`,
//!    `Lean.trustCompiler`, and custom axioms, while accepting standard kernel axioms.
//! 3. Defense-in-depth & negative twins: proven `get_unchecked` always carries
//!    `debug_assert!`, and unproven indexing never emits `get_unchecked`.

use std::path::Path;

#[test]
fn phase3_vc_modules_strictly_under_1000_loc() {
    for rel in [
        "src/vc.rs",
        "src/vc_walk.rs",
        "src/vc_lean.rs",
        "src/vc_alg.rs",
        "src/vc_contract.rs",
    ] {
        let content = std::fs::read_to_string(Path::new(rel)).expect(rel);
        let lines = content.lines().count();
        assert!(lines < 1000, "{rel} has {lines} LOC (must be < 1,000 LOC)");
    }
}

#[test]
fn phase3_lean_axiom_allowlist_rejects_unsound_and_accepts_kernel_axioms() {
    let src = r#"
def first_of_two (v : Vec Int n) : Int requires n == 2 := v[0]
def main : Int := first_of_two [10, 20]
"#;
    let module = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(src).expect("parse")).expect("check"),
    );
    let lean_src = ruchy::vc::file(&module, &ruchy::oblige::all(&module, &[]));
    let thm = lean_src
        .lines()
        .find_map(|l| l.strip_prefix("#print axioms "))
        .expect("at least one theorem in lean output")
        .trim()
        .to_string();

    // Negative twins: every unsound axiom must be rejected.
    for bad in [
        format!("\x27{thm}\x27 depends on axioms: [propext, sorryAx]"),
        format!("\x27{thm}\x27 depends on axioms: [propext, Lean.ofReduceBool]"),
        format!("\x27{thm}\x27 depends on axioms: [propext, Lean.trustCompiler]"),
        format!("\x27{thm}\x27 depends on axioms: [my_unsound_custom_axiom]"),
        format!(
            "\x27{thm}\x27 depends on axioms: [propext, Classical.choice, Quot.sound, sorryAx]"
        ),
    ] {
        let mut obs = ruchy::oblige::all(&module, &[]);
        ruchy::vc::mark(&module, &mut obs, &bad).expect("mark");
        assert!(
            obs.iter()
                .all(|o| o.status != ruchy::oblige::Status::Proven),
            "unsound axiom output MUST NOT mark obligation proven: {bad}"
        );
    }

    // Positive twins: empty axioms or standard Lean kernel axioms are accepted.
    for good in [
        format!("\x27{thm}\x27 does not depend on any axioms"),
        format!("\x27{thm}\x27 depends on axioms: [propext, Classical.choice, Quot.sound]"),
    ] {
        let mut obs = ruchy::oblige::all(&module, &[]);
        ruchy::vc::mark(&module, &mut obs, &good).expect("mark");
        assert!(
            obs.iter()
                .any(|o| o.status == ruchy::oblige::Status::Proven),
            "valid kernel axioms MUST mark obligation proven: {good}"
        );
    }
}

#[test]
fn phase3_proven_index_emits_debug_assert_and_negative_twin_keeps_bounds_check() {
    // Positive twin: proven index emits debug_assert! beside get_unchecked.
    let good_src = r#"
def first_of_two (v : Vec Int n) : Int requires n == 2 := v[0]
def main : Int := first_of_two [42, 99]
"#;
    let good_mod = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(good_src).expect("parse")).expect("check"),
    );
    let mut obs = ruchy::oblige::all(&good_mod, &[]);
    let lean_src = ruchy::vc::file(&good_mod, &obs);
    let printed: String = lean_src
        .lines()
        .filter_map(|l| l.strip_prefix("#print axioms "))
        .map(|t| format!("\x27{}\x27 does not depend on any axioms\n", t.trim()))
        .collect();
    ruchy::vc::mark(&good_mod, &mut obs, &printed).expect("mark");
    let emitted = ruchy::rust::emit_proven(&good_mod, "good.ruchy", &obs).expect("emit_proven");
    assert!(
        emitted.contains("get_unchecked("),
        "proven index should emit get_unchecked:\n{emitted}"
    );
    assert!(
        emitted.contains("debug_assert!("),
        "proven get_unchecked MUST carry debug_assert!:\n{emitted}"
    );

    // Negative twin: unproven dynamic index must NEVER emit get_unchecked.
    let bad_src = r#"
def unchecked_idx (v : Vec Int n) (i : Nat) : Int := v[i]
def main : Int := unchecked_idx [42, 99] 0
"#;
    let bad_mod = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(bad_src).expect("parse")).expect("check"),
    );
    let bad_obs = ruchy::oblige::all(&bad_mod, &[]);
    let bad_emitted =
        ruchy::rust::emit_proven(&bad_mod, "bad.ruchy", &bad_obs).expect("emit_proven");
    assert!(
        !bad_emitted.contains("get_unchecked"),
        "unproven index MUST NEVER emit get_unchecked:\n{bad_emitted}"
    );
}
