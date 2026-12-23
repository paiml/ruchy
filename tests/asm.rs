//! The proofs about machine code in `lean/asm/` speak of the program that a
//! person reads in `lean/asm/*.ruchy`.

use std::path::Path;
use std::process::Command;

/// The list that follows `head` in a Lean file, up to the empty line.
fn list<'t>(text: &'t str, head: &str) -> &'t str {
    let at = text.find(head).unwrap_or_else(|| panic!("no `{head}`"));
    let rest = &text[at + head.len()..];
    rest[..rest.find("\n\n").expect("an end")].trim()
}

/// `countProg` of `RuchyCount.lean` is `count.ruchy` as `ruchy judge` gives it
/// to Lean, and `parseProg` of `RuchyParse.lean` is `parse.ruchy`. What is
/// proven is about these two.
#[test]
fn the_theorems_are_about_the_program_in_the_file() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tmp = std::env::temp_dir().join(format!("ruchy-asm-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("a folder");
    std::fs::write(tmp.join("none.recipe"), "").expect("a recipe");
    for (name, proof) in [("count", "RuchyCount"), ("parse", "RuchyParse")] {
        let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
            .args(["judge", "--lean", &format!("lean/asm/{name}.ruchy")])
            .arg(tmp.join("none.recipe"))
            .current_dir(root)
            .output()
            .expect("ruchy runs");
        let printed = String::from_utf8(out.stdout).expect("text");
        let proven = root.join(format!("lean/asm/{proof}.lean"));
        let proven = std::fs::read_to_string(proven).expect("the proof");
        let program = list(&proven, &format!("def {name}Prog : Prog := "));
        assert!(
            program.contains(&format!("name := \"{name}\"")),
            "{program}"
        );
        assert_eq!(list(&printed, "def plain : Prog := "), program);
    }
    std::fs::remove_dir_all(&tmp).expect("removed");
}
