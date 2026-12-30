use super::*;
use crate::ast::Decl;
use crate::replace::avx2;

const GOLDEN: &str = include_str!("golden.html");

fn host() -> Host {
    Host {
        date: "2026-12-22".into(),
        cpu: "A <Processor> & Co".into(),
        system: "x86_64-linux".into(),
        threads: 8,
        load: Some(0.25),
        rustc: "rustc 1.95.0".into(),
    }
}

fn speed(ratio: f64) -> Speed {
    Speed {
        ratio,
        before: 12.0,
        after: 12.0 / ratio,
    }
}

fn judged(verdict: Verdict, ratios: [f64; 2]) -> Judged {
    Judged {
        verdict,
        speeds: ratios.map(speed).to_vec(),
        band: vec![1.02, 1.08],
    }
}

fn shapes() -> Vec<String> {
    ["one after another", "each needing the last"]
        .map(String::from)
        .to_vec()
}

fn report<'a>(judged: &'a [Judged], copy: &'a [Speed], shapes: &'a [String]) -> Report<'a> {
    Report {
        name: "power",
        command: "ruchy replace a.ruchy:power a.rs:power".into(),
        outcome: Outcome::Written,
        definition: "def power (x : f64) : f64 :=\n  if x < 0.0 && x > -1.0 then x else x * x\n",
        before: "pub fn power(x: f64) -> f64 {\n    x.powi(2)\n}",
        after: "pub fn power(x: f64) -> f64 {\n    x * x\n}",
        shown: 0,
        styles: vec!["plain", "chunks of 32"],
        judged,
        copy,
        shapes,
        inputs: 202_000,
        wraps: false,
        new_order: false,
        farthest: None,
        range: None,
        alike: false,
        choice: None,
        host: host(),
        version: "5.21.0",
        features: &[],
        sources: ["ab".repeat(32), "cd".repeat(32)],
    }
}

#[test]
fn a_page_is_the_same_to_the_byte() {
    let judged = [
        judged(Verdict::Faster, [2.0, 1.25]),
        judged(Verdict::Slower, [0.5, 1.01]),
    ];
    let (copy, shapes) = ([speed(1.01), speed(0.93)], shapes());
    let page = report(&judged, &copy, &shapes).page();
    if page != GOLDEN {
        let new = std::env::temp_dir().join("ruchy-report-golden.html");
        std::fs::write(&new, &page).expect("write");
        panic!(
            "src/replace/page/golden.html is not {}: look at it, then copy it",
            new.display()
        );
    }
}

/// The JSON in a page.
fn facts(page: &str) -> Json {
    let from = "id=\"report\">";
    let at = page.find(from).expect("the element") + from.len();
    let end = at + page[at..].find("</script>").expect("its end");
    crate::json::read(&page[at..end]).expect("JSON")
}

fn get<'a>(json: &'a Json, name: &str) -> &'a Json {
    let Json::Object(all) = json else {
        panic!("{json:?}")
    };
    &all.iter().find(|(k, _)| k == name).expect(name).1
}

#[test]
fn no_text_ends_an_element_or_an_attribute() {
    let bad = "</script></pre><script>alert(1)</script>\"'&";
    let judged = [judged(Verdict::Same, [1.0, 1.0])];
    let (copy, shapes) = ([speed(1.0), speed(1.0)], [bad.to_string(), bad.to_string()]);
    let mut report = report(&judged, &copy, &shapes);
    report.name = bad;
    report.command = bad.into();
    report.definition = bad;
    report.before = bad;
    report.after = bad;
    report.styles = vec![bad];
    report.farthest = Some(bad);
    report.wraps = true;
    report.choice = Some((bad, bad));
    report.new_order = true;
    report.host.cpu = bad.into();
    report.host.rustc = bad.into();
    let page = report.page();
    assert_eq!(page.matches("<script").count(), 1, "{page}");
    assert_eq!(page.matches("</script").count(), 1, "{page}");
    assert_eq!(page.matches("</pre>").count(), 3, "{page}");
    assert!(!page.contains("alert(1)</"), "{page}");
    let json = facts(&page);
    for name in ["function", "command", "rust_after", "farthest", "shown"] {
        assert_eq!(get(&json, name), &Json::Str(bad.into()), "{name}");
    }
}

/// Only of machine code does a page say that something is proven, and of a
/// body that was not kept it says so, also where it is the nearest and shown.
#[test]
fn a_page_says_what_is_proven_of_a_body_with_unsafe() {
    let judged = [judged(Verdict::Faster, [2.0, 1.25])];
    let (copy, shapes) = ([speed(1.0), speed(1.0)], shapes());
    let of = |outcome, shown, choice| {
        let mut report = report(&judged, &copy, &shapes);
        (report.outcome, report.styles, report.choice) = (outcome, vec![shown], choice);
        report.page()
    };
    let said = "  for each length:\n  rows 64 long: 1.257x\n  a b: 1.3x\n  proven: linux\n  kept, with `a<b`\n  a ` b\n";
    for style in [machine::STYLE, avx2::STYLE] {
        for (outcome, shown, kept) in [
            (Outcome::Written, style, true),
            (Outcome::Shown, style, true),
            (Outcome::Unchanged, style, false),
            (Outcome::Unchanged, "chunks", false),
            (Outcome::Written, "chunks", false),
        ] {
            let page = of(outcome, shown, Some((style, said)));
            let proven = style == machine::STYLE;
            assert_eq!(
                page.contains("Lean has proven, with a model of the processor"),
                proven
            );
            assert_eq!(page.contains("nothing is proven of them"), !proven);
            assert_eq!(page.contains("It was tried and not kept."), !kept, "{page}");
            let lines = "<p>For each length:</p>\n<pre tabindex=\"0\">rows 64 long: 1.257x\na b: 1.3x</pre>\n<p>Proven: linux</p>\n<p>Kept, with <code>a&lt;b</code></p>\n<p>A ` b</p>\n";
            assert!(page.contains(lines), "{page}");
            let json = Json::Str(said.trim_end().into());
            assert_eq!(get(&facts(&page), "unsafe_body"), &json);
        }
    }
    let page = of(Outcome::Written, "chunks", None);
    assert!(!page.contains("unsafe</code>"), "{page}");
    assert_eq!(get(&facts(&page), "unsafe_body"), &Json::Null);
}

#[test]
fn a_loss_and_a_tie_are_shown_like_a_win() {
    let (copy, shapes) = ([speed(1.0), speed(1.0)], shapes());
    let of = |outcome, verdict, ratios| {
        let judged = [judged(verdict, ratios)];
        let mut report = report(&judged, &copy, &shapes);
        report.styles = vec!["plain"];
        report.outcome = outcome;
        (report.verdict(), report.page())
    };
    let all = [
        (
            Outcome::Written,
            Verdict::Faster,
            [1.5, 1.5],
            "Faster: the function was replaced",
        ),
        (
            Outcome::Shown,
            Verdict::Same,
            [1.0, 1.0],
            "No difference beyond the noise: the function would be replaced (this was a dry run)",
        ),
        (
            Outcome::Unchanged,
            Verdict::Same,
            [1.0, 0.99],
            "No faster beyond the noise: the function was not changed",
        ),
        (
            Outcome::Unchanged,
            Verdict::Slower,
            [0.4, 0.5],
            "Slower: the function was not changed",
        ),
    ];
    for (outcome, verdict, ratios, said) in all {
        let (got, page) = of(outcome, verdict, ratios);
        assert_eq!(got, said);
        assert_eq!(page.matches("class=\"bar\"").count(), 2);
        let title = "Rust from Ruchy, not used";
        assert_eq!(page.contains(title), outcome == Outcome::Unchanged);
    }
}

#[test]
fn what_was_not_compared_is_said() {
    let judged = [judged(Verdict::Faster, [1.5, 1.5])];
    let (copy, shapes) = ([speed(1.0), speed(1.0)], shapes());
    let mut report = report(&judged, &copy, &shapes);
    report.styles = vec!["plain"];
    report.new_order = true;
    report.farthest = Some("8.4e-4 of it: 1.5, was 1.25");
    report.range = Some((-2.0, 2.5));
    report.alike = true;
    report.host.load = None;
    let features = ["avx2".to_string(), "fma".to_string()];
    report.features = &features;
    report.inputs = 1 << 32;
    let page = report.page();
    for part in [
        "every new body gave the same result as the others for 4,294,967,296 inputs",
        "asked for 2,000 of them",
        "results may differ from it. In a sample the most one moved was 8.4e-4 of it: 1.5, was 1.25, which is not a bound.",
        "inputs from -2 to 2.5.",
        "Other lengths were not tried",
        "not known, on 8 threads",
        "timed build, target features avx2, fma",
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
    let json = facts(&page);
    assert_eq!(get(&json, "inputs"), &Json::Int(1 << 32));
    assert_eq!(get(get(&json, "host"), "load"), &Json::Null);
    report.farthest = None;
    assert!(!report.page().contains("the most one moved"));
}

#[test]
fn a_speed_that_is_no_number_has_no_bar() {
    let judged = [judged(Verdict::Same, [f64::NAN, 0.0])];
    let (copy, shapes) = ([speed(1.0), speed(1.0)], shapes());
    let mut report = report(&judged, &copy, &shapes);
    report.styles = vec!["plain"];
    let page = report.page();
    let svg = &page[page.find("<svg").expect("a chart")..page.find("</svg>").expect("its end")];
    assert!(!svg.contains("NaN") && !svg.contains("inf"), "{svg}");
    assert!(!svg.contains("class=\"bar\""), "{svg}");
    assert_eq!(svg.matches(">not measured</text>").count(), 2, "{svg}");
}

#[test]
fn a_speed_has_three_figures() {
    let all = [
        (0.5, "0.50x"),
        (9.994, "9.99x"),
        (49.21, "49.2x"),
        (791.86, "792x"),
    ];
    for (ratio, said) in all {
        assert_eq!(times(ratio), said);
    }
}

#[test]
fn a_definition_is_found_in_its_file() {
    let src = "-- def b is below\ndef a : Nat := 1\n\ntotal def b (x : Nat) : Nat\nrequires x > 0 :=\n  x\n\n  -- more\n-- next\ntotal def c := 2\n";
    assert_eq!(definition(src, "a"), "def a : Nat := 1");
    let b = "total def b (x : Nat) : Nat\nrequires x > 0 :=\n  x";
    assert_eq!(definition(src, "b"), b);
    assert_eq!(definition(src, "c"), "total def c := 2");
    for def in [
        "def f (x : f64) : f64 :=\n  let y := x * x\n-- note\n  y * y",
        "def f (x : f64) : f64 :=\n  x\n* x",
        "def f (x : f64) : f64 :=\n  (x * x\n)",
        "def f (x : f64) : f64 := g (\nx,\nx)",
        "total def  f (x : f64) : f64\nrequires x > 0.0 := x -- why",
        "def f (x : f64) : f64 := if x < 0.0 then -x\nelse x * 2.0",
        "def f (n : Nat) : Nat := match n\n| 0 => 1\n| _ => 2",
    ] {
        shown_whole(&format!(
            "-- a\ndef e : Nat := 1\n{def}\ndef g : Nat := 1\n"
        ));
        let src = format!("-- a\ndef e := f\n\n{def}\n\n  -- the next\n-- one\ndef g := 1\n");
        assert_eq!(definition(&src, "f"), def);
        assert_eq!(definition(def, "f"), def);
    }
    assert_eq!(definition("steps:\n  - x\n", "steps"), "steps:\n  - x");
}

/// Checks that what is shown of each function of `src` parses to that
/// function, and gives how many there are.
fn shown_whole(src: &str) -> usize {
    let Ok(program) = crate::parse::parse(src) else {
        return 0;
    };
    let mut seen = 0;
    for decl in &program.decls {
        let Decl::Fn(f) = decl else { continue };
        let shown = definition(src, &f.name);
        // On the same line as in the file, so that the positions agree.
        let at = "\n".repeat(f.pos.line as usize - 1) + &shown;
        let again = crate::parse::parse(&at).map(|p| p.decls);
        assert_eq!(again.as_ref(), Ok(&vec![decl.clone()]), "{shown}");
        seen += 1;
    }
    seen
}

#[test]
fn every_definition_of_this_repository_is_shown_whole() {
    let mut folders = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))];
    let mut seen = 0;
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let (path, name) = (entry.path(), entry.file_name());
            let name = name.to_string_lossy();
            if entry.file_type().unwrap().is_dir() {
                if name != "target" && !name.starts_with('.') {
                    folders.push(path);
                }
            } else if name.ends_with(".ruchy") {
                seen += shown_whole(&std::fs::read_to_string(path).unwrap_or_default());
            }
        }
    }
    assert!(seen > 0);
}

#[test]
fn unchanged_headline_never_contradicts_a_faster_row() {
    let (copy, shapes) = ([speed(1.0), speed(1.0)], shapes());
    // Case 1: shown style itself is Faster (e.g., unsafe body faster than original, not kept).
    let j1 = [
        judged(Verdict::Same, [1.0, 1.0]),
        judged(Verdict::Faster, [1.5, 1.0]),
    ];
    let mut r1 = report(&j1, &copy, &shapes);
    r1.outcome = Outcome::Unchanged;
    r1.shown = 1;
    assert_eq!(
        r1.verdict(),
        "Faster, not kept: the function was not changed"
    );
    assert!(!r1.page().contains("No faster beyond the noise"));

    // Case 2: shown style is Same, another row is Faster.
    let mut r2 = report(&j1, &copy, &shapes);
    r2.outcome = Outcome::Unchanged;
    r2.shown = 0;
    assert_eq!(
        r2.verdict(),
        "Faster, not kept: the function was not changed"
    );
    assert!(!r2.page().contains("No faster beyond the noise"));
}
