//! The GPU kernels of `bench/kernels` in a simulator, beside the interpreter.

use super::simulate::{kernel, Arg};
use super::*;

#[path = "../../bench/kernels/fold.rs"]
mod fold;

const CASES: &str = include_str!("../../bench/kernels/cases.ptx");
const DOT: &str = include_str!("../../bench/kernels/dot.ptx");

fn module(file: &str) -> Module {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    crate::stack::deep(|| compile(&file)).expect("definitions")
}

fn values(args: &[Arg]) -> Vec<Value> {
    let one = |arg: &Arg| match arg {
        Arg::Floats(all) => Value::agg(all.iter().map(|x| Value::F32(*x)).collect()),
        Arg::Whole(n) => Value::Nat(u64::from(*n)),
        Arg::Float(x) => Value::F32(*x),
    };
    args.iter().map(one).collect()
}

/// The interpreter's result, or `None` for a fault.
fn spec(ready: &crate::vm::Ready, name: &str, args: &[Arg]) -> Option<f32> {
    match ready.call(name, values(args), &|_| Ok(())) {
        Ok(Value::F32(x)) => Some(x),
        Ok(_) => panic!("{name} gives an f32"),
        Err(_) => None,
    }
}

fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
}

fn float(state: &mut u64) -> f32 {
    let odd = [
        0.0,
        -0.0,
        1.0e-45,
        -1.0e-40,
        f32::MAX,
        f32::INFINITY,
        f32::NAN,
    ];
    match next(state) % 40 {
        k @ 0..7 => odd[k as usize],
        _ => (next(state) % 2001) as f32 / 64.0 - 15.0,
    }
}

#[test]
fn a_kernel_gives_what_the_interpreter_gives_or_sets_the_flag() {
    let module = module("bench/kernels/cases.ruchy");
    let ready = crate::vm::Ready::new(&module, crate::vm::Engine::Interpreter).expect("ready");
    let names = "whole divide floats largest summed matched needs rows nested";
    let mut state = 0x9e37;
    for name in names.split(' ') {
        let func = definition(&module, name).expect(name);
        let kernel = kernel(CASES, name);
        let (mut good, mut faults) = (0, 0);
        for turn in 0..3000 {
            // Every third turn has numbers near the end of 32 bits.
            let wide = turn % 3 == 0;
            let len = next(&mut state) as usize % 12;
            let lists: Vec<Vec<f32>> = (0..func.params.len())
                .map(|_| {
                    let short = usize::from(next(&mut state).is_multiple_of(4));
                    let len = len.saturating_sub(short);
                    (0..len).map(|_| float(&mut state)).collect()
                })
                .collect();
            let mut whole = || match (next(&mut state) % 3, wide) {
                (0, true) => u32::MAX - next(&mut state) as u32 % 4,
                (1, true) => 1 << (next(&mut state) % 32),
                _ => next(&mut state) as u32 % 13,
            };
            let mut numbers: Vec<u32> = func.params.iter().map(|_| whole()).collect();
            if name == "nested" && numbers[2] == 0 {
                // Billions of rows without an element end no test.
                numbers[1] %= 13;
            }
            let args = func.params.iter().zip(lists.iter().zip(&numbers));
            let mut args: Vec<Arg> = args
                .map(|(reg, (list, number))| match &func.regs[*reg as usize] {
                    Ty::Vec(..) => Arg::Floats(list),
                    Ty::F32 => Arg::Float(float(&mut state)),
                    _ => Arg::Whole(*number),
                })
                .collect();
            let Some(Arg::Whole(i)) = args.pop() else {
                panic!("{name}: the last parameter");
            };
            // No output has an element `u32::MAX`.
            let i = i.min(u32::MAX - 1);
            let ours = kernel.run(&args, [i].into_iter())[0];
            args.push(Arg::Whole(i));
            let want = spec(&ready, name, &args);
            match (ours, want) {
                (Some(x), Some(y)) if same(x, y) => good += 1,
                (None, None) => faults += 1,
                // A number did not fit in 32 bits.
                (None, Some(_)) if wide => {}
                (ours, want) => panic!("{name} {numbers:?} {lists:?} {i}: {ours:?}, not {want:?}"),
            }
        }
        assert!(good > 300, "{name}: {good} results");
        // These read nothing outside a slice.
        let enough = if ["largest", "summed"].contains(&name) {
            faults == 0
        } else {
            faults > 50
        };
        assert!(enough, "{name}: {faults} faults");
    }
}

/// The dot product by the two kernels and what the CPU does after them.
fn by_kernels(a: &[f32], b: &[f32]) -> f32 {
    let whole = a.len() / 32 * 32;
    let (blocks, groups) = fold::parts(a.len());
    let all = |kernel, args: &[Arg], n: usize| -> Vec<f32> {
        let out = super::simulate::kernel(DOT, kernel).run(args, 0..n as u32);
        out.into_iter().map(|x| x.expect("no fault")).collect()
    };
    let args = [Arg::Floats(a), Arg::Floats(b), Arg::Whole(whole as u32)];
    let sums = all("dot_lane", &args, blocks * 32);
    let args = [Arg::Floats(&sums), Arg::Whole(blocks as u32)];
    let groups = all("dot_group", &args, groups * 32);
    let bits = |all: &[f32]| all.iter().map(|x| x.to_bits()).collect::<Vec<u32>>();
    assert_eq!(bits(&groups), bits(&fold::groups(&sums)));
    fold::finish(a, b, &groups)
}

#[test]
fn the_dot_product_of_the_kernels_is_that_of_the_definition() {
    let module = module("bench/kernels/dot.ruchy");
    let ready = crate::vm::Ready::new(&module, crate::vm::Engine::Interpreter).expect("ready");
    let mut state = 77;
    let around = [0, 32, 64, 4096, 8192, 4096 + 262_144, 8192 + 262_144];
    let near = around
        .iter()
        .flat_map(|n: &usize| [n.saturating_sub(1), *n, n + 45]);
    for len in near {
        // Numbers of many sizes, some too small for a full mantissa.
        let mut list = || -> Vec<f32> {
            let one = |_| {
                let (x, power) = (next(&mut state) as i32 as f32, next(&mut state) % 60);
                if len % 3 == 0 {
                    x * 2f32.powi(-31)
                } else {
                    x * 2f32.powi(power as i32 - 110)
                }
            };
            (0..len).map(one).collect()
        };
        let (a, b) = (list(), list());
        let args = [Arg::Floats(&a), Arg::Floats(&b)];
        let want = spec(&ready, "dot", &args).expect("no fault");
        let ours = by_kernels(&a, &b);
        assert_eq!(ours.to_bits(), want.to_bits(), "{len}: {ours:e} {want:e}");
    }
}

#[test]
fn what_a_kernel_cannot_do_is_named() {
    for (def, want) in [
        ("def f (i : Nat) : f64 := 1.0", "a kernel gives an `f32`"),
        ("def f (x : f32) : f32 := x", "the last parameter"),
        (
            "def f (a : Vec f64 n) (i : Nat) : f32 := f64_to_f32 a[i]",
            "a parameter of type",
        ),
        (
            "def f (i : Nat) : f32 := f64_to_f32 (exp_f64 1.0)",
            "`exp_f64` cannot",
        ),
        // A `Nat` has 32 bits there, so 2^64 is out of reach.
        (
            "def f (a : Vec f32 n) (i : Nat) : f32 := a[wrapping_add i 1]",
            "`wrapping_add` cannot",
        ),
        (
            "def f (i : Nat) : f32 := if i < 5000000000 then f64_to_f32 1.0 else f64_to_f32 2.0",
            "over 32 bits",
        ),
        (
            "def f (x : f32) (i : Nat) : f32 := if x != x then x else x",
            "`Ne` on `f32`",
        ),
        (
            "def g (x : f32) : f32 := x\ndef f (x : f32) (i : Nat) : f32 := g x",
            "a call of a function",
        ),
        (
            "def f (i : Nat) : f32 :=\n  let v := fill 3 (f64_to_f32 1.0)\n  v[i]",
            "`fill`",
        ),
        (
            "def f (x : f32) (i : Nat) : f32 ensures i == i := x",
            "`ensures`",
        ),
    ] {
        let dir = std::env::temp_dir().join(format!("ruchy-ptx-no-{}", std::process::id()));
        std::fs::write(&dir, format!("{def}\ndef main : Nat := 1\n")).expect("write");
        let module = crate::stack::deep(|| compile(&dir));
        std::fs::remove_file(&dir).expect("remove");
        let module = module.expect(def);
        let said = ptx::body(definition(&module, "f").expect(def)).expect_err(def);
        assert!(said.contains(want), "{def}: {said}");
    }
}

#[test]
fn one_check_stands_before_the_loop_of_the_dot_product() {
    let part = |from: &str, to: &str| {
        let text = &DOT[DOT.find(from).expect(from)..];
        &text[..text.find(to).expect(to)]
    };
    // The way out and the way back, and eight turns of two reads.
    let wide = part("wide2:", "loop2:");
    assert_eq!(wide.matches("bra").count(), 2, "{wide}");
    assert_eq!(wide.matches("ld.global").count(), 16, "{wide}");
    let rest = part("loop2:", "end2:");
    assert_eq!(rest.matches("bra").count(), 2, "{rest}");
}
