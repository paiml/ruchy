//! The bounds of a time, and programs that do not end well.

use super::{middle, needs_more_pairs, outside, run, summarize, Timing};
use crate::judge::Folder;
use std::time::Duration;

#[test]
fn adaptive_resampling_only_escalates_when_ci_straddles_gate() {
    let mk = |ratio, low, high, pairs| Timing {
        ratio,
        low,
        high,
        pairs,
        before: 0.05,
    };
    // Clearly faster: decisive, stop early.
    assert!(!needs_more_pairs(&mk(1.20, 1.05, 1.35, 6), 0.02));
    // Clearly slower: decisive, stop early.
    assert!(!needs_more_pairs(&mk(0.90, 0.85, 0.95, 6), 0.02));
    // Neutral / below gate: decisive, stop early.
    assert!(!needs_more_pairs(&mk(1.01, 0.95, 1.08, 6), 0.02));
    // Promising point estimate (1.08x) whose CI straddles 1.02x: escalate!
    assert!(needs_more_pairs(&mk(1.08, 0.96, 1.18, 6), 0.02));
    // Verify summarize exact sign-test indices for 6, 13, 25 pairs.
    assert_eq!(outside(6), 0);
    assert_eq!(outside(13), 2);
    assert_eq!(outside(25), 7);
    let ratios = vec![0.95, 1.03, 1.05, 1.06, 1.07, 1.08];
    let times = vec![0.02; 6];
    let t = summarize(&ratios, &times, 0.02).expect("timing");
    assert_eq!((t.pairs, t.low, t.high), (6, 0.95, 1.08));
    assert!(needs_more_pairs(&t, 0.02));
}

#[test]
fn summarize_rejects_empty_mismatched_non_finite_and_too_short() {
    assert!(summarize(&[], &[], 0.05).is_none());
    assert!(summarize(&[1.1, 1.2], &[0.05], 0.05).is_none());
    assert!(summarize(&[1.1, f64::INFINITY], &[0.05, 0.05], 0.05).is_none());
    assert!(summarize(&[1.1, f64::NAN], &[0.05, 0.05], 0.05).is_none());
    assert!(summarize(&[1.1, 1.2], &[0.0001, 0.05], 0.05).is_none());
}

/// The bounds hold the true median 19 times in 20, as the tables of the
/// sign test have it.
#[test]
fn the_bounds_are_those_of_the_sign_test() {
    let wanted = [
        (6, 0),
        (7, 0),
        (8, 0),
        (9, 1),
        (12, 2),
        (15, 3),
        (20, 5),
        (25, 7),
    ];
    for (n, k) in wanted {
        assert_eq!(outside(n), k, "{n} pairs");
        let mut term = 0.5_f64.powi(n as i32);
        let mut below = 0.0;
        for j in 0..=k {
            below += term;
            term *= (n - j) as f64 / (j + 1) as f64;
        }
        assert!(2.0 * below <= 0.05, "{n} pairs");
        assert!(2.0 * (below + term) > 0.05, "{n} pairs could be nearer");
    }
}

/// Which of the two is called the first may not change the answer.
#[test]
fn the_median_is_the_same_from_both_sides() {
    assert_eq!(middle(&[1.0, 2.0, 4.0]), 2.0);
    assert_eq!(middle(&[1.0, 2.0, 4.0, 9.0]), 3.0);
    let ratios = [0.8, 0.9, 0.95, 1.05, 1.1, 1.2];
    assert!((middle(&ratios) - 1.0).abs() < 1e-12);
}

#[cfg(unix)]
#[test]
fn a_program_that_fails_or_does_not_end_is_an_error() {
    let dir = Folder::new().expect("a folder");
    // Written by another process: one that this process has open cannot
    // run, and a test beside this one may start a program just then.
    let script = |text: &str| {
        let path = dir.0.join("program");
        let mut write = std::process::Command::new("sh");
        write.args([
            "-c",
            "printf '#!/bin/sh\n%s\n' \"$1\" > \"$0\"; chmod 755 \"$0\"",
        ]);
        assert!(write.arg(&path).arg(text).status().expect("sh").success());
        path
    };
    let limit = Duration::from_secs(20);
    let said = run(&script("echo 7"), limit).expect("runs").0;
    assert_eq!((said.size, said.start.as_str()), (2, "7\n"));
    // More than a pipe holds, and two texts that differ at the end only.
    let much = |end: &str| {
        let lines = "seq 100000 | sed 's/.*/a line of a long text/'";
        let program = script(&format!("{lines}; echo {end}"));
        run(&program, limit).expect("runs").0
    };
    let said = much("one");
    assert_eq!((said.size, said.start.len()), (2_200_004, 2000));
    assert_eq!(said, much("one"));
    assert_ne!(said, much("two"));
    let e = run(&script("exit 3"), limit).expect_err("a fault");
    assert_eq!(e, "the program stopped with a fault");
    let e = run(&script("exec sleep 30"), Duration::from_millis(100)).expect_err("too long");
    assert_eq!(e, "the program took more than 100ms");
    let none = dir.0.join("none");
    assert!(run(&none, limit)
        .expect_err("none")
        .starts_with(&none.display().to_string()));
}
