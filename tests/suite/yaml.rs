//! The YAML skin: each benchmark program written in YAML lowers to the
//! same module, byte for byte, as its terse form; and what the skin
//! does not read is refused at its place in the file.

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::yaml;
use std::path::PathBuf;

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus")
}

fn text(name: &str, extension: &str) -> String {
    let path = corpus().join(format!("{name}.{extension}"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The canonical text of the module of a program in YAML.
fn dump(src: &str) -> String {
    let program = yaml::parse(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    lower(&check(&program).unwrap_or_else(|e| panic!("{e}\n{src}"))).dump()
}

fn terse(src: &str) -> String {
    let program = parse(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    lower(&check(&program).unwrap_or_else(|e| panic!("{e}\n{src}"))).dump()
}

/// What is wrong with a program in YAML, as `line:col: message`.
fn refused(src: &str) -> String {
    match yaml::parse(src) {
        Ok(program) => match check(&program) {
            Ok(_) => panic!("accepted:\n{src}"),
            Err(e) => e.to_string(),
        },
        Err(e) => e.to_string(),
    }
}

#[test]
fn every_benchmark_program_has_a_yaml_form_with_the_same_module() {
    let mut seen = 0;
    for entry in std::fs::read_dir(corpus()).expect("the corpus") {
        let path = entry.expect("an entry").path();
        if path.extension().is_none_or(|e| e != "ruchy") {
            continue;
        }
        let name = path.file_stem().and_then(|s| s.to_str()).expect("a name");
        let (a, b) = (terse(&text(name, "ruchy")), dump(&text(name, "yaml")));
        assert!(!a.is_empty(), "{name}");
        assert_eq!(a, b, "{name}");
        seen += 1;
    }
    assert_eq!(seen, 8);
}

#[test]
fn a_file_is_the_yaml_skin_by_its_name() {
    assert!(yaml::names("a.yaml") && yaml::names("dir/a.yml"));
    assert!(!yaml::names("a.ruchy") && !yaml::names("yaml") && !yaml::names("a.yaml.txt"));
}

#[test]
fn marks_contracts_and_both_layouts_are_read() {
    let one = "total def f (x : Int) (y : Int) : Int requires x > 0 requires y > 0 \
               ensures result > 0 := x + y\n";
    let block = "def: f\ntotal: true\ntool: false\nargs:\n  x: Int\n  y: Int\nreturns: Int\n\
                 requires:\n  - x > 0\n  - |\n    y > 0\nensures: result > 0\nbody: x + y\n";
    let flow = "# a comment\n\ndef: f\ntotal: true\nargs: {x: Int, y: Int}\nreturns: Int\n\
                requires: [x > 0, y > 0]\nensures:\n- result > 0\nbody: |-\n\n    x + y\n\n";
    let parsed = parse(one).expect("terse");
    assert_eq!(terse(one), dump(block));
    assert_eq!(terse(one), dump(flow));
    let ruchy::ast::Decl::Fn(a) = &parsed.decls[0] else {
        panic!("a function")
    };
    let ruchy::ast::Decl::Fn(b) = &yaml::parse(block).expect("yaml").decls[0] else {
        panic!("a function")
    };
    assert_eq!((a.total, a.tool, a.requires.len()), (b.total, b.tool, 2));
    let tool = "def: g\ntool: true\nargs: {s: Str}\nreturns: Str\nbody: s\n";
    assert_eq!(terse("tool def g (s : Str) : Str := s\n"), dump(tool));
}

#[test]
fn types_with_parameters_and_types_that_need_a_block_are_read() {
    let one = "type Pair a b := {fst : a, snd : (a, b)}\n\
               type Tree a := | Leaf | Node (Tree a) a (Tree a)\n\
               def main : Int := 1\n";
    let two = "type: Pair\nparams: a b\nrecord:\n  fst: a\n  snd: (a, b)\n---\n\
               type: Tree\nparams: a\nvariants:\n  Leaf: []\n  Node:\n    - Tree a\n    - a\n    - Tree a\n\
               ---\ndef: main\nreturns: Int\nbody: 1\n";
    assert_eq!(terse(one), dump(two));
}

#[test]
fn an_empty_file_and_a_file_of_comments_are_empty_programs() {
    for src in ["", "\n\n", "# nothing\n", "---\n", "---\n# nothing\n---\n"] {
        assert!(yaml::parse(src).expect("empty").decls.is_empty(), "{src:?}");
    }
}

#[test]
fn what_is_wrong_in_text_is_reported_at_its_place_in_the_file() {
    // In a body on the line of its key, and in a block.
    assert!(refused("def: f\nreturns: Int\nbody: 1 + )\n").starts_with("3:11:"));
    assert!(
        refused("def: f\nreturns: Int\nbody: |\n    let x := 1\n    x + )\n").starts_with("5:9:")
    );
    // In a type, in a contract, and found by the checker.
    assert!(refused("def: f\nargs: {x: Int, y: )}\nreturns: Int\nbody: 1\n").starts_with("2:19:"));
    assert!(refused("def: f\nreturns: Int\nrequires:\n  - 1 +\nbody: 1\n").starts_with("4:"));
    let unknown = refused("def: f\nreturns: Int\nbody: |\n  let x := 1\n  x + nope\n");
    assert!(unknown.starts_with("5:7:"), "{unknown}");
    // A contract is one expression.
    assert!(
        refused("def: f\nreturns: Int\nrequires: |\n  1 > 0\n  2 > 0\nbody: 1\n")
            .starts_with("5:3:")
    );
}

#[test]
fn text_yaml_would_read_another_way_is_refused_with_advice() {
    for (value, col) in [
        ("{x := 1}", 0),
        ("[1, 2]", 0),
        ("\"s\"", 7),
        ("'s'", 7),
        ("fun (x : Int) => x", 14),
        ("1 # one", 9),
        ("&a 1", 7),
        ("*a", 7),
        ("!x", 7),
        ("> 1", 7),
        ("- 1", 7),
        ("@x", 7),
        ("x:", 8),
    ] {
        let src = format!("def: f\nreturns: Int\nbody: {value}\n");
        let said = refused(&src);
        if col == 0 {
            assert!(said.contains("below a `|`"), "{value}: {said}");
        } else {
            assert!(said.starts_with(&format!("3:{col}:")), "{value}: {said}");
            assert!(said.contains("below a `|`"), "{value}: {said}");
        }
    }
    let bracket = refused("def: f\nargs: {x: Vec [f64]}\nreturns: Int\nbody: 1\n");
    assert!(bracket.starts_with("2:15:"), "{bracket}");
}

#[test]
fn a_declaration_that_is_not_whole_is_refused() {
    for (src, needle) in [
        ("def: f\nbody: 1\n", "no `returns:`"),
        ("def: f\nreturns: Int\n", "no `body:`"),
        ("returns: Int\nbody: 1\n", "`def:` or `type:`"),
        ("def: f\ntype: T\n", "and not both"),
        (
            "def: f\nreturns: Int\nbody: 1\nbody: 2\n",
            "`body` is given twice",
        ),
        (
            "def: f\nreturns: Int\nbody: 1\ncolor: red\n",
            "`color:` is not known here",
        ),
        (
            "def: f\nreturns: Int\nrecord: {x: Int}\nbody: 1\n",
            "`record:` is not known here",
        ),
        (
            "def: F\nreturns: Int\nbody: 1\n",
            "expected a function name",
        ),
        (
            "def: f g\nreturns: Int\nbody: 1\n",
            "expected a function name",
        ),
        (
            "def: def\nreturns: Int\nbody: 1\n",
            "expected a function name",
        ),
        (
            "def: f\ntotal: yes\nreturns: Int\nbody: 1\n",
            "`true` or `false`",
        ),
        (
            "def: f\nargs: [Int]\nreturns: Int\nbody: 1\n",
            "`args:` is a map",
        ),
        (
            "def: f\nargs: {X: Int}\nreturns: Int\nbody: 1\n",
            "expected a parameter name",
        ),
        (
            "def: f\nargs: {x: Int, x: Int}\nreturns: Int\nbody: 1\n",
            "`x` is given twice",
        ),
        (
            "def: f\nargs: {x: }\nreturns: Int\nbody: 1\n",
            "`x` names nothing",
        ),
        (
            "def: f\nargs: {x: Int,, y: Int}\nreturns: Int\nbody: 1\n",
            "nothing between the commas",
        ),
        (
            "def: f\nargs: {x: Int\nreturns: Int\nbody: 1\n",
            "expected `}`",
        ),
        (
            "def: f\nreturns:\n  x: Int\nbody: 1\n",
            "`returns:` is text",
        ),
        (
            "def: f\nreturns: Int\nrequires: {a: b}\nbody: 1\n",
            "a contract or a list",
        ),
        (
            "def: f\nreturns: Int\nrequires: []\nbody: 1\n",
            "a contract or a list",
        ),
        (
            "def: f\nreturns: Int\nbody: |\n",
            "a block with nothing in it",
        ),
        ("def: f\nreturns: Int\nbody:\n", "`body:` is text"),
        (
            "def: f\nreturns: Int\nbody: |\n    1 +\n  2\n",
            "indented less than the first line",
        ),
        (
            "def: f\nreturns: Int\n  body: 1\n",
            "indented more than what is above",
        ),
        ("  def: f\n", "starts at the left edge"),
        ("def f : Int := 1\n", "expected `name:`"),
        ("- def: f\n", "expected `name:`"),
        (
            "def: f\nreturns: Int\nrequires:\n  -\nbody: 1\n",
            "an item with nothing in it",
        ),
        (
            "def: f\nreturns: Int\nrequires:\n  - a > 0\n    - b\nbody: 1\n",
            "indented more",
        ),
        ("def: f\n\treturns: Int\n", "tab in indentation"),
        ("def: f\nreturns: Int\nbody: |\n\t1\n", "tab in indentation"),
        ("type: T\n", "a type has `record:`"),
        ("type: T\nrecord: {}\n", "a type has `record:`"),
        (
            "type: T\nrecord: {x: Int}\nvariants:\n  A:\n",
            "a type has `record:`",
        ),
        ("type: t\nrecord: {x: Int}\n", "expected a type name"),
        (
            "type: T\nparams: A\nrecord: {x: Int}\n",
            "expected type parameters",
        ),
        ("type: T\nrecord: {X: Int}\n", "expected a field name"),
        (
            "type: T\nvariants:\n  a: []\n",
            "expected a constructor name",
        ),
        (
            "type: T\nvariants:\n  A: Int\n",
            "the list of the types it holds",
        ),
        ("type: T\nvariants:\n  A: [Int\n", "expected `]`"),
    ] {
        let said = refused(src);
        assert!(said.contains(needle), "{src:?}: {said}");
    }
}

#[test]
fn no_text_makes_the_reader_fail_in_another_way_than_a_refusal() {
    // Every prefix and every one-character change of a program is read
    // or refused; none panics.
    let src = text("list", "yaml") + &text("record", "yaml");
    let chars: Vec<char> = src.chars().collect();
    for cut in 0..=chars.len() {
        let prefix: String = chars[..cut].iter().collect();
        let _ = yaml::parse(&prefix);
    }
    for at in 0..chars.len() {
        for with in ['|', '-', ':', '{', '[', ' ', '\n', '#', '\t', 'é'] {
            let mut changed = chars.clone();
            changed[at] = with;
            let _ = yaml::parse(&changed.iter().collect::<String>());
        }
    }
}

#[test]
fn a_tab_in_plain_text_is_refused() {
    // YAML reads a tab before `#` as the start of a comment, and a tab
    // after a `:` as the end of a name.
    for src in [
        "def: f\nreturns: Int\nbody: 1\t# + 1\n",
        "def: f\nreturns: Int\nbody: x:\t1\n",
        "def: f\nreturns:\tInt\nbody: 1\n",
    ] {
        let said = refused(src);
        assert!(
            said.contains("a tab") || said.contains("expected `name:`"),
            "{src:?}: {said}"
        );
    }
    let said = refused("def: f\nreturns: Int\nbody: 1\t# + 1\n");
    assert!(said.starts_with("3:8: a tab"), "{said}");
}

#[test]
fn maps_inside_one_another_have_a_depth_they_do_not_pass() {
    let nest = |levels: usize| {
        let mut src = String::new();
        for level in 0..levels {
            src += &format!("{}k:\n", " ".repeat(level));
        }
        src
    };
    assert!(refused(&nest(40)).contains(
        "nested too deep: more than 32 levels, one inside another; \
         move the inner part into a function of its own"
    ));
    // Far deeper than any stack would take if each level were entered.
    assert!(refused(&nest(3000)).contains("nested too deep"));
    // Thirty levels are read, and refused only for what they say.
    assert!(!refused(&nest(30)).contains("nested too deep"));
}
