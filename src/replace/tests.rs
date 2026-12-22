//! Tests of the pieces; `tests/replace.rs` runs the command.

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
    let used = have(&a.have);
    assert_eq!(used["exp_f64"], "my_exp");
    assert_eq!(used["ln_f64"], "ln_f64");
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
    [a, b].map(|ratio| Speed {
        ratio,
        before: ratio,
        after: 1.0,
    })
}

#[test]
fn only_a_gain_beyond_the_noise_counts() {
    let quiet = [speeds(1.001, 0.999); 3];
    let verdict = |noise: &[Speeds], way: &[Speeds]| judge(noise, way).verdict;
    assert_eq!(verdict(&quiet, &[speeds(1.05, 1.0); 3]), Verdict::Faster);
    assert_eq!(verdict(&quiet, &[speeds(1.0, 1.05); 3]), Verdict::Faster);
    // Less than two percent, or not in every start.
    assert_eq!(verdict(&quiet, &[speeds(1.015, 1.0); 3]), Verdict::Same);
    let once = [speeds(1.05, 1.0), speeds(1.05, 1.0), speeds(1.01, 1.0)];
    assert_eq!(verdict(&quiet, &once), Verdict::Same);
    // Slower in one shape is slower.
    assert_eq!(verdict(&quiet, &[speeds(1.5, 0.9); 3]), Verdict::Slower);
    // The noise of either direction raises the bar.
    let loud = [speeds(1.0, 1.0), speeds(0.9, 1.0), speeds(1.0, 1.0)];
    assert_eq!(verdict(&loud, &[speeds(1.05, 1.0); 3]), Verdict::Same);
    assert_eq!(verdict(&loud, &[speeds(1.2, 1.0); 3]), Verdict::Faster);
}

#[test]
fn the_fastest_body_wins_and_a_tie_is_asked_for() {
    let j = |verdict, ratio| Judged {
        verdict,
        speeds: speeds(ratio, 1.0),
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
    let line = "    // ruchy replace ../m.ruchy:f as-written use=exp_f64=e";
    assert_eq!(
        mark(line),
        Some(("../m.ruchy:f", "as-written", "exp_f64=e"))
    );
    assert_eq!(mark("// ruchy replace m.ruchy:f"), None);
    assert_eq!(mark("// other"), None);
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
    let rows = if f.params.is_empty() { 1 } else { 24 };
    let one = |state: &mut u64, reg: &u32| sample(&f.regs[*reg as usize], &turns, range, state);
    (0..rows)
        .map(|_| f.params.iter().map(|reg| one(state, reg)).collect())
        .collect()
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
    for (_, style) in styles(&have("")) {
        let body = plain::body(f, &names, &style).ok()?;
        if !bodies.contains(&body) {
            bodies.push(body);
        }
    }
    if !plain::scalar(&f.ret) || !f.params.iter().all(|r| plain::scalar(&f.regs[*r as usize])) {
        return None;
    }
    let ready = crate::vm::Ready::new(module, crate::vm::Engine::Interpreter).ok()?;
    let (mut text, mut calls) = (String::new(), String::new());
    let params: Vec<String> = f
        .params
        .iter()
        .zip(&names)
        .map(|(r, n)| format!("{n}: {}", plain::rust_type(&f.regs[*r as usize])))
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
        let given: Vec<String> = row
            .iter()
            .zip(&f.params)
            .map(|((_, bits), r)| literal(&f.regs[*r as usize], bits))
            .collect();
        let values = row.into_iter().map(|(v, _)| v).collect();
        let want = match ready.call(&f.name, values, &|_| Ok(())) {
            Ok(v) => format!("Some({})", literal(&f.ret, &bits(&v)?)),
            Err(_) => "None".to_string(),
        };
        let given = given.join(", ");
        for way in 0..bodies.len() {
            let _ = writeln!(
                calls,
                "same(\"{} {path}\", {want}, || f{k}_{way}({given}));",
                f.name
            );
        }
    }
    Some((text, calls))
}

const COMPARE: &str = "
trait Is: Copy + std::fmt::Debug { fn is(self, other: Self) -> bool; }
impl Is for f64 { fn is(self, o: f64) -> bool { self.to_bits() == o.to_bits() || self.is_nan() && o.is_nan() } }
impl Is for f32 { fn is(self, o: f32) -> bool { self.to_bits() == o.to_bits() || self.is_nan() && o.is_nan() } }
impl Is for i64 { fn is(self, o: i64) -> bool { self == o } }
impl Is for u64 { fn is(self, o: u64) -> bool { self == o } }
impl Is for bool { fn is(self, o: bool) -> bool { self == o } }
fn same<T: Is>(name: &str, want: Option<T>, f: impl Fn() -> T + std::panic::UnwindSafe) {
    let got = std::panic::catch_unwind(f).ok();
    let ok = match (want, got) { (Some(a), Some(b)) => a.is(b), (None, None) => true, _ => false };
    if !ok { println!(\"{name}: {want:?} but {got:?}\"); }
}
";

/// Every function of the examples that can be written as plain Rust gives
/// what the interpreter gives.
#[test]
fn plain_rust_gives_what_the_interpreter_gives() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/wasm");
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("the examples")
        .map(|e| e.expect("an entry").path())
        .collect();
    files.sort();
    let parts = 8;
    let count: usize = std::thread::scope(|s| {
        let files = &files;
        let jobs: Vec<_> = (0..parts)
            .map(|part| s.spawn(move || crate::stack::deep(|| examples(files, part, parts))))
            .collect();
        jobs.into_iter().map(|j| j.join().expect("a part")).sum()
    });
    assert!(count > 1_200, "only {count} functions were compared");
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
