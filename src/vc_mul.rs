//! What the walk states of a product of two unknowns.
//!
//! `omega` proves statements that are linear in their unknowns and takes
//! any other product as one more unknown. So a product gets a name, and
//! what is known of it is stated beside the name: its sign, and how it
//! lies to each product found before it that has a factor in common. That
//! is what an index `r * d + i` into `m * d` elements needs.
//!
//! Each such fact holds of any two numbers of the type, and is one of the
//! theorems of `lean/prelude_proofs.lean`: `product_sign`,
//! `square_at_least_root`, `product_at_least_factor`, `product_next_row`
//! and, for an `Int`, `rect_mul_step`, and `product_apart`. That the text
//! written here says what they say is checked by no proof, only by tests.
//!
//! Most of the facts say "or", and `omega` then tries both sides, so that
//! every one that does not help can double its work. Hence two products
//! are compared only where the facts may put the other factor of one
//! below that of the other: `r` below `m` by the loop over `r`, but not
//! `i` below `r`. A condition that comes after the products can be what
//! does so (`given`). Which are compared changes what can be proven, and
//! never whether what is stated is so.

use super::*;

/// Stands for "a literal" in the order of a statement.
const LITERAL: u32 = u32::MAX;

/// Whether a number of the first unknowns may be below one of the second.
type May<'a> = &'a dyn Fn(&BTreeSet<u32>, &BTreeSet<u32>) -> bool;

/// `x * y` under its name; `natural` where both are 0 or more.
#[derive(Clone)]
pub(super) struct Product {
    x: Term,
    y: Term,
    name: Term,
    natural: bool,
}

impl Product {
    fn is(&self, x: &Term, y: &Term) -> bool {
        let own = (&self.x.text, &self.y.text);
        own == (&x.text, &y.text) || own == (&y.text, &x.text)
    }

    /// A factor it has in common with `x * y`, the other factor of that,
    /// and its own other factor.
    fn shares<'a>(&'a self, x: &'a Term, y: &'a Term) -> Option<[&'a Term; 3]> {
        let (p, q) = (&self.x, &self.y);
        [(x, p, y, q), (x, q, y, p), (y, p, x, q), (y, q, x, p)]
            .into_iter()
            .find(|(one, other, ..)| one.text == other.text)
            .map(|(c, _, a, b)| [c, a, b])
    }

    /// It is no less than one factor where the other is not 0.
    fn above(&self, may: May) -> Vec<Prop> {
        let (x, y) = (&self.x, &self.y);
        if !self.natural || x.text == y.text {
            return Vec::new();
        }
        let above_zero = |a: &Term| may(&BTreeSet::from([LITERAL]), &a.vars);
        let either = [(x, y), (y, x)].into_iter();
        let told = either.filter(|(a, _)| above_zero(a));
        told.map(|(a, b)| both(&rel(a, "<=", &lit(0)), r"\/", &rel(b, "<=", &self.name)))
            .collect()
    }

    /// How it lies to `p`, by the order of the factors not in common.
    fn beside(&self, p: &Product, may: May) -> Vec<Prop> {
        let Some([c, a, b]) = p.shares(&self.x, &self.y) else {
            return Vec::new();
        };
        // Tied by an equation.
        if apart(a, b).is_some() {
            return Vec::new();
        }
        let natural = self.natural || p.natural;
        let ways = [(a, b, &self.name, &p.name), (b, a, &p.name, &self.name)].into_iter();
        let told = ways.filter(|(a, b, ..)| may(&a.vars, &b.vars));
        told.map(|(a, b, ac, bc)| step(a, b, c, ac, bc, natural))
            .collect()
    }
}

/// The order `a <word> b` tells of: `(p, q)` where `p` may be no more than
/// `q`. A literal is in it where the statement, or its opposite, may say
/// that an unknown is above zero.
pub(super) fn order(a: &Term, word: &str, b: &Term) -> BTreeSet<(u32, u32)> {
    let ends = |t: &Term, least: i128| match t.lit {
        Some(n) if n >= least => BTreeSet::from([LITERAL]),
        _ => t.vars.clone(),
    };
    let pairs = |a: &BTreeSet<u32>, b: &BTreeSet<u32>| -> BTreeSet<(u32, u32)> {
        a.iter()
            .flat_map(|p| b.iter().map(move |q| (*p, *q)))
            .collect()
    };
    match word {
        "<" => pairs(&ends(a, 0), &ends(b, 1)),
        "<=" => pairs(&ends(a, 1), &ends(b, 0)),
        "=" => {
            let mut all = pairs(&ends(a, 1), &ends(b, 0));
            all.extend(pairs(&ends(b, 1), &ends(a, 0)));
            all
        }
        _ => BTreeSet::new(),
    }
}

/// The unknowns that may be no less than one of `from`, from one to the
/// next by `order`, or no more than one where `down`.
fn reached(order: &BTreeSet<(u32, u32)>, from: &BTreeSet<u32>, down: bool) -> BTreeSet<u32> {
    let along = |(p, q): &(u32, u32)| if down { (*q, *p) } else { (*p, *q) };
    let mut all = from.clone();
    loop {
        let steps = order.iter().map(along);
        let new = steps.filter(|(at, next)| all.contains(at) && !all.contains(next));
        let new: Vec<u32> = new.map(|(_, next)| next).collect();
        if new.is_empty() {
            return all;
        }
        all.extend(new);
    }
}

/// `a <word> b`, as in `a + b`.
pub(super) fn made(a: &Term, word: &str, b: &Term) -> Term {
    Term {
        text: format!("({} {word} {})", a.text, b.text),
        lit: None,
        vars: join(&a.vars, &b.vars),
    }
}

/// `n` where `a` is `b + n`, as `r + 1` is `r + 1`.
fn apart(a: &Term, b: &Term) -> Option<i128> {
    let split = |t: &Term| match split_const_offset(t) {
        Some((base, n)) => (base.to_string(), n),
        None => (t.text.clone(), 0),
    };
    let ((p, n), (q, m)) = (split(a), split(b));
    (p == q).then(|| n.checked_sub(m)).flatten()
}

/// Where `a` is below `b`, `ac = a * c` is at least `c` below `bc = b * c`.
fn step(a: &Term, b: &Term, c: &Term, ac: &Term, bc: &Term, natural: bool) -> Prop {
    let zero = lit(0);
    let next = rel(&made(ac, "+", c), "<=", bc);
    if natural {
        return Prop {
            order: next.order.clone(),
            ..both(&rel(b, "<=", a), r"\/", &next)
        };
    }
    let when = both(
        &rel(&zero, "<=", a),
        r"/\",
        &both(&rel(a, "<", b), r"/\", &rel(&zero, "<=", c)),
    );
    let then = both(&rel(&zero, "<=", ac), r"/\", &next);
    Prop {
        order: next.order,
        ..both(&not(&when), r"\/", &then)
    }
}

impl Walk<'_> {
    /// A name for `result`, the product of the unknowns `x` and `y`, and
    /// what is known of it. `natural` where both are `Nat`.
    pub(super) fn product(&mut self, x: &Term, y: &Term, result: &Term, natural: bool) -> Term {
        if let Some(found) = self.products.iter().find(|p| p.is(x, y)) {
            return found.name.clone();
        }
        // `(r + 1) * d` is `r * d + d`, and needs no unknown of its own.
        let tie = self.products.iter().find_map(|p| {
            let [c, a, b] = p.shares(x, y)?;
            Some(made(&p.name, "+", &made(&lit(apart(a, b)?), "*", c)))
        });
        let name = tie.unwrap_or_else(|| {
            let v = self.var();
            self.facts.push(Prop {
                order: BTreeSet::new(),
                ..rel(&v, "=", result)
            });
            v
        });
        self.sign(x, y, &name, natural);
        self.products.push(Product {
            x: x.clone(),
            y: y.clone(),
            name: name.clone(),
            natural,
        });
        let order = self.order();
        self.compare(self.products.len() - 1, &|a, b| {
            !reached(&order, a, false).is_disjoint(b)
        });
        name
    }

    /// Takes `fact` to hold from here on, and states what it may tell of
    /// the products found before it.
    pub(super) fn given(&mut self, fact: Prop) {
        let told: Vec<_> = fact.order.iter().filter(|(_, q)| *q != LITERAL).collect();
        let low = told.iter().map(|(p, _)| *p).collect();
        let high = told.iter().map(|(_, q)| *q).collect();
        let nothing = told.is_empty() || self.products.is_empty();
        self.facts.push(fact);
        if nothing {
            return;
        }
        let order = self.order();
        let (low, high) = (reached(&order, &low, true), reached(&order, &high, false));
        for at in 0..self.products.len() {
            self.compare(at, &|a, b| !a.is_disjoint(&low) && !b.is_disjoint(&high));
        }
    }

    /// The order of the unknowns by all facts. That one is no more than a
    /// literal puts it below no other.
    fn order(&self) -> BTreeSet<(u32, u32)> {
        let all = self.facts.iter().flat_map(|fact| &fact.order);
        all.filter(|(_, q)| *q != LITERAL).copied().collect()
    }

    /// The sign of `v = x * y`.
    fn sign(&mut self, x: &Term, y: &Term, v: &Term, natural: bool) {
        let zero = lit(0);
        let square = x.text == y.text;
        if natural || square {
            self.facts.push(rel(&zero, "<=", v));
            if square {
                self.facts.push(rel(x, "<=", v));
            }
            return;
        }
        let (up, down) = (rel(&zero, "<", v), rel(v, "<", &zero));
        for (p, word, q, then) in [
            (rel(&zero, "<=", x), "<=", y, rel(&zero, "<=", v)),
            (rel(&zero, "<", x), "<", y, up.clone()),
            (rel(x, "<", &zero), ">", y, up),
            (rel(x, "<", &zero), "<", y, down.clone()),
            (rel(&zero, "<", x), ">", y, down),
        ] {
            let q = if word == ">" {
                rel(q, "<", &zero)
            } else {
                rel(&zero, word, q)
            };
            let when = both(&p, r"/\", &q);
            self.facts.push(both(&not(&when), r"\/", &then));
        }
    }

    /// States of product `at` what its factors tell of it, and how it lies
    /// to the products before it: each only where `may` allows it, and once.
    fn compare(&mut self, at: usize, may: May) {
        let own = &self.products[at];
        let mut found = own.above(may);
        for p in &self.products[..at] {
            found.extend(own.beside(p, may));
        }
        for fact in found {
            if !self.facts.iter().any(|known| known.text == fact.text) {
                self.facts.push(fact);
            }
        }
    }
}
