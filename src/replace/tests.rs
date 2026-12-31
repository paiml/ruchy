//! Tests of the pieces; `tests/suite/replace.rs` runs the command.

use super::measure::Speed;
use super::*;
use std::fmt::Write;

fn args(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_string).collect()
}

fn refused(line: &str) -> (String, u8) {
    parse(&args(line)).expect_err(line)
}

#[test]
fn arguments_are_read() {
    let line = "--use exp_f64=my_exp,ln_f64 --range -1.5:2e3 a.ruchy:f --allow-tie b.rs:g";
    let a = parse(&args(line)).expect("arguments");
    assert_eq!((&*a.def, &*a.target), ("a.ruchy:f", "b.rs:g"));
    assert_eq!(a.range, Some((-1.5, 2000.0)));
    assert!(a.allow_tie && !a.check && !a.dry_run && a.edition == "2021");
    let used = have(&a.have).expect("names");
    assert_eq!(used["exp_f64"], "my_exp");
    assert_eq!(used["ln_f64"], "ln_f64");
    assert!(a.lengths == LENGTHS && !a.new_order);
    let a = parse(&args("--new-order --lengths 7,4096 a.ruchy:f b.rs:g")).expect("arguments");
    assert!(a.new_order && a.lengths == [7, 4096]);
    let a = parse(&args("--asm a.ruchy:f b.rs:g")).expect("arguments");
    assert!(a.asm && a.lengths == machine::LENGTHS);
    let a = parse(&args("--asm --lengths 32,1024,16384 a.ruchy:f b.rs:g")).expect("arguments");
    assert_eq!(a.lengths, LENGTHS);
    for with in ["--ptx", "--check", "--new-order", "--allow-tie"] {
        let (said, status) = refused(&format!("--asm {with} a.ruchy:f b.rs:g"));
        assert!(
            status == 2 && said.contains("`--asm` goes without") || with == "--ptx",
            "{said}"
        );
    }
    let a = parse(&args("--avx2 --new-order a.ruchy:f b.rs:g")).expect("arguments");
    assert!(a.avx2 && a.new_order && a.lengths == machine::LENGTHS);
    for with in ["--ptx", "--check", "--asm", "--allow-tie"] {
        let (said, status) = refused(&format!("--avx2 {with} a.ruchy:f b.rs:g"));
        let want = "`--avx2` goes without `--ptx`, `--check`, `--asm` and `--allow-tie`";
        assert!(status == 2 && said.contains(want), "{with}: {said}");
    }
    let a = parse(&args("--check --edition 2018 b.rs")).expect("arguments");
    assert_eq!((a.check, &*a.edition, &*a.target), (true, "2018", "b.rs"));
}

#[test]
fn wrong_arguments_are_named() {
    for (line, want) in [
        ("--use", "`--use` takes a value"),
        ("--range 2:1 a:f b:g", "`--range 2:1`"),
        ("--range 1 a:f b:g", "`--range 1`"),
        ("--range 0:inf a:f b:g", "`--range 0:inf`"),
        ("--lengths 1,x a:f b:g", "`--lengths 1,x`"),
        ("--lengths 0 a:f b:g", "`--lengths 0`"),
        ("--fast a:f b:g", "unknown option `--fast`"),
        ("a:f", "give `FILE.ruchy:DEF`"),
        ("--check a b", "`--check` takes one"),
    ] {
        let (text, status) = refused(line);
        assert!(text.contains(want), "{line}: {text}");
        assert_eq!(status, 2);
    }
    assert!(split("file").is_err() && split(":f").is_err() && split("a:").is_err());
    assert_eq!(split("c:/a.rs:f"), Ok(("c:/a.rs", "f")));
}

fn speeds(a: f64, b: f64) -> Speeds {
    let speed = |ratio| Speed {
        ratio,
        before: ratio,
        after: 1.0,
    };
    vec![speed(a), speed(b)]
}

#[test]
fn only_a_gain_beyond_the_noise_counts() {
    let quiet = vec![speeds(1.001, 0.999); 3];
    let verdict = |noise: &[Speeds], way: &[Speeds]| judge(noise, way).verdict;
    assert_eq!(
        verdict(&quiet, &vec![speeds(1.05, 1.0); 3]),
        Verdict::Faster
    );
    assert_eq!(
        verdict(&quiet, &vec![speeds(1.0, 1.05); 3]),
        Verdict::Faster
    );
    // Less than two percent, or not in every start.
    assert_eq!(verdict(&quiet, &vec![speeds(1.015, 1.0); 3]), Verdict::Same);
    let once = [speeds(1.05, 1.0), speeds(1.05, 1.0), speeds(1.01, 1.0)];
    assert_eq!(verdict(&quiet, &once), Verdict::Same);
    // Slower in one shape is slower.
    assert_eq!(verdict(&quiet, &vec![speeds(1.5, 0.9); 3]), Verdict::Slower);
    // The noise of either direction raises the bar.
    let loud = [speeds(1.0, 1.0), speeds(0.9, 1.0), speeds(1.0, 1.0)];
    assert_eq!(verdict(&loud, &vec![speeds(1.05, 1.0); 3]), Verdict::Same);
    assert_eq!(verdict(&loud, &vec![speeds(1.2, 1.0); 3]), Verdict::Faster);
}

#[test]
fn the_fastest_body_wins_and_a_tie_is_asked_for() {
    let j = |verdict, ratio| Judged {
        verdict,
        speeds: speeds(ratio, 1.0),
        band: vec![1.02; 2],
    };
    let both = [j(Verdict::Faster, 1.1), j(Verdict::Faster, 1.3)];
    assert_eq!(pick(&both, false), Some(1));
    let tied = [
        j(Verdict::Slower, 0.5),
        j(Verdict::Same, 1.0),
        j(Verdict::Same, 1.01),
    ];
    assert_eq!(pick(&tied, false), None);
    assert_eq!(pick(&tied, true), Some(1));
    assert_eq!(pick(&tied[..1], true), None);
    // A level body is shown before a slower one, whatever its other speed.
    assert_eq!(
        nearest(&[j(Verdict::Slower, 1.6), j(Verdict::Same, 1.0)]),
        1
    );
    assert_eq!(
        nearest(&[j(Verdict::Slower, 0.5), j(Verdict::Slower, 0.9)]),
        1
    );
}

#[test]
fn a_body_is_indented_without_rustfmt() {
    let text = "fn f() {\nif a {\nb\n} else {\ng(\n1,\n)\n}\n}";
    let want = "fn f() {\n    if a {\n        b\n    } else {\n        g(\n            1,\n        )\n    }\n}";
    assert_eq!(indented(text), want);
}

#[test]
fn a_check_ignores_only_what_a_formatter_changes() {
    assert_eq!(tight("f(\n  a,\n  b,\n)"), tight("f(a, b)"));
    assert_ne!(tight("a + b"), tight("a - b"));
    assert_eq!(tight("extern \"C\" fn f()"), tight("extern fn f()"));
    assert_ne!(tight("extern \"sysv64\" fn f()"), tight("extern fn f()"));
    // Without the line's end the test is a part of the comment.
    let guard = "    // 17 turns fit a byte.\n    if long { return None; }";
    let moved = "// 17 turns fit a byte. \nif long {return None;}";
    assert_eq!(tight(guard), tight(moved));
    assert_ne!(tight(guard), tight(&guard.replace('\n', " ")));
    for (one, other) in [
        ("a & &b", "a && b"),
        ("a = = b", "a == b"),
        ("\"a b\"", "\"ab\""),
        ("/* a */ b", "/* a b */"),
        ("let a", "leta"),
    ] {
        assert_ne!(tight(one), tight(other), "{one}");
    }
    let line = "    // ruchy replace ../m.ruchy:f as-written use=exp_f64=e";
    let read = |line| mark(line).map(|m| (m.from, m.style, m.used().to_string()));
    let want = ("../m.ruchy:f", "as-written", "exp_f64=e".to_string());
    assert_eq!(read(line), Some(want));
    let line = "// ruchy replace m.ruchy:f lanes new-order";
    assert_eq!(read(line), Some(("m.ruchy:f", "lanes", String::new())));
    assert_eq!(read("// ruchy replace m.ruchy:f"), None);
    assert_eq!(read("// other"), None);
}

/// A mark is read from a file that anyone may have edited.
#[test]
fn a_function_the_file_has_is_a_name() {
    let of = |text: &str| have(text).map(|all| all.into_iter().collect::<Vec<_>>());
    let one = |a: &str, b: &str| Ok(vec![(a.to_string(), b.to_string())]);
    assert_eq!(of("exp_f64=f64::exp"), one("exp_f64", "f64::exp"));
    assert_eq!(of(" exp_f64 "), one("exp_f64", "exp_f64"));
    assert_eq!(of("f=::std::f"), one("f", "::std::f"));
    for bad in [
        "(|_|42.0)",
        "f64::",
        "a.b",
        "4",
        "a=b",
        "f::<g>",
        "",
        "{f}",
        "::",
        "f::::g",
    ] {
        assert!(of(&format!("sqrt_f64={bad}")).is_err(), "{bad}");
    }
}

#[test]
fn a_vector_of_a_stated_size_is_no_slice() {
    let folder = measure::Folder::new().expect("a folder");
    let path = folder.0.join("m.ruchy");
    std::fs::write(&path, "def f (w : Vec f64 4) : f64 := w[0]\n").expect("write");
    let module = compile(&path).expect("compile");
    let found = source::find("fn f(w: &[f64]) -> f64 { w[0] }", "f").expect("found");
    let said = same_types(&module.fns[0], &found).expect_err("any size");
    assert!(
        said.starts_with("`w` has 4 elements in the definition"),
        "{said}"
    );
}

/// It would end the name of the file in the mark.
#[test]
fn a_path_with_a_space_is_refused() {
    let folder = measure::Folder::new().expect("a folder");
    let at = |name: &str| folder.0.join(name).display().to_string();
    for name in ["m.ruchy", "my m.ruchy", "a.rs"] {
        std::fs::write(at(name), "").expect("write");
    }
    let from = |name: &str| from_folder_of(&at("a.rs"), &at(name));
    assert_eq!(from("m.ruchy:f").expect("a name"), "m.ruchy:f");
    let said = from("my m.ruchy:f").expect_err("a space");
    assert_eq!(said, "`my m.ruchy`: a mark cannot name a path with a space");
}

#[test]
fn numbers_near_the_constants_are_tried() {
    let all = measure::turns(&[20.0, 0.0]);
    for x in [20.0, 20.0_f64.next_up(), -20.0, f64::INFINITY, -0.0] {
        assert!(all.iter().any(|y| y.to_bits() == x.to_bits()), "{x}");
    }
    let mut once: Vec<u64> = all.iter().map(|x| x.to_bits()).collect();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), all.len());
}

#[test]
fn lengths_around_the_numbers_of_the_source_are_tried() {
    let all = measure::turning(&[0.5, 32.0, 1.0e300, 4096.0, -7.0, 2.0]);
    assert_eq!(all, [31, 32, 33, 67, 4095, 4096, 4097, 8195]);
}

/// The inputs a function of the examples is asked about.
fn inputs(f: &Func, state: &mut u64) -> Vec<Vec<(Value, String)>> {
    fn loops(ops: &[crate::ir::Op]) -> bool {
        use crate::ir::Op;
        ops.iter().any(|op| match op {
            Op::Loop(_) | Op::For(..) => true,
            Op::If(_, a, b) => loops(a) || loops(b),
            Op::Block(ops) => loops(ops),
            _ => false,
        })
    }
    // A loop up to a very large number would not end.
    let range = Some(if loops(&f.body) {
        (1.0, 9.0)
    } else {
        (-50.0, 50.0)
    });
    let mut numbers = Vec::new();
    constants(&f.body, &mut numbers);
    let turns = if loops(&f.body) {
        vec![1.0, 2.0, 0.5]
    } else {
        measure::turns(&numbers)
    };
    let slices = f.params.iter().any(|r| plain::slice(&f.regs[*r as usize]));
    let rows = match (f.params.is_empty(), slices) {
        (true, _) => 1,
        (_, true) => 96,
        _ => 24,
    };
    let one = |state: &mut u64, reg: &u32| match &f.regs[*reg as usize] {
        Ty::Vec(item, size) => {
            let long = [0, 1, 3, 4, 8, 9, 16, 17, 31, 32, 33, 70][next(state) as usize % 12];
            let n = match size {
                crate::types::Size::Const(n) => *n as usize,
                _ => long,
            };
            let all = (0..n).map(|_| sample(item, &turns, range, state));
            let (values, words): (Vec<_>, Vec<_>) = all.unzip();
            (Value::agg(values), slice(item, &words))
        }
        ty => {
            let (value, word) = sample(ty, &turns, range, state);
            (value, literal(ty, &word))
        }
    };
    (0..rows)
        .map(|_| f.params.iter().map(|reg| one(state, reg)).collect())
        .collect()
}

/// A slice of numbers. Floats are one text of their bits, which `rustc` reads
/// in less time than a call per number.
fn slice(item: &Ty, words: &[String]) -> String {
    let table = |f: &str| format!("{f}(\"{}\")", words.join(" "));
    match item {
        Ty::F64 => table("f64s"),
        Ty::F32 => table("f32s"),
        _ => {
            let words: Vec<String> = words.iter().map(|w| literal(item, w)).collect();
            format!("&[{}]", words.join(", "))
        }
    }
}

fn literal(ty: &Ty, bits: &str) -> String {
    match ty {
        Ty::F64 => format!("f64::from_bits(0x{bits})"),
        Ty::F32 => format!("f32::from_bits(0x{bits})"),
        Ty::Int => format!("0x{bits}_u64 as i64"),
        Ty::Nat => format!("0x{bits}"),
        _ => (bits == "1").to_string(),
    }
}

/// One function of an example, and a line for each input it is asked.
fn example(
    module: &Module,
    path: &str,
    f: &Func,
    k: usize,
    state: &mut u64,
) -> Option<(String, String)> {
    let names: Vec<String> = (0..f.params.len()).map(|k| format!("p{k}")).collect();
    let mut bodies = Vec::new();
    for (_, style) in styles(&have("").expect("no names"), "") {
        let body = plain::body(f, &names, &style).ok()?;
        if !bodies.contains(&body) {
            bodies.push(body);
        }
    }
    if !plain::scalar(&f.ret) {
        return None;
    }
    // A search through a slice of random numbers may not end.
    let slices = f.params.iter().any(|r| plain::slice(&f.regs[*r as usize]));
    let turns = f.body.iter().any(|op| matches!(op, crate::ir::Op::Loop(_)));
    if slices && turns && !path.ends_with("strides.ruchy") {
        return None;
    }
    let ready = crate::vm::Ready::new(module, crate::vm::Engine::Interpreter).ok()?;
    let (mut text, mut calls) = (String::new(), String::new());
    let params: Vec<String> = f
        .params
        .iter()
        .zip(&names)
        .map(|(r, n)| match &f.regs[*r as usize] {
            Ty::Vec(item, _) => format!("{n}: &[{}]", plain::rust_type(item)),
            ty => format!("{n}: {}", plain::rust_type(ty)),
        })
        .collect();
    let ret = plain::rust_type(&f.ret);
    for (way, body) in bodies.iter().enumerate() {
        let _ = writeln!(
            text,
            "fn f{k}_{way}({}) -> {ret} {{\n{body}}}",
            params.join(", ")
        );
    }
    for row in inputs(f, state) {
        let given: Vec<String> = row.iter().map(|(_, text)| text.clone()).collect();
        let values = row.into_iter().map(|(v, _)| v).collect();
        let want = match ready.call(&f.name, values, &|_| Ok(())) {
            Ok(v) => format!("Some({})", literal(&f.ret, &bits(&v)?)),
            Err(_) => "None".to_string(),
        };
        calls += "{\n";
        for (name, given) in names.iter().zip(&given) {
            let _ = writeln!(calls, "let {name} = {given};");
        }
        let _ = writeln!(
            calls,
            "for f in WAYS {{ same(WHAT, {want}, &|| f({})); }}",
            names.join(", ")
        );
        calls += "}\n";
    }
    let types: Vec<&str> = params
        .iter()
        .filter_map(|p| Some(p.split_once(": ")?.1))
        .collect();
    let ways: Vec<String> = (0..bodies.len()).map(|way| format!("f{k}_{way}")).collect();
    let calls = format!(
        "const WHAT: &str = \"{} {path}\";\nconst WAYS: &[fn({}) -> {ret}] = &[{}];\n{calls}",
        f.name,
        types.join(", "),
        ways.join(", ")
    );
    Some((text, calls))
}

const COMPARE: &str = "
trait Is: Copy + std::fmt::Debug { fn is(self, other: Self) -> bool; }
impl Is for f64 { fn is(self, o: f64) -> bool { self.to_bits() == o.to_bits() || self.is_nan() && o.is_nan() } }
impl Is for f32 { fn is(self, o: f32) -> bool { self.to_bits() == o.to_bits() || self.is_nan() && o.is_nan() } }
impl Is for i64 { fn is(self, o: i64) -> bool { self == o } }
impl Is for u64 { fn is(self, o: u64) -> bool { self == o } }
impl Is for bool { fn is(self, o: bool) -> bool { self == o } }
fn f64s(bits: &str) -> &'static [f64] { bits.split_whitespace().map(|b| f64::from_bits(u64::from_str_radix(b, 16).unwrap())).collect::<Vec<_>>().leak() }
fn f32s(bits: &str) -> &'static [f32] { bits.split_whitespace().map(|b| f32::from_bits(u32::from_str_radix(b, 16).unwrap())).collect::<Vec<_>>().leak() }
fn same<T: Is>(name: &str, want: Option<T>, f: &dyn Fn() -> T) {
    let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f())).ok();
    let ok = match (want, got) { (Some(a), Some(b)) => a.is(b), (None, None) => true, _ => false };
    if !ok { println!(\"{name}: {want:?} but {got:?}\"); }
}
";

/// Every function of the examples that can be written as plain Rust gives
/// what the interpreter gives.
#[test]
fn plain_rust_gives_what_the_interpreter_gives() {
    let mut files: Vec<PathBuf> = Vec::new();
    let dir = std::env::temp_dir().join(format!("ruchy-examples-{}", std::process::id()));
    if !crate::tests::in_package() {
        // The variants of the examples too: other numbers, and so other calls.
        let mut script = std::process::Command::new("bash");
        script.current_dir(env!("CARGO_MANIFEST_DIR"));
        script.args(["scripts/examples.sh", "examples/wasm"]);
        assert!(script.arg(&dir).status().expect("bash starts").success());
        let all = std::fs::read_dir(&dir).expect("the examples");
        files.extend(all.map(|e| e.expect("an entry").path()));
    }
    for name in ["strides", "constants"] {
        let name = format!("tests/data/{name}.ruchy");
        files.push(Path::new(env!("CARGO_MANIFEST_DIR")).join(name));
    }
    files.sort();
    let parts = 8;
    let count: usize = std::thread::scope(|s| {
        let files = &files;
        let jobs: Vec<_> = (0..parts)
            .map(|part| s.spawn(move || crate::stack::deep(|| examples(files, part, parts))))
            .collect();
        jobs.into_iter().map(|j| j.join().expect("a part")).sum()
    });
    let _ = std::fs::remove_dir_all(&dir);
    let least = [1_200, 25][usize::from(crate::tests::in_package())];
    assert!(count > least, "only {count} functions were compared");
}

/// A loop that walks slices, with bounds, steps and indexes drawn at random.
/// Two in three are a loop over parts but for one thing at most. `c` is `a` by another
/// name, `d` may change on the way, and `p` is a place with a name.
fn random_loop(name: usize, state: &mut u64) -> String {
    let mut pick = |all: &[&str]| all[next(state) as usize % all.len()].to_string();
    let item = pick(&["f64", "f64", "f32"]);
    let number = |n: &str| match &*item {
        "f64" => format!("({n})"),
        _ => format!("(f64_to_f32 ({n}))"),
    };
    let width = pick(&["1", "1", "2", "4", "4", "5"]);
    let odd = pick(&[
        "", "step", "name", "place", "place", "place", "more", "deep", "turns", "outer", "outer",
    ]);
    let near = pick(&["1", "1", "0"]) == "1";
    let may = |what: &str| !near || odd == what;
    let step = match may("step") {
        true => pick(&[&width, "1", "3"]),
        false => width.clone(),
    };
    let from = pick(&["0", "0", "0", "i", "a.len"]);
    let whole = format!("a.len / {width} * {width}");
    let to = pick(&["a.len", "a.len", "b.len", "j", &whole, &whole]);
    let test = match &*width {
        "1" => format!("at < {to}"),
        w => pick(&[&format!("at < {to}"), &format!("at + {w} <= {to}")]),
    };
    let mut terms = Vec::new();
    let mut lines = String::new();
    for (slice, often) in [("a", 12), ("b", 6), ("c", 3), ("d", 3)] {
        if matches!(slice, "c" | "d") && !may("name") {
            continue;
        }
        let place = if width == "1" { "at" } else { "at + k" };
        terms.extend(vec![format!("{slice}[{place}]"); often * 2]);
        terms.extend(vec![format!("{slice}[p]"); often / 3]);
    }
    if may("place") {
        for place in ["at", "k + at", "0", "k", "i", "at + 1", "i + k"] {
            terms.extend(["a", "b", "c"].map(|slice| format!("{slice}[{place}]")));
        }
        terms.extend(["at", "k", "a.len"].map(|n| number(&format!("nat_to_f64 ({n})"))));
    }
    // Values from around the loop, some of them only an index.
    let outer = may("outer") && pick(&["0", "1"]) == "1";
    if outer {
        for value in ["w[o]", "w[o]", "w[q]", "w[i]", "w[j]"] {
            terms.extend(vec![value.to_string(); 4]);
        }
        terms.extend(["o", "q", "n"].map(|n| number(&format!("nat_to_f64 {n}"))));
    }
    let one = |pick: &mut dyn FnMut(&[&str]) -> String| {
        pick(&terms.iter().map(String::as_str).collect::<Vec<_>>())
    };
    for _ in 0..pick(&["1", "1", "22"]).len() {
        let (x, y, z) = (one(&mut pick), one(&mut pick), one(&mut pick));
        let sum = format!("s[k] := s[k] + {x} * {y}");
        let when = format!("if {z} > {} then\n        {sum}", number("1.0"));
        let line = match may("more") {
            true => pick(&[&sum, &when, "d := b"]),
            false => sum,
        };
        let _ = writeln!(lines, "      {line}");
    }
    // A slice may be read in the nested loop only.
    let deep = match may("deep") {
        true => pick(&["", "0", "1", "2", &width]),
        false => String::new(),
    };
    if !deep.is_empty() {
        if pick(&["0", "1"]) == "1" {
            lines.clear();
        }
        let x = pick(&["a[at + m]", "a[at + m]", "a[p]", "b[p]", "a[m]"]);
        let y = one(&mut pick);
        let _ = writeln!(lines, "      for m in 0..{deep} do");
        let _ = writeln!(lines, "        s[k] := s[k] + {x} * {y}");
    }
    let turns = match may("turns") {
        true => pick(&[&width, "1", "3"]),
        false => width.clone(),
    };
    let mut head = format!("    for k in 0..{turns} do\n      let p := at + k\n");
    if width == "1" {
        head = "    let k := 0\n    let p := at + k\n".to_string();
        lines = lines.replace("      ", "    ");
    }
    let (zero, last) = (number("0.0"), number("nat_to_f64 at"));
    let mut whole = format!(
        "  let mut at := {from}
  while {test} do
{head}{lines}    at := at + {step}
"
    );
    if outer {
        let inside = whole.replace("\n  ", "\n    ");
        whole = format!(
            "  let n := a.len
  let w := [{zero}, {}, {}, {}]
  let mut at := 0
  for o in 0..2 do
    let q := o + 1
  {}
",
            number("1.5"),
            number("2.0"),
            number("-3.0"),
            inside.replace("let mut at", "at").trim_end()
        );
    }
    format!(
        "def f{name} (a b : Vec {item} ?) (i j : Nat) : {item} :=
  let mut c := a
  let mut d := a
  let mut s := fill 5 {zero}
{whole}  s[0] + s[1] + s[2] + s[3] + s[4] + {last}

"
    )
}

/// Loops that nobody thought of give what the interpreter gives, or are not
/// written as loops over parts.
#[test]
fn random_loops_over_slices_give_what_the_interpreter_gives() {
    let seen: usize = std::thread::scope(|s| {
        let one = |part: usize| {
            let folder = measure::Folder::new().expect("a folder");
            let path = folder.0.join(format!("{part}_strides.ruchy"));
            let mut state = 1_000 + part as u64;
            let src: String = (0..60).map(|k| random_loop(k, &mut state)).collect();
            std::fs::write(&path, src).expect("write");
            let module = compile(&path).unwrap_or_else(|e| panic!("{e}"));
            let names = ["a", "b", "i", "j"].map(str::to_string);
            let seen = |f: &&Func| {
                let style = &styles(&have("").expect("no names"), "")[2].1;
                let body = plain::body(f, &names, style).expect("a body");
                body.contains("as_chunks") || body.contains("].iter()")
            };
            let seen = module.fns.iter().filter(seen).count();
            assert_eq!(examples(&[path], 0, 1), 60);
            seen
        };
        let jobs = [0, 1, 2, 3].map(|part| s.spawn(move || crate::stack::deep(|| one(part))));
        jobs.into_iter().map(|j| j.join().expect("a part")).sum()
    });
    assert!((24..200).contains(&seen), "{seen} of 240 are over parts");
}

/// A loop over parts with more around it: loops, resets of the place, all of
/// the slice again, and reads of the place, each there or not.
fn random_rest(name: usize, state: &mut u64) -> String {
    let mut pick = |all: &[&str]| all[next(state) as usize % all.len()].to_string();
    let reset = [
        "",
        "",
        "at := 0",
        "at := 0",
        "if t > 1 then",
        "if at > 6 then",
    ];
    let part = "while at + 4 <= a.len do
      for k in 0..4 do
        s[k] := s[k] * 0.5 + a[at + k]
      at := at + 4";
    let read = "t := t + at";
    let tail = "while at < a.len do
      s[0] := s[0] + a[at]
      at := at + 1";
    let mut lines = vec![pick(&reset), pick(&["", read]), part.to_string()];
    for _ in 0..pick(&["", "1", "22", "333"]).len() {
        lines.push(pick(&[
            "",
            read,
            "at := 1",
            "if at > 6 then",
            part,
            part,
            tail,
        ]));
    }
    lines.push(pick(&["", read, "at := 0"]));
    let around = pick(&[
        "",
        "for o in 0..3 do",
        "while turn * 9 + at < 30 do",
        "while turn < 3 do",
        "while turn < 3 && at < 9 do",
        "while turn < 3 || at > 9 && turn < 5 do",
    ]);
    let mut text = String::new();
    if !around.is_empty() {
        let _ = writeln!(text, "  {around}\n    turn := turn + 1");
    }
    for line in lines.iter().filter(|line| !line.is_empty()) {
        let then = if line.ends_with("then") {
            "\n      at := 0"
        } else {
            ""
        };
        let _ = writeln!(text, "    {line}{then}");
    }
    if around.is_empty() {
        text = text.replace("\n  ", "\n")[2..].to_string();
    }
    let last = pick(&["", "", " + nat_to_f64 at"]);
    format!(
        "def f{name} (a : Vec f64 ?) : f64 :=
  let mut s := fill 4 0.0
  let mut t := 0
  let mut turn := 0
  let mut at := 0
{text}  s[0] + s[1] * 3.0 + s[2] * 5.0 + s[3] * 7.0 + nat_to_f64 (t + turn){last}

"
    )
}

/// The step of a loop over parts is left out only where nobody reads the
/// place it gives.
#[test]
fn the_place_after_a_loop_over_parts_is_right() {
    let seen: usize = std::thread::scope(|s| {
        let one = |part: usize| {
            let folder = measure::Folder::new().expect("a folder");
            let path = folder.0.join(format!("{part}_strides.ruchy"));
            let mut state = 2_000 + part as u64;
            let src: String = (0..40).map(|k| random_rest(k, &mut state)).collect();
            std::fs::write(&path, src).expect("write");
            let module = compile(&path).unwrap_or_else(|e| panic!("{e}"));
            let seen = |f: &&Func| {
                let style = &styles(&have("").expect("no names"), "")[2].1;
                let body = plain::body(f, &["a".to_string()], style).expect("a body");
                // `if v5 > 0 { … v2 = v2.checked_add(v5)… }`
                let counts = body.split("if ").filter_map(|s| s.split_once(" > 0 {"));
                let mut counts = counts.map(|(count, _)| count);
                counts.any(|count| !body.contains(&format!("checked_add({count})")))
            };
            let seen = module.fns.iter().filter(seen).count();
            assert_eq!(examples(&[path], 0, 1), 40);
            seen
        };
        let jobs = [0, 1, 2, 3].map(|part| s.spawn(move || crate::stack::deep(|| one(part))));
        jobs.into_iter().map(|j| j.join().expect("a part")).sum()
    });
    assert!(
        (12..80).contains(&seen),
        "{seen} of 160 have a step left out"
    );
}

/// The loops of `strides.ruchy` are over parts of the slices exactly where
/// it says so.
#[test]
fn a_loop_over_parts_is_seen() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/strides.ruchy");
    let src = read(&path).expect("read");
    let module = compile(&path).expect("compile");
    assert!(module.fns.len() >= 14);
    for f in &module.fns {
        let names: Vec<String> = (0..f.params.len()).map(|k| format!("p{k}")).collect();
        let bodies = styles(&have("").expect("no names"), "#[cold]\n").map(|(_, s)| {
            let body = plain::body(f, &names, &s);
            body.unwrap_or_else(|e| panic!("{}: {e}", f.name))
        });
        let said = src.contains(&format!("-- chunks\ndef {} ", f.name));
        let parts = |body: &str| body.contains("as_chunks") || body.contains("].iter()");
        assert!(!parts(&bodies[0]), "{}", bodies[0]);
        assert_eq!(parts(&bodies[2]), said, "{}: {}", f.name, bodies[2]);
        // A loop that changes a number of the function stays in it.
        let apart = said
            && ![
                "one_by_one",
                "start_past_end",
                "an_outside_sum",
                "another_elsewhere",
                "by_a_sum_from_outside",
            ]
            .contains(&&*f.name);
        let head = "#[cold]\n#[inline(never)]\nfn lanes1(";
        assert_eq!(bodies[4].starts_with(head), apart, "{}", bodies[4]);
    }
}

#[test]
fn the_dot_product_is_written_with_fused_steps() {
    let src = "def f (a b : Vec f32 ?) : f32 :=\n  fma_f32 a[0] b[0] (f64_to_f32 1.5)\n";
    let folder = measure::Folder::new().expect("a folder");
    let path = folder.0.join("a.ruchy");
    std::fs::write(&path, src).expect("write");
    let module = compile(&path).expect("compile");
    let names = ["a".to_string(), "b".to_string()];
    let body = plain::body(&module.fns[0], &names, &Style::default()).expect("a body");
    assert_eq!(body, "a[0].mul_add(b[0], 1.5)\n");
}

#[test]
fn fma_f64_is_written_with_mul_add() {
    let src = "def f (a b : Vec f64 ?) : f64 :=\n  fma_f64 a[0] b[0] 1.5\n";
    let folder = measure::Folder::new().expect("a folder");
    let path = folder.0.join("a.ruchy");
    std::fs::write(&path, src).expect("write");
    let module = compile(&path).expect("compile");
    let names = ["a".to_string(), "b".to_string()];
    let body = plain::body(&module.fns[0], &names, &Style::default()).expect("a body");
    assert_eq!(body, "a[0].mul_add(b[0], 1.5)\n");
}

#[test]
fn range_bounds_u32_edge_cases() {
    let folder = measure::Folder::new().expect("a folder");
    let ruchy = folder.0.join("a.ruchy");
    let rust = folder.0.join("a.rs");
    std::fs::write(
        &ruchy,
        "def rev (i : Nat) (bits : Nat) : Nat :=\n  \
           let mut v := i\n  \
           let mut acc := 0\n  \
           for k in 0..bits do\n    \
             acc := acc * 2 + v % 2\n    \
             v := v / 2\n  \
           acc\n",
    )
    .expect("write ruchy");
    // Asserting `bits <= 16` verifies that `--range 0:16` excludes out-of-range
    // `u32` edge values (such as 47 or `u32::MAX`) instead of hanging.
    std::fs::write(
        &rust,
        "pub fn rev(mut i: usize, bits: u32) -> usize {\n  \
           assert!(bits <= 16);\n  \
           let mut out = 0usize;\n  \
           for _ in 0..bits {\n    \
             out = (out << 1) | (i & 1);\n    \
             i >>= 1;\n  \
           }\n  \
           out\n\
         }\n",
    )
    .expect("write rust");
    let args = [
        "--dry-run".to_string(),
        "--allow-tie".to_string(),
        "--range".to_string(),
        "0:16".to_string(),
        format!("{}:rev", ruchy.display()),
        format!("{}:rev", rust.display()),
    ];
    let (res, status) = cli(&args, "");
    assert_eq!(status, 0, "replace failed: {res:?}");
}

#[test]
fn wrapping_arithmetic_is_written_as_the_methods_of_u64() {
    let src = "def f (a b : Nat) : Nat :=\n  \
               wrapping_mul (wrapping_sub a 48) (wrapping_add 7 b)\n";
    let folder = measure::Folder::new().expect("a folder");
    let path = folder.0.join("a.ruchy");
    std::fs::write(&path, src).expect("write");
    let module = compile(&path).expect("compile");
    let names = ["a".to_string(), "b".to_string()];
    let body = plain::body(&module.fns[0], &names, &Style::default()).expect("a body");
    let want = "a.wrapping_sub(48).wrapping_mul(u64::wrapping_add(7, b))\n";
    assert_eq!(body, want);
}

fn examples(files: &[PathBuf], part: usize, parts: usize) -> usize {
    let (mut text, mut calls) = (String::from(COMPARE), Vec::new());
    let mut state = part as u64;
    let mut seen = std::collections::HashSet::new();
    for path in files.iter().skip(part).step_by(parts) {
        // Many examples differ in their numbers only.
        let src = read(path).expect("an example");
        let shape: String = src.chars().filter(|c| !c.is_ascii_digit()).collect();
        if !seen.insert(shape) {
            continue;
        }
        let Ok(module) = compile(path) else {
            continue;
        };
        for f in &module.fns {
            if let Some((function, rows)) = example(
                &module,
                &path.display().to_string(),
                f,
                calls.len(),
                &mut state,
            ) {
                text += &function;
                calls.push(rows);
            }
        }
    }
    for (k, rows) in calls.iter().enumerate() {
        let _ = writeln!(text, "fn t{k}() {{\n{rows}}}");
    }
    text += "fn main() {\nstd::panic::set_hook(Box::new(|_| {}));\n";
    for k in 0..calls.len() {
        let _ = writeln!(text, "t{k}();");
    }
    text += "}\n";
    let folder = measure::Folder::new().expect("a folder");
    let (source, exe) = (folder.0.join("all.rs"), folder.0.join("all"));
    std::fs::write(&source, text).expect("write");
    let mut rustc = Command::new("rustc");
    rustc.args(["--edition", "2021", "--cap-lints", "allow", "-o"]);
    let built = rustc.args([&exe, &source]).output().expect("rustc");
    let said = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{}", &said[..said.len().min(3000)]);
    let ran = Command::new(&exe).output().expect("run");
    let said = String::from_utf8_lossy(&ran.stdout);
    assert!(ran.status.success() && said.is_empty(), "{said}");
    calls.len()
}

#[test]
fn a_page_names_no_folder_of_a_mark() {
    let code = "fn f() {\n    // ruchy replace ../../home/a b/x/m.ruchy:f plain use=fma\n    a / b // ruchy replace a/b\n}";
    let want =
        "fn f() {\n    // ruchy replace m.ruchy:f plain use=fma\n    a / b // ruchy replace a/b\n}";
    assert_eq!(no_folders(code), want);
    assert_eq!(no_folders(want), want);
}

/// A file may refuse every warning, so these have none, in any style, also
/// where a parameter was `mut`.
#[test]
fn no_body_has_a_warning() {
    let sum = |ty: &str, turn: &str| {
        let zero = if ty == "f32" { "f64_to_f32 0.0" } else { "0.0" };
        format!("(a : Vec {ty} n) (b : Vec {ty} n) : {ty} :=\n  let mut s := {zero}\n  for i in 0..a.len do\n    {turn}\n  s\n")
    };
    let mut defs = Vec::new();
    for ty in ["f64", "f32"] {
        let head = format!("fn count(mut a: &[{ty}], mut b: &[{ty}]) -> {ty}");
        for turn in [
            "s := s + (a[i] + b[i])",
            "s := s + a[i] * b[i]",
            "s := max_f64 s (a[i] - b[i])",
            "s := if a[i] < b[i] then s + a[i] else s",
        ] {
            let turn = turn.replace("max_f64", &format!("max_{ty}"));
            defs.push((sum(ty, &turn), head.clone()));
        }
    }
    defs.push((
        "(a : f64) (b : f64) : f64 := a * b + 1.0\n".into(),
        "fn count(mut a: f64, mut b: f64) -> f64".into(),
    ));
    defs.push((
        "(a : Vec Nat n) (b : Nat) : Nat :=\n  let mut c := 0\n  for i in 0..a.len do\n    if a[i] == b then\n      c := c + 1\n  c\n".into(),
        "fn count(mut a: &[u8], mut b: u8) -> usize".into(),
    ));
    // The place in the slice, with and without a use of it after the loop.
    let parts = "(a : Vec f64 n) (b : f64) : f64 :=
  let mut s := fill 8 0.0
  let mut at := 0
  while at + 8 <= a.len do
    for j in 0..8 do
      s[j] := s[j] + a[at + j] * b
    at := at + 8
";
    let rest = "  while at < a.len do\n    s[0] := s[0] + a[at]\n    at := at + 1\n";
    // Again from the start, and three times over.
    let turn = "while at + 8 <= a.len do\n    for j in 0..8 do\n      s[j] := s[j] * a[at + j]\n    at := at + 8\n";
    let again = format!("  at := 0\n  {turn}");
    let turn = turn.replace('\n', "\n  ");
    let thrice = format!("  for k in 0..3 do\n    at := 0\n    {}\n", turn.trim_end());
    for rest in ["", rest, &again, &thrice] {
        defs.push((
            format!("{parts}{rest}  s[0] + s[1] + s[7]\n"),
            "fn count(a: &[f64], mut b: f64) -> f64".into(),
        ));
    }
    let mut program = String::new();
    for (k, (def, head)) in defs.iter().enumerate() {
        let module = module(&format!("def f {def}"), "a.ruchy").expect(def);
        let func = definition(&module, "f").expect("the definition");
        let (src, found) = super::machine_tests::found(head);
        same_types(func, &found).expect("the types");
        let names: Vec<String> = found.params.iter().map(|(n, _)| n.clone()).collect();
        for (style, how) in fitted(&have("").expect("no names"), &found, "") {
            let body = plain::body(func, &names, &how).expect("a body");
            let file = with_body(&src, &found, &body, Path::new("."), "2021");
            let style = style.replace('-', "_");
            let _ = write!(program, "pub mod {style}{k} {{\npub {file}}}\n");
        }
    }
    super::machine_tests::run(
        "warnings",
        &(program + "fn main() {}\n"),
        &["-A", "dead_code"],
    );
}
