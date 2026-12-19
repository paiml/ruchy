//! The English skin: each benchmark program written in English, and
//! again as a spoken transcript, lowers to the same module, byte for
//! byte, as its terse form; every example reads in exactly one way by
//! the grammar file; and what the skin does not read is refused.

use ruchy::check::check;
use ruchy::english::{self, Grammar, GRAMMAR};
use ruchy::lower::lower;
use ruchy::parse::parse;
use std::path::PathBuf;
use std::process::Command;

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus")
}

fn text(name: &str, extension: &str) -> String {
    let path = corpus().join(format!("{name}.{extension}"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn benchmarks() -> Vec<String> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(corpus()).expect("the corpus") {
        let path = entry.expect("an entry").path();
        if path.extension().is_some_and(|e| e == "ruchy") {
            let name = path.file_stem().and_then(|s| s.to_str()).expect("a name");
            names.push(name.to_string());
        }
    }
    names.sort();
    assert_eq!(names.len(), 8);
    names
}

/// The canonical text of the module of a program in English.
fn dump(src: &str) -> String {
    let program = english::parse(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    lower(&check(&program).unwrap_or_else(|e| panic!("{e}\n{src}"))).dump()
}

fn terse(src: &str) -> String {
    let program = parse(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    lower(&check(&program).unwrap_or_else(|e| panic!("{e}\n{src}"))).dump()
}

fn refused(src: &str) -> String {
    match english::parse(src) {
        Ok(_) => panic!("read: {src}"),
        Err(e) => e.to_string(),
    }
}

fn shipped() -> Grammar {
    Grammar::read(GRAMMAR).expect("the grammar file")
}

#[test]
fn every_benchmark_program_has_an_english_form_with_the_same_module() {
    for name in benchmarks() {
        let (a, b) = (terse(&text(&name, "ruchy")), dump(&text(&name, "en")));
        assert!(!a.is_empty(), "{name}");
        assert_eq!(a, b, "{name}");
    }
}

#[test]
fn every_benchmark_program_has_a_spoken_transcript_with_the_same_module() {
    for name in benchmarks() {
        let said = text(&name, "voice");
        // A transcript: words and spaces. No punctuation, no line
        // structure, and no number in digits.
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == ' ';
        assert!(said.trim_end().chars().all(plain), "{name}");
        let digits = |w: &str| w.chars().all(|c| c.is_ascii_digit());
        assert!(!said.split_whitespace().any(digits), "{name}");
        assert_eq!(terse(&text(&name, "ruchy")), dump(&said), "{name}");
    }
}

#[test]
fn every_example_reads_in_exactly_one_way() {
    let grammar = shipped();
    let mut seen = 0;
    for name in benchmarks() {
        for form in ["en", "voice"] {
            let ways = grammar.ways(&text(&name, form)).expect("a count");
            assert!(!ways.is_empty(), "{name}.{form}");
            assert!(ways.iter().all(|n| *n == 1), "{name}.{form}: {ways:?}");
            seen += ways.len();
        }
    }
    for (english, _) in PAIRS {
        let ways = grammar.ways(english).expect("a count");
        assert!(ways.iter().all(|n| *n == 1), "{english}: {ways:?}");
        seen += ways.len();
    }
    assert!(seen > 40, "{seen}");
}

#[test]
fn a_grammar_that_reads_a_text_two_ways_is_counted_and_refused() {
    let loose =
        "s = \"say\" NAME UPPER e => def $2 : $3 := $4\ne = e \"plus\" e => $1 + $3\ne = NUM\n";
    let grammar = Grammar::read(loose).expect("a grammar");
    assert_eq!(grammar.ways("say main Int 1 plus 2").expect("a count"), [1]);
    assert_eq!(
        grammar
            .ways("say main Int 1 plus 2 plus 3")
            .expect("a count"),
        [2]
    );
    assert_eq!(grammar.ways("say main Int plus").expect("a count"), [0]);
    assert!(grammar.parse("say main Int 1 plus 2").is_ok());
    let e = grammar
        .parse("say main Int 1 plus 2 plus 3")
        .expect_err("two readings");
    assert_eq!(
        e.to_string(),
        "1:1: this declaration reads in more than one way"
    );
    // The same text under rules that say which `plus` comes first.
    let tight =
        "s = \"say\" NAME UPPER e => def $2 : $3 := $4\ne = e \"plus\" a => $1 + $3\ne = a\na = NUM\n";
    let grammar = Grammar::read(tight).expect("a grammar");
    assert_eq!(
        grammar
            .ways("say main Int 1 plus 2 plus 3")
            .expect("a count"),
        [1]
    );
}

#[test]
fn a_grammar_file_that_is_wrong_is_refused_with_its_line() {
    let cases = [
        ("", "no rules"),
        ("s \"say\"\n", "line 1: expected `rule = symbols`"),
        ("s = \"say\" e\n", "line 1: no rule named `e`"),
        (
            "s = \"Say\"\n",
            "line 1: `\"Say\"` is not a word in small letters",
        ),
        (
            "s = \"say\" NUM => $1\n",
            "line 1: `$1` names no symbol that gives tokens",
        ),
        (
            "s = \"say\" NUM => $3\n",
            "line 1: `$3` names no symbol that gives tokens",
        ),
        (
            "s = \"say\" NUM => $0\n",
            "line 1: `$0` names no symbol that gives tokens",
        ),
        (
            "s = \"say\" NUM => begin\n",
            "line 1: `begin` is not a terse token",
        ),
        ("s = =>\n", "line 1: a rule needs a symbol"),
        ("=> = \"say\"\n", "line 1: expected `rule = symbols`"),
        ("s = \"say\" NUM =>\n", "line 1: nothing follows `=>`"),
        ("s = \"say\" a\na = b\nb = a\n", "rule `a` is itself"),
        ("s = NAME\n", "a declaration must start with a word"),
        (
            "s = \"say\" a\na = \"say\"\n",
            "rule `a` uses the start of a declaration inside one",
        ),
        (
            "s = h NUM\nh = \"say\"\nh = NUM h\n",
            "a declaration must start with a word",
        ),
        (
            "s = h NUM\nh = \"say\"\na = NUM h\n",
            "rule `a` uses the start of a declaration inside one",
        ),
    ];
    for (file, wrong) in cases {
        match Grammar::read(file) {
            Ok(_) => panic!("read: {file}"),
            Err(e) => assert_eq!(e, wrong, "{file}"),
        }
    }
}

/// A text in English and the terse text it is the same program as.
const PAIRS: &[(&str, &str)] = &[
    (
        "define main giving Int as two million five thousand ten",
        "def main : Int := 2005010",
    ),
    (
        "define main giving Int as nine hundred ninety nine plus nineteen plus forty",
        "def main : Int := 999 + 19 + 40",
    ),
    (
        "define main giving Int as three billion two hundred",
        "def main : Int := 3000000200",
    ),
    (
        "define main giving f64 as twelve point zero five times 2.5",
        "def main : f64 := 12.05 * 2.5",
    ),
    (
        "define main giving Int as negative 3 minus negative (4 mod 3)",
        "def main : Int := -3 - -(4 % 3)",
    ),
    (
        "define main giving Bool as not (1 is at most 2) or 3 is at least 4 and also 5 is more than 6",
        "def main : Bool := !(1 <= 2) || 3 >= 4 && 5 > 6",
    ),
    (
        "define main giving Bool as 1 differs from 2 and also true or false",
        "def main : Bool := 1 != 2 && true || false",
    ),
    (
        "define total half taking n as Int giving Int requires n is at least 0 ensures result is at most n as n over 2\n\
         define main giving Int as half of 9",
        "total def half (n : Int) : Int requires n >= 0 ensures result <= n := n / 2\n\
         def main : Int := half 9",
    ),
    (
        "define pick taking c as Bool and a as Int and b as Int giving Int as if c then a else b. \
         define main giving Int as pick of true and 1 and if false then 2 else 3",
        "def pick (c : Bool) (a : Int) (b : Int) : Int := if c then a else b\n\
         def main : Int := pick true 1 (if false then 2 else 3)",
    ),
    (
        "define main giving Int as begin\n  let xs be list 1 and 2 and 3 end -- three\n  give xs at (1 plus 1)\nend",
        "def main : Int :=\n  let xs := [1, 2, 3]\n  xs[1 + 1]",
    ),
    (
        "define first taking xs as (Vec of Int and 2) giving Int as xs at 0\n\
         define main giving Int as first of list 7 and 8 end",
        "def first (xs : Vec Int 2) : Int := xs[0]\ndef main : Int := first [7, 8]",
    ),
    (
        "define main giving Int as begin let changing n be 0 \
         while n is less than 3 do set n to if n equals 1 then begin give n plus 2 end else n plus 1 end \
         give n end",
        "def main : Int :=\n  let mut n := 0\n  while n < 3 do\n    n := if n == 1 then\n      n + 2\n    else n + 1\n  n",
    ),
    (
        "type Shape is either Dot or Box of Int and Int\n\
         define area taking s as Shape giving Int as match s when Dot give 0 when Box w h give w times h end\n\
         define main giving Int as area of Box of 3 and 4",
        "type Shape := | Dot | Box Int Int\n\
         def area (s : Shape) : Int := match s | Dot => 0 | Box w h => w * h\n\
         def main : Int := area (Box 3 4)",
    ),
];

#[test]
fn the_forms_of_the_skin_are_the_terse_forms() {
    for (english, same) in PAIRS {
        assert_eq!(dump(english), terse(same), "{english}");
    }
}

/// `one hundred and five` could be one number or two, and is refused;
/// said in a way that can be heard one way only, it is read.
#[test]
fn and_after_a_round_number_is_refused() {
    let heard = "`and` after this number can be heard as one number or as two: \
                 leave it out for one, or put the first in `open` and `close`";
    let cases = [
        ("define main giving Int as one hundred and five", 39),
        ("define main giving Int as two thousand and twenty", 40),
        ("define main giving Int as one hundred and 5", 39),
        (
            "define main giving Int as pair of 100 and 5 plus three million and one",
            64,
        ),
    ];
    for (src, col) in cases {
        assert_eq!(refused(src), format!("1:{col}: {heard}"), "{src}");
    }
    let same = [
        (
            "define main giving Int as one hundred five",
            "def main : Int := 105",
        ),
        (
            "define main giving Int as pair of open one hundred close and five",
            "def main : Int := pair 100 5",
        ),
        (
            "define main giving Int as pair of 100 and 5",
            "def main : Int := pair 100 5",
        ),
        (
            "define main giving Int as pair of twenty one and five",
            "def main : Int := pair 21 5",
        ),
        (
            "define main giving Bool as one hundred equals 100 and also true",
            "def main : Bool := 100 == 100 && true",
        ),
    ];
    for (english, terse_form) in same {
        let english =
            format!("define pair taking a as Int and b as Int giving Int as a plus b {english}");
        let terse_form = format!("def pair (a : Int) (b : Int) : Int := a + b\n{terse_form}");
        assert_eq!(dump(&english), terse(&terse_form), "{english}");
    }
}

#[test]
fn what_the_skin_does_not_read_is_refused_at_its_place() {
    let cases = [
        (
            "main giving Int as 1",
            "1:1: a declaration starts with `type` or `define`",
        ),
        (
            "define main giving Int as 1 + 2",
            "1:29: the English form does not use `+`",
        ),
        (
            "define main giving Int as \"a\"",
            "1:27: the English form does not use `\"`",
        ),
        (
            "define main giving Int as 12abc",
            "1:27: letters directly after a number",
        ),
        (
            "define main giving Int as 99999999999999999999",
            "1:27: integer literal exceeds 64 bits",
        ),
        (
            "define main giving Int as twenty billion billion",
            "1:1: this declaration cannot be read as the English form; look near 1:42",
        ),
        (
            "define main giving Int as",
            "1:1: this declaration cannot be read as the English form; look near 1:8",
        ),
        (
            "define main giving Int as 1 plus",
            "1:1: this declaration cannot be read as the English form; look near 1:29",
        ),
        (
            "define main giving Int\n  as f 2",
            "1:1: this declaration cannot be read as the English form; look near 2:8",
        ),
        // Two numbers side by side are two numbers, and no rule takes them.
        (
            "define main giving Int as one one",
            "1:1: this declaration cannot be read as the English form; look near 1:31",
        ),
        // A word of the grammar, a number word or a terse keyword is no name.
        (
            "define give giving Int as 1",
            "1:1: this declaration cannot be read as the English form; look near 1:8",
        ),
        (
            "define point giving Int as 1",
            "1:1: this declaration cannot be read as the English form; look near 1:8",
        ),
        (
            "define mut giving Int as 1",
            "1:1: this declaration cannot be read as the English form; look near 1:8",
        ),
        (
            "define _ giving Int as 1",
            "1:1: this declaration cannot be read as the English form; look near 1:8",
        ),
    ];
    let mut off = Vec::new();
    for (src, wrong) in cases {
        let got = refused(src);
        if !got.starts_with(wrong) {
            off.push(format!("{src}\n  got  {got}\n  want {wrong}"));
        }
    }
    assert!(off.is_empty(), "{}", off.join("\n"));
}

#[test]
fn a_text_with_no_declaration_is_the_empty_program() {
    for src in ["", "  \n-- nothing\n", ", . ;"] {
        assert!(
            english::parse(src).expect("a program").decls.is_empty(),
            "{src:?}"
        );
    }
}

#[test]
fn a_declaration_too_deep_or_too_long_is_refused_and_nothing_fails() {
    let wrong = "1:1: this declaration is too long or too deeply nested for the English form";
    let deep = format!(
        "define main giving Int as {}1{}",
        "(".repeat(5000),
        ")".repeat(5000)
    );
    assert_eq!(refused(&deep), wrong);
    let long = format!("define main giving Int as 1{}", " plus 1".repeat(20000));
    assert_eq!(refused(&long), wrong);
    // What is within the limits is read.
    let fine = format!(
        "define main giving Int as {}1{}{}",
        "(".repeat(20),
        ")".repeat(20),
        " plus 1".repeat(100)
    );
    assert_eq!(
        dump(&fine),
        terse(&format!("def main : Int := 1{}", " + 1".repeat(100)))
    );
}

fn ruchy(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .args(args)
        .output()
        .expect("ruchy runs");
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (
        out.status.code().unwrap_or(-1),
        text(&out.stdout),
        text(&out.stderr),
    )
}

#[test]
fn a_file_named_as_english_or_voice_is_read_as_this_skin() {
    for name in ["calls", "record"] {
        let path = |form: &str| corpus().join(format!("{name}.{form}"));
        let want = ruchy(&["run", &path("ruchy").to_string_lossy()]);
        assert_eq!(want.0, 0, "{name}");
        assert_eq!(want.1, text(name, "out"), "{name}");
        for form in ["en", "voice"] {
            assert_eq!(
                ruchy(&["run", &path(form).to_string_lossy()]),
                want,
                "{name}.{form}"
            );
        }
    }
    let dir = std::env::temp_dir().join(format!("ruchy-english-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory");
    let file = dir.join("bad.en").to_string_lossy().into_owned();
    std::fs::write(&file, "define main giving Int as 1 plus\n").expect("a file");
    let (status, out, err) = ruchy(&["run", &file]);
    assert_eq!((status, out.as_str()), (1, ""));
    assert!(
        err.starts_with(&format!(
            "{file}:1:1: this declaration cannot be read as the English form; look near 1:29"
        )),
        "{err}"
    );
    std::fs::remove_dir_all(&dir).expect("removed");
}
