//! Tests of the bodies compiled for AVX2: that they give what a plain loop
//! gives, that they run where they should, and their marks.

use super::machine_tests::{found, run};
use super::trial::best_wide;
use super::*;

const DOT: &str = "def dot (a : Vec f32 n) (b : Vec f32 n) : f32 :=
  let mut s := fill 16 (f64_to_f32 0.0)
  let mut at := 0
  while at + 16 <= a.len do
    for k in 0..16 do
      s[k] := s[k] + a[at + k] * b[at + k]
    at := at + 16
  let mut all := f64_to_f32 0.0
  for k in 0..16 do
    all := all + s[k]
  while at < a.len do
    all := all + a[at] * b[at]
    at := at + 1
  all
";
const PARSE: &str = include_str!("../../lean/asm/parse.ruchy");

/// Whether this processor has AVX2.
fn has() -> bool {
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("avx2");
    #[cfg(not(target_arch = "x86_64"))]
    false
}

/// Every body for the function `head`: safe Rust with the same compiled for
/// AVX2, and where the processor has that, the second alone.
fn bodies(program: &str, def: &str, head: &str) -> Vec<String> {
    let (src, found) = found(head);
    let module = module(program, "a.ruchy").expect("a program");
    let func = definition(&module, def).expect("the definition");
    // For the marks: any files that are there.
    let here = env!("CARGO_MANIFEST_DIR");
    let args = Args {
        def: format!("{here}/lean/asm/parse.ruchy:f"),
        target: format!("{here}/src/lib.rs:count"),
        edition: "2021".into(),
        ..Args::default()
    };
    let mut ways = ways(func, &found, &src, &args).expect("bodies");
    if let Ok(known) = machine::find(func, &found) {
        for (style, body) in known.safe(&found) {
            let way = Way::new(style, String::new(), body, &found, &src, &args);
            ways.push(way.expect("a body"));
        }
    }
    let wides = wides(func, &found, &ways, &args).expect("bodies");
    let mut out = Vec::new();
    for (way, wide) in ways.iter().zip(&wides) {
        assert_eq!(way.style, wide.style);
        out.push(avx2::body(&way.body, &wide.body, 40, func, &found));
        if has() {
            let (_, names) = found.takes_and_names();
            let none = format!("let _ = ({names},);\nunreachable!()\n");
            let only = avx2::body(&none, &wide.body, 0, func, &found);
            out.push(only.replace(".len() >= 0", ".len() < usize::MAX"));
        }
    }
    out
}

/// A program with the functions `bodies`, all with the signature `head`.
fn program(head: &str, bodies: &[String], ty: &str, main: &str) -> String {
    let (mut out, mut names) = (String::new(), Vec::new());
    for (k, body) in bodies.iter().enumerate() {
        out += &format!(
            "{} {{\n{body}}}\n",
            head.replace("fn count", &format!("fn way{k}"))
        );
        names.push(format!("way{k}"));
    }
    let all = names.join(", ");
    format!(
        "{out}const WAYS: [{ty}; {}] = [{all}];\n{main}",
        names.len()
    )
}

/// Builds it twice: for any processor, and for those with AVX2 alone.
fn both(name: &str, source: &str) {
    assert_eq!(run(name, source, &[]).0, "");
    if has() {
        let all = ["-C", "target-cpu=x86-64-v3"];
        assert_eq!(run(&format!("{name}-v3"), source, &all).0, "");
    }
}

#[test]
fn a_sum_in_a_stated_order_has_the_same_bits() {
    let head = "fn count(a: &[f32], safe: &[f32]) -> f32";
    let bodies = bodies(DOT, "dot", head);
    assert!(bodies.len() >= 2, "{}", bodies.len());
    // A parameter has the name of a function of the body.
    assert!(bodies[0].contains("fn safe_(a: &[f32], safe: &[f32]) -> f32"));
    let main = "
fn main() {
    let mut x = 1u32;
    let mut next = || {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        ((x >> 16) as f32 - 16_000.0) * 1.0e-3 * [1.0, 1.0e-6, 1.0e6][(x >> 8) as usize % 3]
    };
    let a: Vec<f32> = (0..3000).map(|_| next()).collect();
    let b: Vec<f32> = (0..3000).map(|_| next()).collect();
    for len in (0..200).chain([1023, 1024, 1025, 2900]) {
        let (a, b) = (&a[len % 8..][..len], &b[len % 5..][..len]);
        let mut lanes = [0.0f32; 16];
        for i in 0..len / 16 * 16 { lanes[i % 16] += a[i] * b[i]; }
        let mut want = 0.0f32;
        for lane in lanes { want += lane; }
        for i in len / 16 * 16..len { want += a[i] * b[i]; }
        for (k, way) in WAYS.iter().enumerate() {
            let got = way(a, b);
            if got.to_bits() != want.to_bits() { println!(\"way {k}, {len} long: {got}, not {want}\"); }
        }
    }
    // A shorter second slice is an error in all of them.
    std::panic::set_hook(Box::new(|_| ()));
    for len in [16, 39, 40, 64] {
        for (k, way) in WAYS.iter().enumerate() {
            let way = std::panic::catch_unwind(|| way(&a[..len], &b[..len - 1]));
            if way.is_ok() { println!(\"way {k}, {len} long: no error\"); }
        }
    }
}
";
    let ty = "fn(&[f32], &[f32]) -> f32";
    both("avx2-dot", &program(head, &bodies, ty, main));
}

/// Fused steps need FMA, which is asked for with AVX2: without it each is a
/// call. The sums of the loop go through `black_box` in one of the bodies.
#[test]
fn fused_steps_are_compiled_for_fma() {
    let fused = DOT.replace(
        "s[k] + a[at + k] * b[at + k]",
        "fma_f32 a[at + k] b[at + k] s[k]",
    );
    let head = "fn count(a: &[f32], b: &[f32]) -> f32";
    let bodies = bodies(&fused, "dot", head);
    for body in &bodies {
        assert!(body.contains(avx2::ENABLE_FMA), "{body}");
        assert!(!body.contains(avx2::ENABLE), "{body}");
        let asks =
            "is_x86_feature_detected!(\"avx2\") && std::arch::is_x86_feature_detected!(\"fma\")";
        assert!(body.contains(asks), "{body}");
    }
    assert!(bodies
        .iter()
        .any(|b| b.contains("= core::hint::black_box(")));
    let main = "
fn main() {
    let mut x = 1u32;
    let mut next = || {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        ((x >> 16) as f32 - 16_000.0) * 1.0e-3 * [1.0, 1.0e-6, 1.0e6][(x >> 8) as usize % 3]
    };
    let a: Vec<f32> = (0..3000).map(|_| next()).collect();
    let b: Vec<f32> = (0..3000).map(|_| next()).collect();
    for len in (0..100).chain([1023, 1024, 1025, 2900]) {
        let (a, b) = (&a[len % 8..][..len], &b[len % 5..][..len]);
        let mut lanes = [0.0f32; 16];
        for i in 0..len / 16 * 16 { lanes[i % 16] = a[i].mul_add(b[i], lanes[i % 16]); }
        let mut want = 0.0f32;
        for lane in lanes { want += lane; }
        for i in len / 16 * 16..len { want += a[i] * b[i]; }
        for (k, way) in WAYS.iter().enumerate() {
            let got = way(a, b);
            if got.to_bits() != want.to_bits() { println!(\"way {k}, {len} long: {got}, not {want}\"); }
        }
    }
}
";
    let ty = "fn(&[f32], &[f32]) -> f32";
    both("avx2-fused", &program(head, &bodies, ty, main));
}

/// A sum by blocks gives what the loop gives, and panics where it does: at
/// the first sum that does not fit, and for a slice that is too short.
#[test]
fn a_sum_by_blocks_is_the_sum() {
    let def = "def added (a b : Vec Nat ?) (from : Nat) : Nat :=
  let mut s := from
  for i in 0..a.len do
    s := b[i] + s
    if a[i] > 3 then
      s := s + (a[i] + 2) * b[i]
  s
";
    let head = "fn count(a: &[u8], b: &[u8], from: u64) -> u64";
    let bodies = bodies(def, "added", head);
    // Of 257 * 255 + 255 for each turn.
    let blocks = "for (v2, v4) in b[..a.len()].chunks(65282).zip(a.chunks(65282))";
    assert!(bodies.iter().any(|b| b.contains(blocks)), "{bodies:?}");
    let main = "
fn main() {
    std::panic::set_hook(Box::new(|_| ()));
    let mut x = 1u32;
    let mut next = || {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (x >> 16) as u8
    };
    let any: Vec<u8> = (0..140_000).map(|_| next()).collect();
    let most = vec![255u8; 140_000];
    for (a, b) in [(&any[1..], &any[..]), (&most[1..], &most[..])] {
        for len in (0..70).chain([65281, 65282, 65283, 130564, 130565]) {
            let (a, b) = (&a[..len], &b[..len]);
            let sum = |a: &[u8], b: &[u8]| -> u64 {
                a.iter().zip(b).map(|(a, b)| {
                    let (a, b) = (u64::from(*a), u64::from(*b));
                    b + if a > 3 { (a + 2) * b } else { 0 }
                }).sum()
            };
            let all = sum(a, b);
            for from in [0, u64::MAX - all, u64::MAX - all / 2, u64::MAX] {
                let want = from.checked_add(all);
                for (k, way) in WAYS.iter().enumerate() {
                    let got = std::panic::catch_unwind(|| way(a, b, from)).ok();
                    if got != want { println!(\"way {k}, {len} long: {got:?}, not {want:?}\"); }
                }
            }
            if len > 0 {
                for (k, way) in WAYS.iter().enumerate() {
                    let got = std::panic::catch_unwind(|| way(a, &b[1..], 0));
                    if got.is_ok() { println!(\"way {k}, {len} long: no error\"); }
                }
            }
        }
    }
}
";
    let ty = "fn(&[u8], &[u8], u64) -> u64";
    both("avx2-blocks", &program(head, &bodies, ty, main));
}

/// Only a sum of small terms that nothing else reads goes by blocks.
#[test]
fn a_loop_that_is_no_small_sum_is_not_by_blocks() {
    let by_blocks = |lines: &str, item: &str| {
        let def = format!(
            "def f (a b : Vec Nat ?) : Nat :=\n  let mut s := 1\n  let mut t := 0\n  \
             for i in 0..a.len do\n    {lines}\n  s + t\n"
        );
        let (_, found) = found(&format!("fn count(a: &[{item}], b: &[{item}]) -> u64"));
        let module = module(&def, "a.ruchy").expect("a program");
        let func = definition(&module, "f").expect("the definition");
        let body = styled(func, &found, "blocks", "", "").expect("a body");
        body.contains(".chunks(")
    };
    for (lines, item) in [
        ("s := s + a[i] * b[i]", "u8"),
        ("s := a[i] + s", "u16"),
        ("if a[i] < b[i] then\n      s := s + 1", "u64"),
        ("s := s + a[i]\n    s := s + 7", "u8"),
    ] {
        assert!(by_blocks(lines, item), "{item}: {lines}");
    }
    for (lines, item) in [
        // Too large for blocks, or of no known size.
        ("s := s + a[i] * b[i]", "u16"),
        ("s := s + a[i]", "u32"),
        ("s := s + a[i]", "u64"),
        // Something reads the sum, or the place.
        ("s := s + a[i]\n    t := s", "u8"),
        ("s := s + s", "u8"),
        ("s := s + a[i] * i", "u8"),
        ("if s > 9 then\n      s := s + a[i]", "u8"),
        // It is not a sum alone.
        ("s := s * 2 + a[i]", "u8"),
        ("s := s + (a[i] - b[i])", "u8"),
        ("s := s + a[i]\n    t := t + b[i]", "u8"),
        ("s := a[i]", "u8"),
        // An element that not every turn reads, or another one.
        ("if a[i] > 3 then\n      s := s + b[i]", "u8"),
        ("s := s + a[i] + b[0]", "u8"),
    ] {
        assert!(!by_blocks(lines, item), "{item}: {lines}");
    }
}

/// The versions written by hand have functions of their own.
#[test]
fn the_numbers_of_a_text_are_added_as_a_loop_adds_them() {
    let head = "fn count(block: &[u8]) -> usize";
    let bodies = bodies(PARSE, "parse", head);
    let apart = format!("{}#[inline(never)]\nfn block(", avx2::ENABLE);
    assert!(bodies.iter().any(|body| body.contains(&apart)));
    let main = "
fn main() {
    let mut x = 1u32;
    let mut next = |n: usize| {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (x >> 16) as usize % n
    };
    let text: Vec<u8> = (0..5000).map(|_| if next(5) > 0 { 48 + next(10) as u8 } else { 44 }).collect();
    let any: Vec<u8> = (0..5000).map(|_| next(256) as u8).collect();
    for text in [&text, &any] {
        for len in (0..700).chain(1000..1100).chain([2048, 2079, 4096, 4900]) {
            let part = &text[len % 64..][..len];
            let (mut want, mut field) = (0usize, 0usize);
            for b in part {
                if *b >= 48 {
                    field = field.wrapping_mul(10).wrapping_add(usize::from(*b) - 48);
                } else {
                    want = want.wrapping_add(field);
                    field = 0;
                }
            }
            want = want.wrapping_add(field);
            for (k, way) in WAYS.iter().enumerate() {
                let got = way(part);
                if got != want { println!(\"way {k}, {len} long: {got}, not {want}\"); }
            }
        }
    }
}
";
    both(
        "avx2-parse",
        &program(head, &bodies, "fn(&[u8]) -> usize", main),
    );
}

#[test]
fn a_function_that_gains_nothing_from_it_is_refused() {
    let defs = "def one (a : f64) (b : f64) : f64 := a * b
def four (a : Vec f64 4) : f64 := a[1]
def any (a : Vec f64 n) : f64 := if a.len > 1 then a[1] else 0.0
";
    let module = module(defs, "a.ruchy").expect("a program");
    let refused = |def: &str, head: &str| {
        let func = definition(&module, def).expect("the definition");
        avx2::refused(func, &found(head).1)
    };
    let said = refused("one", "fn count(a: f64, b: f64) -> f64").expect_err("no slice");
    assert!(said.contains("takes a slice"), "{said}");
    let said = refused("four", "fn count(a: &[f64]) -> f64").expect_err("one length");
    assert!(said.contains("a slice of any length"), "{said}");
    let own = "#[target_feature(enable = \"avx2\")]\nfn count(a: &[f64]) -> f64";
    let said = refused("any", own).expect_err("compiled for it already");
    assert!(said.contains("`#[target_feature]`"), "{said}");
    match refused("any", "fn count(a: &[f64]) -> f64") {
        Ok(()) => assert!(has()),
        Err(said) => assert!(!has() && said.contains("has no AVX2"), "{said}"),
    }
}

/// The length that decides is that of a slice which can have any, and a
/// function of the file that the body calls is not hidden by one in it.
#[test]
fn the_length_and_the_names_are_those_of_the_file() {
    let def = "def f (w : Vec f64 4) (xs : Vec f64 n) : f64 := if xs.len > 4 then w[0] else 0.0";
    let module = module(def, "a.ruchy").expect("a program");
    let func = definition(&module, "f").expect("the definition");
    let (_, found) = found("fn count(w: &[f64], ys: &[f64]) -> f64");
    let body = avx2::body("safe_(w[0])\n", "wide(safe(w[0]))\n", 40, func, &found);
    assert!(body.contains("if ys.len() >= 40 &&"), "{body}");
    assert!(
        body.contains("fn safe__(") && body.contains("fn wide_("),
        "{body}"
    );
}

/// `--check` writes the body again from its mark, on every processor, and
/// sees what was changed by hand.
#[test]
fn a_mark_says_how_to_write_the_body_again() {
    let folder = std::env::temp_dir().join(format!("ruchy-avx2-mark-{}", std::process::id()));
    let folder = measure::Folder(folder);
    let _ = std::fs::remove_dir_all(&folder.0);
    std::fs::create_dir(&folder.0).expect("a folder");
    let at = |name: &str| folder.0.join(name).display().to_string();
    let program = "def grown (xs : Vec f64 n) : f64 :=
  let mut s := fill 4 0.0
  let mut at := 0
  while at + 4 <= xs.len do
    for k in 0..4 do
      s[k] := s[k] + xs[at + k] * 0.5
    at := at + 4
  s[0] + s[1] + s[2] + exp_f64 s[3]
";
    std::fs::write(at("a.ruchy"), program).expect("write");
    let src =
        "fn my_exp(x: f64) -> f64 {\n    x.exp()\n}\nfn count(xs: &[f64]) -> f64 {\n    0.0\n}\n";
    let found = source::find(src, "count").expect("the function");
    let module = module(program, "a.ruchy").expect("a program");
    let func = definition(&module, "grown").expect("the definition");
    let args = Args {
        def: at("a.ruchy:grown"),
        target: at("a.rs:count"),
        have: "exp_f64=my_exp".into(),
        edition: "2021".into(),
        new_order: true,
        ..Args::default()
    };
    let ways = ways(func, &found, src, &args).expect("bodies");
    let wides = wides(func, &found, &ways, &args).expect("bodies");
    let bench = Bench {
        name: "count",
        func,
        found: &found,
        src,
        args: &args,
        numbers: Vec::new(),
        whole: Vec::new(),
        turning: Vec::new(),
        spec: String::new(),
        usual: None,
    };
    let last = wides.last().expect("a body");
    assert_ne!(last.body, ways[0].body);
    let way = bench.with_avx2(last, &ways[0], 256).expect("a body");
    let mark = format!(
        "{MARK}a.ruchy:grown avx2 safe=as-written wide={} from=256 use=exp_f64=my_exp new-order\n",
        last.style
    );
    assert!(way.file.contains(&mark), "{}", way.file);
    assert_eq!(way.file.matches("unsafe").count(), 1, "{}", way.file);
    let look = Args {
        target: at("a.rs"),
        ..Args::default()
    };
    let checked = |file: &str| {
        std::fs::write(at("a.rs"), file).expect("write");
        check(&look)
    };
    checked(&way.file).expect("as written");
    for (from, to, want) in [
        (".len() >= 256", ".len() >= 25", "the body is not what"),
        (" from=256", " from=255", "the body is not what"),
        (" from=256", "", "names no style for AVX2, or no length"),
        (
            " from=256",
            " from=x",
            "names no style for AVX2, or no length",
        ),
        (" wide=", " wise=", "names no style for AVX2, or no length"),
        (" wide=", " wide=other-", "no style `other-"),
        (" safe=as-written", "", "no style ``"),
    ] {
        let edited = way.file.replacen(from, to, 1);
        assert_ne!(edited, way.file, "{from}");
        let said = checked(&edited).expect_err(to);
        assert!(said.contains(want), "{from} {to}: {said}");
    }
}

/// One that would be kept goes before one that gains more in all.
#[test]
fn the_best_body_for_avx2_is_taken() {
    let judged = |ratios: [f64; 2]| Judged {
        verdict: Verdict::Faster,
        speeds: ratios
            .iter()
            .flat_map(|ratio| {
                [measure::Speed {
                    ratio: *ratio,
                    ..measure::Speed::default()
                }; 2]
            })
            .collect(),
        band: vec![1.02; 4],
    };
    let safe = judged([2.0, 2.0]);
    let best = |wides: &[[f64; 2]]| {
        let mut all = vec![safe.clone()];
        all.extend(wides.iter().map(|w| judged(*w)));
        best_wide(&[64, 1024], &all, 1)
    };
    assert_eq!(best(&[[2.0, 2.1], [2.0, 3.0], [2.0, 2.9]]), 1);
    // Slower for the longest, so it would not be kept.
    assert_eq!(best(&[[9.0, 1.0], [1.0, 2.5]]), 1);
    assert_eq!(best(&[[1.0, 1.0], [1.5, 1.0]]), 1);
}

#[test]
fn a_crate_without_std_is_refused() {
    let folder = std::env::temp_dir().join(format!("ruchy-avx2-std-{}", std::process::id()));
    let folder = measure::Folder(folder);
    let _ = std::fs::remove_dir_all(&folder.0);
    std::fs::create_dir(&folder.0).expect("a folder");
    let at = |name: &str| folder.0.join(name).display().to_string();
    std::fs::write(at("a.ruchy"), PARSE).expect("write");
    let src = "#![no_std]\nfn sum(xs: &[u8]) -> u64 {\n    0\n}\n";
    std::fs::write(at("a.rs"), src).expect("write");
    let args = Args {
        def: at("a.ruchy:parse"),
        target: at("a.rs:sum"),
        edition: "2021".into(),
        avx2: true,
        lengths: vec![64],
        ..Args::default()
    };
    assert_eq!(replace(&args).expect_err("no std"), NO_STD);
    assert!(command(&args)
        .expect("a command")
        .contains(" --avx2 --lengths 64 "));
}

/// The part for AVX2 is not reached by slices as short as those of the
/// other inputs, so the lengths of the timings are among them.
#[test]
fn the_part_for_avx2_is_compared() {
    let mut args = Args {
        avx2: true,
        lengths: vec![16_384, 1000, 256],
        ..Args::default()
    };
    let all = [255, 256, 257, 515, 999, 1000, 1001, 2003];
    assert_eq!(turning(&[], &args), all);
    assert_eq!(turning(&[8.0], &args)[4..], all);
    // The shortest is there however many there are.
    args.lengths = (0..20).map(|k| 4000 - 100 * k).collect();
    assert!(turning(&[], &args).contains(&2100));
    args.avx2 = false;
    assert_eq!(turning(&[8.0], &args), [7, 8, 9, 19]);
}

/// A body for AVX2 that is much faster is kept, and one that is wrong is an
/// error, also for a slice shorter than all that are timed.
#[test]
fn a_body_for_avx2_is_timed_and_compared() {
    if !has() {
        return;
    }
    let here = env!("CARGO_MANIFEST_DIR");
    let args = Args {
        def: format!("{here}/lean/asm/parse.ruchy:f"),
        target: format!("{here}/src/lib.rs:count"),
        edition: "2021".into(),
        avx2: true,
        lengths: vec![8192],
        ..Args::default()
    };
    let program = "def added (xs : Vec Nat n) : Nat :=
  let mut s := 0
  for i in 0..xs.len do
    s := s + xs[i]
  s
";
    // Each is several times as fast as the one before it, so that what else
    // the machine does decides nothing.
    let sum = |passes: u32| {
        format!(
            "let mut s = 0;
for x in xs {{
let mut v = u64::from(*x);
for _ in 0..{passes} {{
v = std::hint::black_box(v);
}}
s += v;
}}
s
"
        )
    };
    let (slowest, slow) = (sum(12), sum(1));
    let fast = "xs.iter().map(|x| u64::from(*x)).sum()\n";
    let src = format!("fn count(xs: &[u8]) -> u64 {{\n{slowest}}}\n");
    let found = source::find(&src, "count").expect("the function");
    let module = module(program, "a.ruchy").expect("a program");
    let func = definition(&module, "added").expect("the definition");
    let turning = turning(&[], &args);
    let spec = asked(&module, func, &found, &[], &turning, None).expect("cases");
    let bench = Bench {
        name: "count",
        func,
        found: &found,
        src: &src,
        args: &args,
        numbers: Vec::new(),
        whole: Vec::new(),
        turning,
        spec,
        usual: None,
    };
    let decided = |body: &str| {
        let way = Way::new("chunks", String::new(), slow.clone(), &found, &src, &args);
        let mut ways = vec![way.expect("a body")];
        let wide = avx2::Wide {
            style: "lanes",
            body: body.into(),
        };
        let decided = bench.avx2(vec![wide], &mut ways);
        decided.map(|d| (d.best, d.said, ways.pop().expect("a body").file))
    };
    let (best, said, file) = decided(fast).expect("the same");
    assert_eq!(best, Some(1), "{said}");
    assert!(said.contains("  kept from 8192 long on"), "{said}");
    assert!(
        file.contains(" avx2 safe=chunks wide=lanes from=8192\n"),
        "{file}"
    );
    let (best, said, _) = decided(&slowest).expect("the same");
    assert_eq!(best, Some(0), "{said}");
    assert!(said.contains("  not kept: "), "{said}");
    let wrong = format!("if xs.len() == 3 {{\nreturn 1;\n}}\n{fast}");
    let said = decided(&wrong).expect_err("another result");
    assert!(said.contains("not the same function"), "{said}");
}

/// A gain that is sure but smaller than the help says is not enough for a
/// body with `unsafe`.
#[test]
fn a_small_gain_is_not_worth_an_unsafe() {
    let at = |ratio: f64| {
        let one = measure::Speed {
            ratio,
            ..measure::Speed::default()
        };
        vec![vec![one; 2]; 5]
    };
    let least = |ratio| judge_by(machine::WIN, &at(1.0), &at(ratio)).verdict;
    assert_ne!(least(1.14), Verdict::Faster);
    assert_eq!(least(1.16), Verdict::Faster);
    assert_eq!(judge(&at(1.0), &at(1.14)).verdict, Verdict::Faster);
}
