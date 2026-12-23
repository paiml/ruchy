//! The bounds of a time, and programs that do not end well.

use super::{outside, run};
use crate::judge::Folder;
use std::time::Duration;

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

#[cfg(unix)]
#[test]
fn a_program_that_fails_or_does_not_end_is_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Folder::new().expect("a folder");
    let script = |text: &str| {
        let path = dir.0.join("program");
        std::fs::write(&path, format!("#!/bin/sh\n{text}\n")).expect("written");
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&path, mode).expect("a mode");
        path
    };
    let limit = Duration::from_secs(20);
    assert_eq!(run(&script("echo 7"), limit).expect("runs").0, "7\n");
    let e = run(&script("exit 3"), limit).expect_err("a fault");
    assert_eq!(e, "the program stopped with a fault");
    let e = run(&script("exec sleep 30"), Duration::from_millis(100)).expect_err("too long");
    assert_eq!(e, "the program took more than 100ms");
    let none = dir.0.join("none");
    assert!(run(&none, limit)
        .expect_err("none")
        .starts_with(&none.display().to_string()));
}
