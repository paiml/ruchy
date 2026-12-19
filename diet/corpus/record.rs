struct Pt {
    x: i64,
    y: i64,
}

fn step(p: Pt) -> Pt {
    Pt { x: p.y + 1, y: p.x }
}

fn main() {
    let mut p = Pt { x: 0, y: 0 };
    for _ in 0..std::hint::black_box(1_000_000) {
        p = step(p);
    }
    println!("{}", p.x + p.y);
}
