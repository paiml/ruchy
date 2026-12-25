//! The benchmark sets of R3, R4 and R5 are frozen (decision 17 of the
//! specification): no file of a set changes, goes or is added.
#![cfg(target_os = "linux")]

#[allow(dead_code)]
use crate::common;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

const R4: &str = "bench/r4/FROZEN.sha256";
const R5: &str = "bench/r5/FROZEN.sha256";

/// The programs in these directories, by the names they have in a list.
fn programs(root: &Path, dirs: &[&str]) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    for dir in dirs {
        for entry in fs::read_dir(root.join(dir)).expect("a directory") {
            let name = entry.expect("an entry").file_name();
            let name = name.to_str().expect("a name").to_string();
            if name.ends_with(".rs") || name.ends_with(".ruchy") {
                all.insert(format!("{dir}/{name}"));
            }
        }
    }
    all
}

/// What is wrong with the files of `root` by the list `list`, which should
/// name just the files `set`.
fn wrong(root: &Path, list: &str, set: &BTreeSet<String>) -> Vec<String> {
    let text = fs::read_to_string(root.join(list)).expect("a list");
    let named = |l: &str| {
        l.split_once("  ")
            .expect("a digest and a name")
            .1
            .to_string()
    };
    let named: BTreeSet<String> = text.lines().map(named).collect();
    let mut wrong: Vec<String> = set
        .symmetric_difference(&named)
        .map(|f| {
            format!(
                "{f}: only in the {}",
                if set.contains(f) { "set" } else { "list" }
            )
        })
        .collect();
    let out = Command::new("sha256sum")
        .args(["--check", "--strict", "--quiet", list])
        .current_dir(root)
        .output()
        .expect("sha256sum");
    if !out.status.success() {
        wrong.push(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    wrong
}

#[test]
fn no_file_of_a_benchmark_set_changes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let r4 = programs(root, &["bench/r4", "bench/r4/track2"]);
    assert_eq!(wrong(root, R4, &r4), [""; 0]);
    // Of `corpus/` only some programs are in the set.
    let mut r5 = programs(root, &["bench/r5"]);
    r5.insert("bench/r5/absolute.tsv".to_string());
    r5.extend(programs(root, &["corpus"]).into_iter().filter(|f| {
        let name = Path::new(f).file_stem().and_then(|s| s.to_str());
        common::SET.contains(&name.expect("a name"))
    }));
    assert_eq!(r5.len(), 2 * common::SET.len() + 1);
    assert_eq!(wrong(root, R5, &r5), [""; 0]);
}

#[test]
fn a_change_of_a_set_is_seen() {
    let tmp = common::fresh("frozen");
    fs::create_dir_all(tmp.join("set")).expect("a directory");
    for name in ["a.rs", "b.rs", "c.ruchy"] {
        fs::write(tmp.join("set").join(name), name).expect("a file");
    }
    let sums = Command::new("sha256sum")
        .args(["set/a.rs", "set/b.rs", "set/c.ruchy"])
        .current_dir(&tmp)
        .output()
        .expect("sha256sum");
    fs::write(tmp.join("list"), sums.stdout).expect("a file");
    let wrong = || wrong(&tmp, "list", &programs(&tmp, &["set"]));
    assert_eq!(wrong(), [""; 0]);
    fs::write(tmp.join("set/b.rs"), "another").expect("a file");
    assert_eq!(wrong(), ["set/b.rs: FAILED"]);
    fs::write(tmp.join("set/b.rs"), "b.rs").expect("a file");
    fs::write(tmp.join("set/new.rs"), "").expect("a file");
    assert_eq!(wrong(), ["set/new.rs: only in the set"]);
    fs::remove_file(tmp.join("set/new.rs")).expect("removed");
    fs::remove_file(tmp.join("set/a.rs")).expect("removed");
    assert_eq!(
        wrong(),
        [
            "set/a.rs: only in the list",
            "set/a.rs: FAILED open or read"
        ]
    );
    fs::remove_dir_all(&tmp).expect("removed");
}
