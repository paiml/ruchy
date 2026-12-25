//! The tensors.

use super::*;

/// The error of a tensor has no field.
fn plain<T>(given: Result<Result<T, u32>, Fault>) -> Given<T> {
    given.map(|r| r.map_err(|e| (e, 0)))
}

/// The lengths of up to three axes, and as many elements as they have. Now
/// and then the two do not agree.
fn tensor(gen: &mut Gen, rank: usize) -> (Vec<u64>, Vec<f32>) {
    let shape: Vec<u64> = (0..rank).map(|_| gen.below(9).div_ceil(2)).collect();
    filled(gen, shape)
}

fn filled(gen: &mut Gen, mut shape: Vec<u64>) -> (Vec<u64>, Vec<f32>) {
    let data = gen.floats(shape.iter().product::<u64>() as usize);
    if let (true, Some(n)) = (gen.one_in(4), shape.last_mut()) {
        *n = gen.near(*n);
    }
    (shape, data)
}

#[test]
fn shapes() {
    let (mut gen, mut seen) = (Gen(31), [(); 3].map(|()| Seen::default()));
    for _ in 0..4_000 {
        let rank = gen.below(4) as usize;
        let (shape, data) = tensor(&mut gen, rank);
        let args = [nats(&shape), f32s(&data)];
        seen[0].add(same(Prim::Tensor, &args, plain(tensor_f32(&shape, &data))));
        let mut new = shape.clone();
        new.rotate_left(rank.min(1));
        match gen.below(4) {
            0 => new = tensor(&mut gen, rank).0,
            1 => new.push(1),
            2 => new = vec![data.len() as u64],
            _ => {}
        }
        let [shape_, data_] = args;
        let args = [shape_, data_, nats(&new)];
        let given = plain(reshape_f32(&shape, &data, &new));
        seen[1].add(same(Prim::Reshape, &args, given));
        let n = gen.below(6);
        let (shape, data) = match gen.one_in(8) {
            true => (shape, data),
            false => filled(&mut gen, vec![n, n]),
        };
        let args = [nats(&shape), f32s(&data)];
        seen[2].add(same(Prim::Trace, &args, plain(trace_f32(&shape, &data))));
    }
    seen[0].all("tensor", &[0]);
    seen[1].all("reshape", &[0, 1]);
    seen[2].all("trace", &[0, 2]);
}

/// The products with a rule of their own, each with shapes that mostly fit.
#[test]
fn products() {
    type Product = fn(&[u64], &[f32], &[u64], &[f32]) -> Result<Result<Tensor, u32>, Fault>;
    let kinds: [(&str, Prim, Product, &[u32]); 3] = [
        ("matmul", Prim::Matmul, matmul_f32, &[0, 2, 3]),
        (
            "batch_matmul",
            Prim::BatchMatmul,
            batch_matmul_f32,
            &[0, 2, 3],
        ),
        ("outer", Prim::Outer, outer_f32, &[0, 2]),
    ];
    let mut gen = Gen(32);
    for (what, prim, product, errors) in kinds {
        let mut seen = Seen::default();
        for _ in 0..3_000 {
            let [b, i, j, k] = [(); 4].map(|()| gen.below(12).div_ceil(2));
            let other = if gen.one_in(12) { j + 1 } else { j };
            let (sa, sb) = match what {
                "matmul" => (vec![i, j], vec![other, k]),
                "batch_matmul" => (vec![b, i, j], vec![b, other, k]),
                _ => (vec![i], vec![k]),
            };
            let (mut sa, a) = filled(&mut gen, sa);
            let (sb, b) = filled(&mut gen, sb);
            if gen.one_in(12) {
                sa.push(1);
            }
            let args = [nats(&sa), f32s(&a), nats(&sb), f32s(&b)];
            seen.add(same(prim, &args, plain(product(&sa, &a, &sb, &b))));
        }
        seen.all(what, errors);
    }
}

/// A rule over the letters `a` to `d` that mostly makes sense.
fn rule(gen: &mut Gen) -> [String; 3] {
    let mut word = |most: u64| -> String {
        let len = gen.below(most + 1);
        (0..len)
            .map(|_| char::from(b'a' + gen.below(4) as u8))
            .collect()
    };
    let (a, mut b) = (word(3), word(2));
    let mut out = String::new();
    for l in a.chars().chain(b.clone().chars()).collect::<Vec<_>>() {
        let one_sided = !(a.contains(l) && b.contains(l));
        // A label of one input alone has to be in the result, and mostly is.
        if !out.contains(l) && (one_sided || gen.one_in(2)) && !gen.one_in(30) {
            out.insert(gen.below(out.len() as u64 + 1) as usize, l);
        }
    }
    match gen.below(40) {
        0 => out.push('a'),
        1 => out.push('z'),
        2 => b.push('B'),
        3 => out.push(' '),
        4 => b.push('é'),
        _ => {}
    }
    [a, b, out]
}

#[test]
fn einsum() {
    let (mut gen, mut seen) = (Gen(33), Seen::default());
    for _ in 0..12_000 {
        let [la, lb, lo] = rule(&mut gen);
        let sizes: Vec<u64> = (0..128).map(|_| gen.below(9).div_ceil(2)).collect();
        let mut shape = |labels: &str| -> Vec<u64> {
            let wrong = gen.one_in(12);
            let mut shape: Vec<u64> = labels
                .bytes()
                .map(|l| sizes[usize::from(l & 127)] + u64::from(wrong && gen.one_in(2)))
                .collect();
            if gen.one_in(20) {
                shape.push(1);
            }
            shape
        };
        let (sa, sb) = (shape(&la), shape(&lb));
        let ((sa, a), (sb, b)) = (filled(&mut gen, sa), filled(&mut gen, sb));
        let spec = match gen.below(60) {
            0 => format!("{la},{lb}"),
            1 => format!("{la}->{lo}"),
            2 => format!("{la},{lb},{lb}->{lo}"),
            3 => format!("{la},{lb}->{lo}->{lo}"),
            _ => format!("{la},{lb}->{lo}"),
        };
        let args = [
            Value::Str(spec.as_str().into()),
            nats(&sa),
            f32s(&a),
            nats(&sb),
            f32s(&b),
        ];
        seen.add(same(
            Prim::Einsum,
            &args,
            plain(einsum_f32(&spec, &sa, &a, &sb, &b)),
        ));
    }
    seen.all("einsum", &[0, 2, 3]);
}

/// No elements at all, but a result, or a sum, past any memory.
#[test]
fn too_large() {
    let far = (1u64 << 32) - 1;
    for (spec, sa, sb) in [
        ("ai,ib->ab", vec![far, 0], vec![0, far]),
        ("abi,ic->abc", vec![far, far, 0], vec![0, far]),
        ("abi,abi->i", vec![far, far, 0], vec![far, far, 0]),
        ("abc,abc->", vec![far, far, 0], vec![far, far, 0]),
        ("aab,b->ab", vec![far, far, 0], vec![0]),
        ("ab,ab->a", vec![0, far], vec![0, far]),
    ] {
        let args = [
            Value::Str(spec.into()),
            nats(&sa),
            f32s(&[]),
            nats(&sb),
            f32s(&[]),
        ];
        let given = plain(einsum_f32(spec, &sa, &[], &sb, &[]));
        let memory = spec.starts_with("ai") || spec.starts_with("abi,ic");
        let outcome = same(Prim::Einsum, &args, given);
        assert_eq!(outcome, memory.then_some(u32::MAX), "{spec}");
    }
}
