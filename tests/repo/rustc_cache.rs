//! `scripts/rustc-cache.sh`, which gives CI a program it has built before.
//! A script stands in for rustc: it notes each call, and the "program" it
//! writes is the text it was given.
#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const RUSTC: &str = r#"#!/bin/bash
echo "$*" >> "$(dirname "$0")/calls"
while [ $# -gt 0 ]; do
    case $1 in
    -o) out=$2; shift ;;
    *.rs) src=$1 ;;
    esac
    shift
done
[ -n "$src" ] || { echo "rustc 1.0"; exit 0; }
if grep -q wrong "$src"; then echo "error: wrong" >&2; exit 1; fi
if grep -q unused "$src"; then echo "warning: unused" >&2; fi
cp "$src" "$out" && { [ ! -f "$out" ] || chmod 755 "$out"; }
"#;

struct Dir(PathBuf);

impl Dir {
    /// An empty folder with the rustc that notes its calls.
    fn new(name: &str) -> Dir {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("rustc-cache-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("folder");
        let dir = Dir(dir);
        dir.write("real", RUSTC);
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(dir.0.join("real"), runs).expect("mode");
        dir
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).expect("write");
    }

    fn rustc(&self, version: &str, args: &[&str]) -> Output {
        Command::new("bash")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/rustc-cache.sh"))
            .args(args)
            .current_dir(&self.0)
            .env("RUSTC_REAL", self.0.join("real"))
            .env("RUSTC_CACHE", self.0.join("kept"))
            .env("RUSTC_VERSION", version)
            .output()
            .expect("bash")
    }

    /// Builds `a.rs` with `text` and says whether rustc was called.
    /// The program is always that of `text`.
    fn built(&self, version: &str, text: &str, options: &[&str]) -> bool {
        self.write("a.rs", text);
        // What was there before does not count, nor who may run it.
        std::fs::write(self.0.join("a"), "old").expect("write");
        let mode = std::fs::Permissions::from_mode(0o644);
        std::fs::set_permissions(self.0.join("a"), mode).expect("mode");
        let before = self.calls();
        let args = [options, &["-o", "a", "a.rs"]].concat();
        let out = self.rustc(version, &args);
        assert!(out.status.success(), "{out:?}");
        let made = std::fs::read_to_string(self.0.join("a")).expect("program");
        assert_eq!(made, text);
        let mode = std::fs::metadata(self.0.join("a"))
            .expect("program")
            .permissions();
        assert_eq!(mode.mode() & 0o777, 0o755);
        self.calls() > before
    }

    fn calls(&self) -> usize {
        std::fs::read_to_string(self.0.join("calls")).map_or(0, |c| c.lines().count())
    }
}

#[test]
fn a_program_is_built_once() {
    let dir = Dir::new("once");
    let options = ["--edition", "2021", "-O", "-C", "debuginfo=0"];
    assert!(dir.built("1", "fn main() {}", &options));
    assert!(!dir.built("1", "fn main() {}", &options));
    // CI deletes what no run asked for: one that was asked for is new again.
    let kept = std::fs::read_dir(dir.0.join("kept")).expect("kept").next();
    let kept = std::fs::File::open(kept.expect("one").expect("one").path()).expect("open");
    let old = std::time::SystemTime::UNIX_EPOCH;
    kept.set_modified(old).expect("time");
    assert!(!dir.built("1", "fn main() {}", &options));
    assert!(kept.metadata().expect("time").modified().expect("time") > old);
    // Another text, other options and another rustc are another program.
    assert!(dir.built("1", "fn main() { }", &options));
    assert!(dir.built("1", "fn main() {}", &options[..3]));
    assert!(dir.built("1", "fn main() {}", &["--edition=2018", "-O"]));
    // Also where only a value or the order is another.
    for other in [
        ["--edition", "2018", "-O", "-C", "debuginfo=0"],
        ["--edition", "2021", "-O", "-C", "debuginfo=1"],
        ["-C", "debuginfo=0", "--edition", "2021", "-O"],
    ] {
        assert!(dir.built("1", "fn main() {}", &other), "{other:?}");
        assert!(!dir.built("1", "fn main() {}", &other), "{other:?}");
    }
    assert!(dir.built("2", "fn main() {}", &options));
    assert!(!dir.built("1", "fn main() {}", &options));
    // A name goes into the program: it is that of the crate.
    dir.write("b.rs", "fn main() {}");
    let before = dir.calls();
    let args = [&options[..], &["-o", "b", "b.rs"]].concat();
    assert!(dir.rustc("1", &args).status.success());
    assert_eq!(dir.calls(), before + 1);
}

/// The parts of a program in files beside its text are part of it.
#[test]
fn a_program_in_parts_is_built_once_for_the_same_parts() {
    let dir = Dir::new("parts");
    let text = "#[path = \"b.rs\"]\nmod b;\n#[path = \"way0.rs\"]\nmod way0;\nfn main() {}";
    dir.write("b.rs", "pub mod c {}");
    assert!(dir.built("1", text, &["-O"]));
    assert!(dir.built("1", text, &["-O"]), "a part is not there");
    dir.write("way0.rs", "");
    assert!(dir.built("1", text, &["-O"]));
    assert!(!dir.built("1", text, &["-O"]));
    dir.write("way0.rs", "// Another text.");
    assert!(dir.built("1", text, &["-O"]));
    assert!(!dir.built("1", text, &["-O"]));
    // The texts of two parts the other way round.
    dir.write("way0.rs", "pub mod c {}");
    dir.write("b.rs", "// Another text.");
    assert!(dir.built("1", text, &["-O"]));
    // Here a line `mod b;` can be for another file, or a part is not all in its text.
    for other in [
        "#[path = \"c.rs\"]\nmod b;",
        "mod b;",
        "mod a {\n#[path = \"b.rs\"]\nmod b;\n}",
        "#[path = \"b.rs\"]\nmod b;\nmod a {\n#[path = \"way0.rs\"]\nmod way0;\n}",
    ] {
        assert!(dir.built("1", other, &["-O"]), "{other}");
        assert!(dir.built("1", other, &["-O"]), "{other}");
    }
    for part in [
        "mod c;",
        "include!(\"c\");",
        "const A: &str = env!(\"HOME\");",
    ] {
        dir.write("b.rs", part);
        assert!(dir.built("1", text, &["-O"]), "{part}");
        assert!(dir.built("1", text, &["-O"]), "{part}");
    }
}

/// `/dev/null` is written to and stays, also for a program that is kept.
#[test]
fn a_program_for_a_device_does_not_replace_it() {
    let dir = Dir::new("device");
    assert!(dir.built("1", "fn main() {}", &["-O"]));
    for calls in 1..3 {
        let done = dir.rustc("1", &["-O", "-o", "/dev/null", "a.rs"]);
        assert!(done.status.success(), "{done:?}");
        let null = std::fs::metadata("/dev/null").expect("a device");
        assert!(!null.is_file());
        assert_eq!(dir.calls(), 1 + calls);
    }
}

#[test]
fn what_more_than_the_text_goes_into_is_built_each_time() {
    let dir = Dir::new("more");
    for text in [
        "const A: &str = include_str!(\"b\");",
        "const A: &[u8] = include_bytes!(\"b\");",
        "include!(\"b\");",
        "const A: &str = env!(\"HOME\");",
        "const A: Option<&str> = option_env!(\"HOME\");",
        "mod b;",
        "pub mod b ;",
        "mod b\n// c\n;",
        "mod /* c */ b;",
        "mod r#b;",
        "mod a { mod b; }",
        "const A: &str = env !(\"HOME\");",
        "use std::env as e;\nconst A: &str = e!(\"HOME\");",
        "core::arch::global_asm!(\".incbin \\\"b\\\"\");",
        "const A: &str = file!();",
        "use std::file as f;\nconst A: &str = f!();",
        "use std::{include_str as i};\nconst A: &str = i!(\"b\");",
    ] {
        assert!(dir.built("1", text, &["-O"]), "{text}");
        assert!(dir.built("1", text, &["-O"]), "{text}");
    }
    // What is all in the text is not.
    let whole = "use std::env;\nmod b { pub fn f() { std::env::args(); } }\npub mod c\n{}";
    assert!(dir.built("1", whole, &["-O"]));
    assert!(!dir.built("1", whole, &["-O"]));
    std::fs::remove_dir_all(dir.0.join("kept")).expect("kept");
    for options in [
        &["-C", "target-cpu=native"][..],
        &["-C", "target_cpu=native"],
        &["-C", "profile-use=b"],
        &["-C", "linker=cc"],
        &["-C", "link-arg=-s"],
        &["-C", "incremental=x"],
        &["-L", "."],
        &["--extern", "b=b.rlib"],
        &["--test"],
        &["--emit=obj"],
        &["-Copt-level=3"],
        &["@options"],
    ] {
        assert!(dir.built("1", "fn main() {}", options), "{options:?}");
        assert!(dir.built("1", "fn main() {}", options), "{options:?}");
    }
    let _ = dir.rustc("1", &["-vV"]);
    let said = dir.rustc("1", &["-vV"]);
    assert_eq!(said.stdout, b"rustc 1.0\n");
    assert!(!dir.0.join("kept").exists());
}

#[test]
fn a_program_with_an_error_or_a_warning_is_not_kept() {
    let dir = Dir::new("wrong");
    dir.write("a.rs", "wrong");
    for _ in 0..2 {
        let before = dir.calls();
        let out = dir.rustc("1", &["-O", "-o", "a", "a.rs"]);
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(out.stderr, b"error: wrong\n");
        assert_eq!(dir.calls(), before + 1);
    }
    dir.write("a.rs", "unused");
    for _ in 0..2 {
        let before = dir.calls();
        let out = dir.rustc("1", &["-O", "-o", "a", "a.rs"]);
        assert!(out.status.success());
        assert_eq!(out.stderr, b"warning: unused\n");
        assert_eq!(dir.calls(), before + 1);
    }
    assert!(!dir.0.join("kept").exists());
}
