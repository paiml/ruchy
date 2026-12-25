//! Tests of the bodies with machine code. Its proofs are checked by
//! `lean/asm/*/check.sh`; what is tested here is all that stands around
//! the bytes: the Rust that calls them, the safe versions and the marks.

use super::trial::{already, fastest, for_the_rest, from_length, longer, price};
use super::*;

const COUNT: &str = "def count (xs : Vec Nat n) (c : Nat) : Nat :=
  let mut s := 0
  for i in 0..xs.len do
    if xs[i] == c then
      s := s + 1
  s
";
const HERE: &str = std::env::consts::ARCH;

/// The function `head` of a Rust file, and the definition for it.
pub(super) fn found(head: &str) -> (String, Found) {
    let src = format!("{head} {{\n    0\n}}\n");
    let found = source::find(&src, "count").expect("the function");
    (src, found)
}

fn known(def: &str, found: &Found) -> Result<&'static machine::Known, String> {
    let module = module(def, "a.ruchy").expect("a program");
    machine::find(definition(&module, "count")?, found)
}

/// Builds a program and gives what it prints, and the file it is.
pub(super) fn run(name: &str, source: &str, options: &[&str]) -> (String, Vec<u8>) {
    let folder = std::env::temp_dir().join(format!("ruchy-{name}-{}", std::process::id()));
    let folder = measure::Folder(folder);
    let _ = std::fs::remove_dir_all(&folder.0);
    std::fs::create_dir(&folder.0).expect("a folder");
    let (rs, exe) = (folder.0.join("main.rs"), folder.0.join("main"));
    std::fs::write(&rs, source).expect("write");
    let mut rustc = Command::new("rustc");
    rustc.args(options);
    rustc.args(["--edition", "2021", "-O", "-D", "warnings", "-o"]);
    let built = rustc.args([&exe, &rs]).output().expect("rustc");
    let said = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{said}");
    let ran = Command::new(&exe).output().expect("the program");
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{said}");
    let file = std::fs::read(&exe).expect("the program");
    (String::from_utf8_lossy(&ran.stdout).into_owned(), file)
}

/// Compares every way with the plain loop: at each start in a line of the
/// cache, for each length up to 700, for lengths where a counter of one
/// byte would be full, and where all bytes are the one that is counted.
const COMPARE: &str = "
fn main() {
    let mut bytes = vec![0u8; 100_000];
    let mut x = 1u32;
    for b in &mut bytes {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        *b = [0, 7, 7, 128, 255][(x >> 16) as usize % 5];
    }
    let ones = vec![7u8; 100_000];
    for (k, way) in WAYS.iter().enumerate() {
        for all in [&bytes, &ones] {
            let look = |at: usize, len: usize| {
                let part = &all[at..at + len];
                for c in [7u8, 0, 128, 255, 9] {
                    let mut want = 0;
                    for b in part { if *b == c { want += 1; } }
                    let got = way(part, c);
                    if got != want { println!(\"way {k}, start {at}, {len} long, {c}: {got}, not {want}\"); }
                }
            };
            for len in 0..700 { look(len * 7 % 64, len); }
            for at in 0..64 { look(at, 64 + at % 5); }
            for len in [3967, 3968, 3969, 4031, 4032, 4096, 8159, 8160, 8161, 16_319, 16_320, 16_385, 32_640, 32_768, 65_536, 99_000] {
                look(1, len);
            }
        }
    }
}
";

#[test]
fn every_body_counts_what_a_loop_counts() {
    let mut out = String::new();
    let mut ways = Vec::new();
    // Other names than those of the texts, one of them of the other
    // parameter, and both results.
    for (k, head) in [
        "fn count(xs: &[u8], c: u8) -> usize",
        "fn count(c: &[u8], total: u8) -> u64",
        "fn count(safe: &[u8], code: u8) -> usize",
        "fn count(long: &[u8], n: u8) -> u64",
    ]
    .iter()
    .enumerate()
    {
        let (_, found) = found(head);
        let known = known(COUNT, &found).expect("known");
        let mut bodies = known.safe(&found);
        assert_eq!(bodies.len(), 5);
        // Here the machine code must be what gives the result, for every
        // length.
        if runs_it() {
            let none = format!(
                "let _ = ({});\nunreachable!()\n",
                ["xs, c", "c, total", "safe, code", "long, n"][k]
            );
            let only = known.body(&[(HERE, 0)], &none, &found);
            let only = only
                .expect("a body")
                .replace(".len() >= 0", ".len() < usize::MAX");
            bodies.push(("machine", only));
        }
        let all = known.body(&[("x86_64", 32), ("aarch64", 64)], &bodies[1].1, &found);
        bodies.push(("asm", all.expect("a body")));
        for (name, body) in bodies {
            let name = format!("{name}{k}");
            out += &format!("{} {{\n{body}}}\n", head.replace("count", &name));
            ways.push(format!("|xs, c| {name}(xs, c) as u64"));
        }
    }
    let ways = format!(
        "const WAYS: [fn(&[u8], u8) -> u64; {}] = [{}];\n",
        ways.len(),
        ways.join(", ")
    );
    let (said, file) = run("asm-bodies", &(out + &ways + COMPARE), &[]);
    assert_eq!(said, "");
    // The compiler has the very bytes of the proof in the program.
    let text = match HERE {
        "x86_64" => include_str!("../../lean/asm/x86_64/count.bytes"),
        _ => include_str!("../../lean/asm/arm64/count.words"),
    };
    assert!(holds(&file, text));
}

/// Whether a program has the machine code of `text`.
fn holds(file: &[u8], text: &str) -> bool {
    let mut bytes = Vec::new();
    for word in text.split_whitespace() {
        let n = u32::from_str_radix(word, 16).expect("hexadecimal");
        bytes.extend(&n.to_le_bytes()[..word.len() / 2]);
    }
    assert!(bytes.len() > 300);
    file.windows(bytes.len()).any(|part| part == bytes)
}

const PARSE: &str = include_str!("../../lean/asm/parse.ruchy");

/// Compares every way with the plain loop: on texts of short numbers, of
/// long ones, of zeros with a digit here and there, of no numbers, of any bytes
/// and of bytes just above the digits, at each start in a line of the cache and around each length where
/// a version does something else.
const COMPARE_PARSE: &str = "
fn main() {
    let mut x = 1u32;
    let mut next = |n: usize| {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (x >> 16) as usize % n
    };
    let mut run = 0;
    let mut texts = vec![Vec::new(); 7];
    for i in 0..5000 {
        run = if run < 6 && next(7) > 0 { run + 1 } else { 0 };
        texts[0].push(if run > 0 { 48 + next(10) as u8 } else { 44 });
        texts[1].push(if next(30) > 0 { 48 + next(10) as u8 } else { 10 });
        texts[2].push(if next(40) > 0 { 48 } else { 57 });
        texts[3].push(next(48) as u8);
        texts[4].push(next(256) as u8);
        texts[5].push(255);
        // The most that a sum of 8 bits in a version has to hold.
        texts[6].push(if i % 4 < 3 { 63 } else { 44 });
    }
    for (t, text) in texts.iter().enumerate() {
        let look = |at: usize, len: usize| {
            let part = &text[at..at + len];
            let (mut want, mut field) = (0u64, 0u64);
            for b in part {
                if *b >= 48 {
                    field = field.wrapping_mul(10).wrapping_add(u64::from(*b) - 48);
                } else {
                    want = want.wrapping_add(field);
                    field = 0;
                }
            }
            want = want.wrapping_add(field);
            for (k, way) in WAYS.iter().enumerate() {
                let got = way(part);
                if got != want { println!(\"way {k}, text {t}, start {at}, {len} long: {got}, not {want}\"); }
            }
        };
        for len in 0..700 { look(len * 7 % 64, len); }
        for at in 0..64 { look(at, 64 + at % 5); }
        for len in 1000..1100 { look(len * 5 % 64, len); }
        for len in [2048, 2054, 2079, 4096, 4102, 4900] { look(1, len); }
    }
}
";

#[test]
fn every_body_adds_what_a_loop_adds() {
    let (mut out, mut ways) = (String::new(), Vec::new());
    // Names that the texts have for functions of their own.
    for (k, head) in [
        "fn count(xs: &[u8]) -> u64",
        "fn count(block: &[u8]) -> usize",
        "fn count(plain: &[u8]) -> u64",
    ]
    .iter()
    .enumerate()
    {
        let (_, found) = found(head);
        let module = module(PARSE, "a.ruchy").expect("a program");
        let known = machine::find(definition(&module, "parse").expect("parse"), &found);
        let known = known.expect("known");
        let mut bodies = known.safe(&found);
        assert_eq!(bodies.len(), 1);
        if HERE == "x86_64" && runs_it() {
            let name = ["xs", "block", "plain"][k];
            let none = format!("let _ = {name};\nunreachable!()\n");
            let only = known.body(&[(HERE, 0)], &none, &found).expect("a body");
            bodies.push((
                "machine",
                only.replace(".len() >= 0", ".len() < usize::MAX"),
            ));
        }
        let all = known.body(&[("x86_64", 256)], &bodies[0].1, &found);
        bodies.push(("asm", all.expect("a body")));
        for (name, body) in bodies {
            let name = format!("{name}{k}");
            out += &format!("{} {{\n{body}}}\n", head.replace("count", &name));
            ways.push(format!("|xs| {name}(xs) as u64"));
        }
    }
    let ways = format!(
        "const WAYS: [fn(&[u8]) -> u64; {}] = [{}];\n",
        ways.len(),
        ways.join(", ")
    );
    let (said, file) = run("asm-parse", &(out + &ways + COMPARE_PARSE), &[]);
    assert_eq!(said, "");
    let text = include_str!("../../lean/asm/x86_64/parse_simple.bytes");
    assert_eq!(holds(&file, text), HERE == "x86_64");
}

/// There is none for `parse` on arm64: the version that would be short
/// enough to prove was no faster there than safe Rust.
#[test]
fn a_processor_without_machine_code_is_named() {
    let (src, found) = found("fn count(xs: &[u8]) -> u64");
    let module = module(PARSE, "a.ruchy").expect("a program");
    let known = machine::find(definition(&module, "parse").expect("parse"), &found);
    let said = already(known.expect("known"), &found, &src);
    match HERE {
        "x86_64" => assert!(said.expect("there is some").is_none()),
        _ => assert_eq!(
            said.expect_err("there is none"),
            format!("there is no proven machine code for {HERE} that does this, only for x86-64")
        ),
    }
}

/// Whether this processor can run the machine code.
fn runs_it() -> bool {
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("bmi2")
        && is_x86_feature_detected!("popcnt");
    #[cfg(not(target_arch = "x86_64"))]
    true
}

#[test]
fn only_the_proven_program_gets_the_machine_code() {
    let (_, bytes) = found("fn count(a: &[u8], b: u8) -> usize");
    let other = COUNT
        .replace("xs", "text")
        .replace(" n)", " size)")
        .replace("c :", "one :");
    let other = other
        .replace("== c", "== one")
        .replace("s := s", "k := k")
        .replace("mut s", "mut k");
    let other = other.replace("  s\n", "  k\n");
    assert!(known(&other, &bytes).is_ok());
    for (from, to) in [
        ("== c", "!= c"),
        ("s + 1", "s + 2"),
        ("0..xs.len", "1..xs.len"),
        ("mut s := 0", "mut s := 1"),
        (" : Nat :=\n", " : Nat\n  requires xs.len > 0 :=\n"),
    ] {
        let changed = COUNT.replace(from, to);
        assert_ne!(changed, COUNT);
        let said = known(&changed, &bytes).err().expect(to);
        assert!(said.contains("no proven machine code"), "{to}: {said}");
    }
    let (_, words) = found("fn count(a: &[u32], b: u8) -> usize");
    let said = known(COUNT, &words).err().expect("other types");
    assert!(
        said.contains("takes (&[u8], u8), and the function (&[u32], u8)"),
        "{said}"
    );
}

/// The text is the same on every machine, so a mark for one processor can
/// be compared on another.
#[test]
fn a_file_with_machine_code_is_compared_as_a_whole() {
    let (src, found) = found("pub fn count(xs: &[u8], c: u8) -> usize");
    let known = known(COUNT, &found).expect("known");
    let folder = std::env::temp_dir().join(format!("ruchy-asm-mark-{}", std::process::id()));
    let folder = measure::Folder(folder);
    let _ = std::fs::remove_dir_all(&folder.0);
    std::fs::create_dir(&folder.0).expect("a folder");
    let at = |name: &str| folder.0.join(name).display().to_string();
    std::fs::write(at("a.ruchy"), COUNT).expect("write");
    std::fs::write(at("a.rs"), &src).expect("write");
    let args = Args {
        def: at("a.ruchy:count"),
        target: at("a.rs:count"),
        edition: "2021".into(),
        ..Args::default()
    };
    let looked = Args {
        target: at("a.rs"),
        ..Args::default()
    };
    let module = module(COUNT, "a.ruchy").expect("a program");
    let func = definition(&module, "count").expect("the definition");
    let written = styled(func, &found, "as-written", "", "").expect("a body");
    let both = [("x86_64", 256), ("aarch64", 32)];
    for (safe, body) in [known.safe(&found).remove(1), ("as-written", written)] {
        for on in [&both[..1], &both[1..], &both[..]] {
            let words = known.words(on, safe).expect("words");
            let body = known.body(on, &body, &found).expect("a body");
            let way = Way::new(machine::STYLE, words, body, &found, &src, &args).expect("a way");
            for (arch, from) in both {
                let has = way.file.contains(&format!("target_arch = \"{arch}\""));
                assert_eq!(has, on.contains(&(arch, from)), "{}", way.file);
            }
            assert_eq!(way.file.matches("unsafe {").count(), on.len());
            // The proof is about lengths and addresses of 64 bits.
            let wide = way.file.matches("target_pointer_width = \"64\"").count();
            assert_eq!(wide, on.len());
            std::fs::write(at("a.rs"), &way.file).expect("write");
            check(&looked).expect("as written");
            for (from, to) in [
                ("0x", "0y"),
                (".len() >= ", ".len() >= 1"),
                (&format!("safe={safe}"), "safe=iter"),
                (&format!("{}=", on[0].0), "other="),
                (&format!("{}=", on[0].0), &format!("{}=0", on[0].0)),
                (&format!(":{}", on[0].1), ":1"),
                (&format!(":{}", on[0].1), ""),
            ] {
                let changed = way.file.replacen(from, to, 1);
                assert_ne!(changed, way.file, "{from}");
                std::fs::write(at("a.rs"), changed).expect("write");
                check(&looked).expect_err(to);
            }
        }
    }
}

#[test]
fn what_a_function_has_already_is_kept() {
    let (src, found) = found("fn count(xs: &[u8], c: u8) -> usize");
    let known = known(COUNT, &found).expect("known");
    assert_eq!(already(known, &found, &src), Ok(None));
    let there = if HERE == "x86_64" {
        "aarch64"
    } else {
        "x86_64"
    };
    let with = |on: &[machine::On]| {
        let words = known.words(on, "runs64").expect("words");
        let src = src.replace(
            "    0\n",
            &format!("    {MARK}a.ruchy:count {}{words}\n    0\n", machine::STYLE),
        );
        let found = source::find(&src, "count").expect("the function");
        already(known, &found, &src).map(|had| had.map(|(on, safe)| format!("{on:?} {safe}")))
    };
    assert_eq!(
        with(&[(there, 64)]),
        Ok(Some(format!("[({there:?}, 64)] runs64")))
    );
    let said = with(&[(there, 64), (HERE, 32)]).expect_err("it is there");
    assert!(said.contains("already"), "{said}");
}

/// For each length what two safe bodies and the machine code gain.
#[test]
fn the_machine_code_is_called_where_it_was_faster() {
    let judged = |ratios: &[f64], verdict| Judged {
        verdict,
        speeds: ratios
            .iter()
            .flat_map(|ratio| {
                [measure::Speed {
                    ratio: *ratio,
                    ..measure::Speed::default()
                }; 2]
            })
            .collect(),
        band: vec![1.02; 2 * ratios.len()],
    };
    let lengths = [1024, 32, 256];
    let short = judged(&[2.0, 5.0, 3.0], Verdict::Faster);
    let long = judged(&[4.0, 1.0, 3.5], Verdict::Faster);
    let safe = [short.clone(), long.clone()];
    let from = |code: &[f64]| from_length(&lengths, &judged(code, Verdict::Faster), &safe);
    assert_eq!(from(&[8.0, 4.0, 3.45]), Some(256));
    assert_eq!(from(&[8.0, 4.0, 3.0]), Some(1024));
    assert_eq!(from(&[4.0, 5.0, 4.1]), Some(32));
    // Slower for the longest, and nowhere much faster.
    assert_eq!(from(&[3.0, 9.0, 9.0]), None);
    assert_eq!(from(&[4.5, 5.0, 3.6]), None);
    assert_eq!(fastest(&safe)[0..3], [Some(1), Some(1), Some(0)]);
    assert_eq!(
        fastest(&[judged(&[0.9, 1.1], Verdict::Slower)]),
        [None, None, Some(0), Some(0)]
    );

    // Where it lost in the last round, the next length is tried.
    let longer = |from, each: &[f64]| longer(&lengths, from, &judged(each, Verdict::Same));
    assert_eq!(longer(32, &[2.0, 0.8, 1.3]), Some(256));
    assert_eq!(longer(32, &[2.0, 1.2, 0.9]), Some(1024));
    assert_eq!(longer(256, &[2.0, 0.8, 1.0]), None);
    assert_eq!(longer(32, &[0.9, 0.8, 1.3]), None);

    assert_eq!(for_the_rest(&lengths, 256, &safe), Some(0));
    assert_eq!(for_the_rest(&lengths, 1024, &safe), Some(0));
    // All lengths count when there is none shorter.
    let one = [judged(&[2.0, 2.0, 2.0], Verdict::Faster), long];
    assert_eq!(for_the_rest(&lengths, 32, &one), Some(1));
    let slow = [judged(&[2.0, 9.0, 0.5], Verdict::Slower), short];
    assert_eq!(for_the_rest(&lengths, 256, &slow), Some(1));
    assert_eq!(for_the_rest(&lengths, 256, &slow[..1]), None);
}

#[test]
fn a_short_slice_pays_little_for_the_test_of_its_length() {
    let speed = |before: f64, after: f64| {
        let ratio = before / after;
        [measure::Speed {
            ratio,
            before,
            after,
        }; 2]
    };
    let judged = |all: [(f64, f64); 2]| Judged {
        verdict: Verdict::Slower,
        speeds: all.iter().flat_map(|(b, a)| speed(*b, *a)).collect(),
        band: vec![1.02; 4],
    };
    let price = |all| price(&[32, 1024], 1024, &judged(all));
    assert_eq!(price([(9.0, 10.5), (50.0, 25.0)]), Some(1.5));
    assert_eq!(price([(10.5, 9.0), (50.0, 50.5)]), Some(0.0));
    assert_eq!(price([(9.0, 11.5), (50.0, 25.0)]), None);
    // Where the machine code runs nothing is given away.
    assert_eq!(price([(9.0, 9.0), (25.0, 26.0)]), None);
}

/// A function with the machine code of the other processor gets that of
/// this one beside it, or stays as it is.
#[test]
fn a_second_processor_is_added_to_the_first() {
    let (src, found) = found("pub fn count(xs: &[u8], c: u8) -> usize");
    let known = known(COUNT, &found).expect("known");
    let folder = std::env::temp_dir().join(format!("ruchy-asm-both-{}", std::process::id()));
    let folder = measure::Folder(folder);
    let _ = std::fs::remove_dir_all(&folder.0);
    std::fs::create_dir(&folder.0).expect("a folder");
    let at = |name: &str| folder.0.join(name).display().to_string();
    std::fs::write(at("a.ruchy"), COUNT).expect("write");
    std::fs::write(at("a.rs"), &src).expect("write");
    let args = Args {
        def: at("a.ruchy:count"),
        target: at("a.rs:count"),
        edition: "2021".into(),
        asm: true,
        lengths: vec![2048],
        ..Args::default()
    };
    let there = match HERE {
        "x86_64" => "aarch64",
        _ => "x86_64",
    };
    let on = [(there, 128)];
    let (safe, body) = known.safe(&found).remove(1);
    let words = known.words(&on, safe).expect("words");
    let body = known.body(&on, &body, &found).expect("a body");
    let way = Way::new(machine::STYLE, words, body, &found, &src, &args).expect("a way");
    let edited = way.file.replacen("total + ", "1 + total + ", 1);
    let edited = match edited == way.file {
        true => way
            .file
            .replacen("let mut ", "let mut /* by hand */ _a = 0; let mut ", 1),
        false => edited,
    };
    assert_ne!(edited, way.file);
    std::fs::write(at("a.rs"), &edited).expect("write");
    let said = replace(&args).expect_err("changed by hand");
    assert!(
        said.starts_with(CHANGED) && said.contains("the body is not"),
        "{said}"
    );
    assert_eq!(std::fs::read_to_string(at("a.rs")).expect("read"), edited);
    std::fs::write(at("a.rs"), &way.file).expect("write");

    let said = replace(&args).expect("an answer");
    let written = std::fs::read_to_string(at("a.rs")).expect("read");
    if said.contains("  kept from 2048 long on") {
        assert_eq!(written.matches("naked_asm!").count(), 2, "{written}");
        let again = replace(&args).expect_err("both are there");
        assert!(again.contains("already"), "{again}");
    } else {
        assert!(said.contains("  not kept: "), "{said}");
        assert_eq!(written, way.file);
    }
    let looked = Args {
        target: at("a.rs"),
        ..Args::default()
    };
    check(&looked).expect("as written");
}

#[test]
fn a_file_that_cannot_have_it_is_refused() {
    assert!(without_std("//! A crate.\n#![no_std]\nfn f() {}\n"));
    assert!(without_std("#![ no_std ]\n"));
    assert!(!without_std("//! #![no_std]\nfn f() {}\n"));
    assert!(without_std("#![cfg_attr(not(test), no_std)]\n"));
    assert!(without_std(
        "#![cfg_attr(not(feature = \"std\"), no_std)]\n"
    ));
    assert!(!without_std(
        "#![cfg_attr(test, allow(dead_code))]\nfn no_std() {}\n"
    ));
    assert!(without_std(
        "#![cfg_attr(\n    all(a, b),\n    no_std,\n    no_main,\n)]\n"
    ));
    let folder = std::env::temp_dir().join(format!("ruchy-asm-cannot-{}", std::process::id()));
    let folder = measure::Folder(folder);
    let _ = std::fs::remove_dir_all(&folder.0);
    std::fs::create_dir(&folder.0).expect("a folder");
    let at = |name: &str| folder.0.join(name).display().to_string();
    std::fs::write(at("a.ruchy"), COUNT).expect("write");
    let args = Args {
        def: at("a.ruchy:count"),
        target: at("a.rs:count"),
        edition: "2021".into(),
        asm: true,
        lengths: vec![64],
        ..Args::default()
    };
    let head = "pub fn count(xs: &[u8], c: u8) -> usize";
    let plain = format!("{head} {{\n    0\n}}\n");
    let marked = format!("{head} {{\n    {MARK}a.ruchy:count asm safe=other\n    0\n}}\n");
    for (src, want) in [
        (format!("#![no_std]\n{plain}"), "`no_std`"),
        (
            format!("#[target_feature(enable = \"aes\")]\n{plain}"),
            "`#[target_feature]`",
        ),
        (marked, "names a safe version"),
    ] {
        std::fs::write(at("a.rs"), &src).expect("write");
        let said = replace(&args).expect_err(want);
        assert!(said.contains(want), "{said}");
        assert_eq!(std::fs::read_to_string(at("a.rs")).expect("read"), src);
    }
    // The crate that a file is a part of.
    for folder in ["src", "src/bin", "examples", "own"] {
        std::fs::create_dir(at(folder)).expect("a folder");
    }
    let none = "#![no_std]\nmod a;\n";
    let cargo = "[package]\n[lib]\npath = \"own/first.rs\"\n";
    let known = |file: &str, toml: &str, lib: &str, main: &str| {
        std::fs::write(at("Cargo.toml"), toml).expect("write");
        std::fs::write(at("src/lib.rs"), lib).expect("write");
        std::fs::write(at("src/main.rs"), main).expect("write");
        std::fs::write(at("own/first.rs"), none).expect("write");
        if !Path::new(&at(file)).exists() {
            std::fs::write(at(file), &plain).expect("write");
        }
        root_without_std(&at(file))
    };
    assert!(known("src/a.rs", "", none, ""));
    assert!(known("src/a.rs", "", "", none));
    assert!(!known("src/a.rs", "", "", ""));
    assert!(known("own/a.rs", cargo, "", ""));
    assert!(!known("src/a.rs", cargo, "", ""));
    for other in [
        "lib = { path = \"own/first.rs\" }\n",
        "[lib]\nname = \"a\"\npath='./own/first.rs'\n",
    ] {
        assert!(known("own/a.rs", other, "", ""), "{other}");
    }
    std::fs::write(at("own/datapath.rs"), none).expect("write");
    let inside = "[lib]\npath = \"own/datapath.rs\"\n";
    assert!(known("own/a.rs", inside, "", ""));
    for elsewhere in [
        "[dependencies]\nb = { path = \"own\" }\n",
        "[package.metadata.a]\nold-path = \"own/first.rs\"\n",
    ] {
        assert!(!known("own/a.rs", elsewhere, "", ""), "{elsewhere}");
    }
    for other in ["src/bin/b.rs", "examples/c.rs", "build.rs", "src/main.rs"] {
        assert!(!known(other, "", none, ""), "{other}");
    }
    assert!(known("src/a.rs", "", none, ""));
    let args = Args {
        def: at("a.ruchy:count"),
        target: at("src/a.rs:count"),
        ..args
    };
    assert_eq!(replace(&args).expect_err("no std"), NO_STD);
}

/// The page names the lengths unless they are those that the same command
/// takes without being told.
#[test]
fn the_command_of_a_page_measures_the_same_lengths() {
    let said = |asm: bool, lengths: &[usize]| {
        let args = Args {
            def: "a.ruchy:f".into(),
            target: "b.rs:f".into(),
            edition: "2021".into(),
            asm,
            lengths: lengths.to_vec(),
            ..Args::default()
        };
        command(&args).expect("a command").contains("--lengths")
    };
    assert!(!said(false, &LENGTHS) && !said(true, &machine::LENGTHS));
    assert!(said(true, &LENGTHS) && said(false, &machine::LENGTHS));
}
