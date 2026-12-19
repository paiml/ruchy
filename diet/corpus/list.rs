struct Node {
    x: i64,
    rest: L,
}

/// `None` is `Nil`.
struct L(Option<Box<Node>>);

fn build(n: i64) -> L {
    let mut l = L(None);
    for k in 1..=n {
        l = L(Some(Box::new(Node { x: k, rest: l })));
    }
    l
}

fn total_of(mut l: &L) -> i64 {
    let mut acc = 0;
    while let Some(node) = &l.0 {
        acc += node.x;
        l = &node.rest;
    }
    acc
}

// A list this long cannot be dropped by the derived drop, which
// recurses once for each element.
impl Drop for L {
    fn drop(&mut self) {
        let mut next = self.0.take();
        while let Some(mut node) = next {
            next = node.rest.0.take();
        }
    }
}

fn main() {
    let mut acc: i64 = 0;
    for _ in 0..100 {
        acc += total_of(&build(10_000));
    }
    println!("{acc}");
}
