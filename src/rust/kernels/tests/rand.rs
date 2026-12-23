//! The generators.

use super::*;

fn words(x: &impl Words) -> Vec<u64> {
    let mut out = Vec::new();
    x.words(&mut out);
    out
}

/// What the interpreter's `prim` gives, which is no `Result`.
fn wanted(prim: Prim, key: &[u64], counter: &[u64]) -> Value {
    match crate::rand::call(prim, &[nats(key), nats(counter)]) {
        Some(Ok(v)) => v,
        _ => panic!("prim {} {key:?} {counter:?}", prim as usize),
    }
}

#[test]
fn generators() {
    let (mut gen, mut refused) = (Gen(21), 0);
    for round in 0..4_000 {
        // Now and then a word that philox has no room for.
        let word = |gen: &mut Gen| match round {
            0 => 0,
            1 => u64::from(u32::MAX),
            _ => gen.next() >> if gen.one_in(20) { 0 } else { 32 },
        };
        let key: Vec<u64> = (0..2).map(|_| word(&mut gen)).collect();
        let counter: Vec<u64> = (0..4).map(|_| word(&mut gen)).collect();
        let Value::Variant(some, of) = wanted(Prim::Philox, &key, &counter) else {
            panic!("philox gives no Option");
        };
        let given = philox4x32_10(&key, &counter).expect("words enough");
        assert_eq!(given.is_some(), some == 1, "{key:?} {counter:?}");
        match given {
            Some(given) => assert_eq!(
                words(&given),
                words(&of.as_slice()[0]),
                "{key:?} {counter:?}"
            ),
            None => refused += 1,
        }
        let mut key: Vec<u64> = (0..4).map(|_| gen.next()).collect();
        let mut counter: Vec<u64> = (0..4).map(|_| gen.next()).collect();
        if round < 2 {
            let all = [0, u64::MAX][round];
            key.fill(all);
            counter.fill(all);
        }
        let given = threefry4x64_20(&key, &counter).expect("words enough");
        assert_eq!(
            words(&given),
            words(&wanted(Prim::Threefry, &key, &counter))
        );
        let given = threefry4x64_20_f64(&key, &counter).expect("words enough");
        assert_eq!(
            words(&given),
            words(&wanted(Prim::ThreefryF64, &key, &counter))
        );
    }
    assert!((500..2_000).contains(&refused), "{refused}");
}
