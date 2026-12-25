use super::mul::made;
use super::*;
use crate::ordered::Set;

impl Walk<'_> {
    /// `x / y` or `x % y` into `dst`: the divisor is not zero, and for an
    /// `Int` the operands are not the least `Int` and -1.
    pub(super) fn divided(&mut self, dst: Reg, kind: Kind, x: &Term, y: &Term, lo: i128) {
        let nonzero = not(&rel(y, "=", &lit(0)));
        let goal = if lo < 0 {
            let edge = both(&rel(x, "=", &lit(INT_MIN)), "/\\", &rel(y, "=", &lit(-1)));
            both(&nonzero, "/\\", &not(&edge))
        } else {
            nonzero
        };
        self.checked(kind, Some(goal));
        if let (Some(xv), Some(yv)) = (x.lit, y.lit) {
            if yv != 0 && !(lo < 0 && xv == INT_MIN && yv == -1) {
                let val = if kind == Kind::Div { xv / yv } else { xv % yv };
                self.set(dst, Val::Whole(lit(val)));
                return;
            }
        }
        if y.lit == Some(1) {
            self.set(
                dst,
                Val::Whole(if kind == Kind::Div { x.clone() } else { lit(0) }),
            );
            return;
        }
        if lo < 0 && y.lit == Some(-1) {
            let val = if kind == Kind::Rem {
                lit(0)
            } else {
                canonical_neg(x)
            };
            self.set(dst, Val::Whole(val));
            return;
        }
        if x.lit == Some(0) {
            self.set(dst, Val::Whole(lit(0)));
            return;
        }
        if x.text == y.text {
            self.set(dst, Val::Whole(lit(if kind == Kind::Div { 1 } else { 0 })));
            return;
        }
        if let Some(q) = cancel_bin(x, "*", y).or_else(|| cancel_bin_left(x, "*", y)) {
            self.set(dst, Val::Whole(if kind == Kind::Div { q } else { lit(0) }));
            return;
        }
        if lo < 0 {
            if let Some(inner) = strip_neg(x) {
                if inner.text == y.text {
                    self.set(dst, Val::Whole(lit(if kind == Kind::Div { -1 } else { 0 })));
                    return;
                }
                if let Some(q) =
                    cancel_bin(&inner, "*", y).or_else(|| cancel_bin_left(&inner, "*", y))
                {
                    self.set(
                        dst,
                        Val::Whole(if kind == Kind::Div {
                            canonical_neg(&q)
                        } else {
                            lit(0)
                        }),
                    );
                    return;
                }
            }
            if let Some(inner) = strip_neg(y) {
                if inner.text == x.text {
                    self.set(dst, Val::Whole(lit(if kind == Kind::Div { -1 } else { 0 })));
                    return;
                }
                if let Some(q) =
                    cancel_bin(x, "*", &inner).or_else(|| cancel_bin_left(x, "*", &inner))
                {
                    self.set(
                        dst,
                        Val::Whole(if kind == Kind::Div {
                            canonical_neg(&q)
                        } else {
                            lit(0)
                        }),
                    );
                    return;
                }
            }
        }
        self.unknown(dst);
        if lo == 0 {
            // For unsigned `Nat`, if `self.checked` did not fault then `y > 0`,
            // so `0 <= x % y < y` and `0 <= x / y <= x` hold for ANY symbolic `y` (e.g. `buf.len`).
            if let Some(r) = self.whole(dst) {
                let zero = lit(0);
                self.facts.push(rel(&zero, "<=", &r));
                self.facts.push(rel(&r, "<=", x));
                if kind == Kind::Rem {
                    self.facts.push(rel(&r, "<", y));
                } else if let Some(k) = y.lit.filter(|k| *k >= 1) {
                    let kr = Term {
                        text: format!("({k} * {})", r.text),
                        lit: None,
                        vars: r.vars.clone(),
                    };
                    let hi = Term {
                        text: format!("({} + ({} : Int))", kr.text, k - 1),
                        lit: None,
                        vars: r.vars.clone(),
                    };
                    self.facts.push(rel(&kr, "<=", x));
                    self.facts.push(rel(x, "<=", &hi));
                }
                return;
            }
        }
        let Some(r) = self.whole(dst) else {
            return;
        };
        if kind == Kind::Rem && y.lit.is_none() {
            let zero = lit(0);
            let pos = both(&rel(&zero, "<=", x), r"/\", &rel(&zero, "<", y));
            let range_ok = both(&rel(&zero, "<=", &r), r"/\", &rel(&r, "<", y));
            self.facts.push(both(&not(&pos), r"\/", &range_ok));
            self.facts.push(both(&not(&pos), r"\/", &rel(&r, "<=", x)));
            return;
        }
        if kind == Kind::Div && y.lit.is_none() {
            let zero = lit(0);
            let one = lit(1);
            let pos = both(&rel(&zero, "<=", x), r"/\", &rel(&zero, "<", y));
            let range_ok = both(&rel(&zero, "<=", &r), r"/\", &rel(&r, "<=", x));
            self.facts.push(both(&not(&pos), r"\/", &range_ok));
            let ge_den = both(&rel(&zero, "<", y), r"/\", &rel(y, "<=", x));
            self.facts
                .push(both(&not(&ge_den), r"\/", &rel(&one, "<=", &r)));
            return;
        }

        let Some(k) = y.lit.filter(|k| *k >= 1) else {
            return;
        };
        let zero = lit(0);
        let up = rel(&zero, "<=", x);
        let down = rel(x, "<=", &zero);
        let (when_up, when_down) = if kind == Kind::Div {
            let kr = Term {
                text: format!("({k} * {})", r.text),
                lit: None,
                vars: r.vars.clone(),
            };
            let hi = Term {
                text: format!("({} + ({} : Int))", kr.text, k - 1),
                lit: None,
                vars: r.vars.clone(),
            };
            let lo_neg = Term {
                text: format!("({} - ({} : Int))", kr.text, k - 1),
                lit: None,
                vars: r.vars.clone(),
            };
            let up_bounds = both(
                &both(&rel(&zero, "<=", &r), "/\\", &rel(&r, "<=", x)),
                "/\\",
                &both(&rel(&kr, "<=", x), "/\\", &rel(x, "<=", &hi)),
            );
            let down_bounds = both(
                &both(&rel(x, "<=", &r), "/\\", &rel(&r, "<=", &zero)),
                "/\\",
                &both(&rel(&lo_neg, "<=", x), "/\\", &rel(x, "<=", &kr)),
            );
            (up_bounds, down_bounds)
        } else {
            self.facts
                .push(both(&rel(&lit(-k), "<", &r), "/\\", &rel(&r, "<", &lit(k))));
            (rel(&zero, "<=", &r), rel(&r, "<=", &zero))
        };
        self.facts.push(both(&not(&up), "\\/", &when_up));
        self.facts.push(both(&not(&down), "\\/", &when_down));
    }

    fn compared(&mut self, dst: Reg, op: BinOp, a: Reg, b: Reg) {
        let same = bare(self.ty(a)) == bare(self.ty(b));
        let val = match (self.get(a), self.get(b)) {
            (Val::Whole(x), Val::Whole(y)) if same => {
                let p = if let (Some(xv), Some(yv)) = (x.lit, y.lit) {
                    let b = match op {
                        BinOp::Eq => Some(xv == yv),
                        BinOp::Ne => Some(xv != yv),
                        BinOp::Lt => Some(xv < yv),
                        BinOp::Le => Some(xv <= yv),
                        BinOp::Gt => Some(xv > yv),
                        BinOp::Ge => Some(xv >= yv),
                        _ => None,
                    };
                    b.map(settled)
                } else if x.text == y.text {
                    let b = match op {
                        BinOp::Eq | BinOp::Le | BinOp::Ge => Some(true),
                        BinOp::Ne | BinOp::Lt | BinOp::Gt => Some(false),
                        _ => None,
                    };
                    b.map(settled)
                } else if let Some(taut) = range(self.ty(a)).and_then(|(lo, hi)| {
                    if y.lit == Some(lo) || x.lit == Some(hi) {
                        match op {
                            BinOp::Ge => Some(true),
                            BinOp::Lt => Some(false),
                            _ => None,
                        }
                    } else if y.lit == Some(hi) || x.lit == Some(lo) {
                        match op {
                            BinOp::Le => Some(true),
                            BinOp::Gt => Some(false),
                            _ => None,
                        }
                    } else {
                        None
                    }
                }) {
                    Some(settled(taut))
                } else {
                    match op {
                        BinOp::Eq => Some(rel(&x, "=", &y)),
                        BinOp::Ne => Some(not(&rel(&x, "=", &y))),
                        BinOp::Lt => Some(rel(&x, "<", &y)),
                        BinOp::Le => Some(rel(&x, "<=", &y)),
                        BinOp::Gt => Some(rel(&y, "<", &x)),
                        BinOp::Ge => Some(rel(&y, "<=", &x)),
                        _ => None,
                    }
                };
                match p {
                    Some(p) => Val::Bool(p),
                    None => self.fresh(&Ty::Bool),
                }
            }
            (Val::Bool(p), Val::Bool(q)) if matches!(op, BinOp::Eq | BinOp::Ne) => {
                let is_t = |x: &Prop| matches!(x.text.as_str(), "True" | "((0 : Int) = (0 : Int))");
                let is_f =
                    |x: &Prop| matches!(x.text.as_str(), "False" | "((1 : Int) = (0 : Int))");
                let eq = op == BinOp::Eq;
                let res = if p.text == q.text {
                    settled(eq)
                } else if is_t(&q) {
                    if eq {
                        p
                    } else {
                        not(&p)
                    }
                } else if is_f(&q) {
                    if eq {
                        not(&p)
                    } else {
                        p
                    }
                } else if is_t(&p) {
                    if eq {
                        q
                    } else {
                        not(&q)
                    }
                } else if is_f(&p) {
                    if eq {
                        not(&q)
                    } else {
                        q
                    }
                } else if eq {
                    both(&p, "<->", &q)
                } else {
                    not(&both(&p, "<->", &q))
                };
                Val::Bool(res)
            }
            (Val::Variant(ta, _), Val::Variant(tb, _)) if ta != tb => match op {
                BinOp::Eq => Val::Bool(settled(false)),
                BinOp::Ne => Val::Bool(settled(true)),
                _ => self.fresh(&Ty::Bool),
            },
            (Val::Variant(ta, fa), Val::Variant(tb, fb))
                if ta == tb && fa.len() == fb.len() && matches!(op, BinOp::Eq | BinOp::Ne) =>
            {
                match fields_eq_prop(&fa, &fb) {
                    Some(eq_p) => Val::Bool(if op == BinOp::Eq { eq_p } else { not(&eq_p) }),
                    None => self.fresh(&Ty::Bool),
                }
            }
            (Val::Fields(fa), Val::Fields(fb))
                if same && fa.len() == fb.len() && matches!(op, BinOp::Eq | BinOp::Ne) =>
            {
                match fields_eq_prop(&fa, &fb) {
                    Some(eq_p) => Val::Bool(if op == BinOp::Eq { eq_p } else { not(&eq_p) }),
                    None => self.fresh(&Ty::Bool),
                }
            }
            (Val::Vector(x), Val::Vector(y)) => match (x.lit, y.lit, op) {
                (Some(xl), Some(yl), BinOp::Eq) if xl != yl => Val::Bool(settled(false)),
                (Some(xl), Some(yl), BinOp::Ne) if xl != yl => Val::Bool(settled(true)),
                _ => self.fresh(&Ty::Bool),
            },
            _ => self.fresh(&Ty::Bool),
        };
        self.set(dst, val);
    }

    /// The index `i` is inside the vector in `a`.
    fn indexed(&mut self, a: Reg, i: Reg) {
        let goal = match (self.get(a), self.whole(i)) {
            (Val::Vector(len), Some(at)) => {
                let weak = WEAK.with(std::cell::Cell::get);
                let word = if weak == Some(Weak::IndexEnd) {
                    "<="
                } else {
                    "<"
                };
                let top = rel(&at, word, &len);
                if weak == Some(Weak::IndexFloor) {
                    Some(top)
                } else {
                    Some(both(&rel(&lit(0), "<=", &at), "/\\", &top))
                }
            }
            _ => None,
        };
        self.checked(Kind::Index, goal);
    }

    fn builtin(&mut self, name: &str) {
        if crate::prelude::APRENDER.iter().any(|e| e.name == name) {
            self.site(Kind::Prim, None);
        }
    }

    /// Gives every register `ops` write any value of its type, if it was
    /// written at all.
    fn forget(&mut self, regs: &Map<Reg, WriteKind>) {
        for (reg, kind) in regs.iter() {
            match (kind, self.get(*reg)) {
                (WriteKind::KeepLen, Val::Vector(_)) => continue,
                (WriteKind::KeepFields(mutated), Val::Fields(fields)) => {
                    let kept = fields
                        .into_iter()
                        .enumerate()
                        .map(|(i, v)| {
                            if mutated.contains(&(i as u32)) {
                                Val::Other
                            } else {
                                v
                            }
                        })
                        .collect();
                    self.set(*reg, Val::Fields(kept));
                    continue;
                }
                _ => self.perhaps(*reg),
            }
        }
    }

    /// How many facts and products there are, for `back`.
    fn known(&self) -> (usize, usize) {
        (self.facts.len(), self.products.len())
    }

    /// Lets go of the facts and products found since `known` gave these.
    fn back(&mut self, (facts, products): (usize, usize)) {
        self.facts.truncate(facts);
        self.products.truncate(products);
    }

    /// Walks `ops`; whether the end of them is reached.
    pub(super) fn ops(&mut self, ops: &[Op]) -> bool {
        let mut reached = true;
        for op in ops {
            if !self.op(op) && reached {
                reached = false;
                // What follows does not run. Its places are still
                // counted, and anything holds of them.
                self.facts.push(fixed("False"));
            }
        }
        reached
    }

    fn branch(&mut self, cond: Reg, then: &[Op], other: &[Op]) -> bool {
        let c = self.truth(cond);
        let before = self.state.clone();
        let base = self.known();
        self.given(c.clone());
        let then_ends = self.ops(then);
        let then_state = std::mem::replace(&mut self.state, before.clone());
        let then_facts = self.facts.split_off(base.0);
        let then_products = self.products.split_off(base.1);
        self.given(not(&c));
        let other_ends = self.ops(other);
        match (then_ends, other_ends) {
            // What the branch that goes on left holds from here.
            (false, true) => return true,
            (true, false) => {
                self.back(base);
                self.facts.extend(then_facts);
                self.products.extend(then_products);
                self.state = then_state;
                return true;
            }
            (false, false) => {
                self.back(base);
                self.state = before;
                return false;
            }
            (true, true) => {}
        }
        let other_state = std::mem::replace(&mut self.state, before);
        let other_facts = self.facts.split_off(base.0);
        self.back(base);
        let held = self.held();
        let own = self.own(then, other);
        for (reg, (t, o)) in then_state.into_iter().zip(other_state).enumerate() {
            if t == o {
                self.state[reg] = t;
                continue;
            }
            if own[reg] {
                self.state[reg] = Val::Other;
                continue;
            }
            let reg = reg as Reg;
            let (t, o) = (spelled(t, &then_facts), spelled(o, &other_facts));
            let sides = whole(&t).zip(whole(&o));
            let joined = self.join_val(&c, t, o);
            if let (Some((x, y)), Val::Whole(v)) = (sides, &joined) {
                let bounds = self.bounds(&held, reg, [&x, &y, v]);
                self.facts.extend(bounds);
            }
            if matches!(joined, Val::Other) {
                self.perhaps(reg);
            } else {
                self.set(reg, joined);
            }
        }
        true
    }

    /// Recursively joins two symbolic values across an `if` branch with condition `c`.
    fn join_val(&mut self, c: &Prop, t: Val, o: Val) -> Val {
        if t == o {
            return t;
        }
        if matches!(c.text.as_str(), "True" | "((0 : Int) = (0 : Int))") {
            return t;
        }
        if matches!(c.text.as_str(), "False" | "((1 : Int) = (0 : Int))") {
            return o;
        }
        match (t, o) {
            (Val::Bool(p), Val::Bool(q)) => {
                let p_true = matches!(p.text.as_str(), "True" | "((0 : Int) = (0 : Int))");
                let p_false = matches!(p.text.as_str(), "False" | "((1 : Int) = (0 : Int))");
                let q_true = matches!(q.text.as_str(), "True" | "((0 : Int) = (0 : Int))");
                let q_false = matches!(q.text.as_str(), "False" | "((1 : Int) = (0 : Int))");
                if q_false || q.text == c.text {
                    Val::Bool(both(c, r"/\", &p))
                } else if p_true || p.text == c.text {
                    Val::Bool(both(c, r"\/", &q))
                } else if p_false {
                    Val::Bool(both(&not(c), r"/\", &q))
                } else if q_true {
                    Val::Bool(both(&not(c), r"\/", &p))
                } else {
                    let lp = both(c, r"/\", &p);
                    let rq = both(&not(c), r"/\", &q);
                    Val::Bool(both(&lp, r"\/", &rq))
                }
            }
            (Val::Whole(x), Val::Whole(y)) => {
                let v = self.var();
                self.facts.push(both(&not(c), r"\/", &rel(&v, "=", &x)));
                self.facts.push(both(c, r"\/", &rel(&v, "=", &y)));
                Val::Whole(v)
            }
            (Val::Vector(x), Val::Vector(y)) => {
                let v = self.var();
                self.facts.push(both(&not(c), r"\/", &rel(&v, "=", &x)));
                self.facts.push(both(c, r"\/", &rel(&v, "=", &y)));
                Val::Vector(v)
            }
            (Val::Fields(ts), Val::Fields(os)) if ts.len() == os.len() => {
                let joined = ts
                    .into_iter()
                    .zip(os)
                    .map(|(tf, of)| self.join_val(c, tf, of))
                    .collect();
                Val::Fields(joined)
            }
            (Val::Variant(tt, ts), Val::Variant(ot, os)) if tt == ot && ts.len() == os.len() => {
                let joined = ts
                    .into_iter()
                    .zip(os)
                    .map(|(tf, of)| self.join_val(c, tf, of))
                    .collect();
                Val::Variant(tt, joined)
            }
            _ => Val::Other,
        }
    }

    fn counted(&mut self, var: Reg, lo: Reg, hi: Reg, body: &[Op]) {
        let mut regs = Map::new();
        written(body, &mut regs);
        let (low, high) = (self.whole(lo), self.whole(hi));
        if let (Some(l), Some(h)) = (&low, &high) {
            let zero_trip =
                l.text == h.text || matches!((l.lit, h.lit), (Some(lv), Some(hv)) if lv >= hv);
            if zero_trip {
                // Zero-trip loop: body never executes at runtime. Still walk body under
                // `False` so all obligation sites are counted, then restore exact state.
                let saved_state = self.state.clone();
                let base = self.known();
                self.facts.push(fixed("False"));
                self.ops(body);
                self.back(base);
                self.state = saved_state;
                return;
            }
        }
        let steady = !regs.contains_key(&var) && !regs.contains_key(&hi);
        let same =
            bare(self.ty(lo)) == bare(self.ty(var)) && bare(self.ty(hi)) == bare(self.ty(var));
        regs.insert(var, WriteKind::Clobber);
        let base = self.known();
        self.forget(&regs);
        if let (true, true, Some(low), Some(high), Some(i)) =
            (steady, same, low, high, self.whole(var))
        {
            self.given(both(&rel(&low, "<=", &i), "/\\", &rel(&i, "<", &high)));
        }
        self.ops(body);
        self.back(base);
        self.forget(&regs);
    }

    /// `-a` into `dst`.
    fn negated(&mut self, dst: Reg, a: Reg) {
        match (range(self.ty(dst)), self.whole(a)) {
            (Some((lo, hi)), Some(x)) if lo < 0 => {
                let neg_lit = x
                    .lit
                    .and_then(|n| n.checked_neg())
                    .filter(|n| *n >= lo && *n <= hi);
                let result = if let Some(n) = neg_lit {
                    lit(n)
                } else {
                    canonical_neg(&x)
                };
                self.checked(Kind::Neg, Some(within(&result, lo, hi)));
                self.set(dst, Val::Whole(result));
            }
            (Some(_), _) => {
                self.site(Kind::Neg, None);
                self.unknown(dst);
            }
            (None, _) => {
                if crate::oblige::whole(self.ty(dst)) {
                    self.site(Kind::Neg, None);
                }
                match (self.get(a), bare(self.ty(dst))) {
                    (Val::Vector(n), Ty::Vec(..)) => self.set(dst, Val::Vector(n)),
                    _ => self.unknown(dst),
                }
            }
        }
    }

    /// A call of the built-in `name` into `dst`.
    fn called(&mut self, dst: Reg, name: &str, args: &[Reg]) {
        self.builtin(name);
        match (name, args) {
            ("fin", [a, i]) => {
                self.indexed(*a, *i);
                self.kept(dst, *i);
                if let (Val::Vector(len), Some(x)) = (self.get(*a), self.whole(dst)) {
                    self.facts.push(rel(&lit(0), "<=", &x));
                    self.given(rel(&x, "<", &len));
                }
                return;
            }
            ("nat", [i]) => return self.kept(dst, *i),
            ("wrapping_add", [a, b]) => return self.wrapped(dst, BinOp::Add, *a, *b),
            ("wrapping_sub", [a, b]) => return self.wrapped(dst, BinOp::Sub, *a, *b),
            ("wrapping_mul", [a, b]) => return self.wrapped(dst, BinOp::Mul, *a, *b),
            _ => {}
        }
        let length = match (name, args) {
            ("zeros", [n]) | ("fill", [n, _]) => self.whole(*n),
            ("threefry", [_, _]) | ("threefry_f64", [_, _]) => Some(lit(4)),
            ("map", [_, xs]) => match self.get(*xs) {
                Val::Vector(n) => Some(n),
                _ => None,
            },
            _ => None,
        };
        match (length, bare(self.ty(dst))) {
            (Some(n), Ty::Vec(..)) => self.set(dst, Val::Vector(n)),
            _ => self.unknown(dst),
        }
    }

    /// `a op b` modulo 2^64 into `dst`: the result over the integers `% 2^64`,
    /// which Lean takes from 0 up, also of a difference below 0. It cannot
    /// fault, so there is no place to record.
    ///
    /// The result gets a name. If it stood for itself, the walk would compare
    /// each product of a hash with all those before it. A sum or a product is
    /// no less than it, and a difference no more: that follows, but `omega`
    /// misses it where a number counts more than once, as in `a * 3`.
    fn wrapped(&mut self, dst: Reg, op: BinOp, a: Reg, b: Reg) {
        let (Some(x), Some(y)) = (self.whole(a), self.whole(b)) else {
            return self.unknown(dst);
        };
        let nat = |t: &Term| u64::try_from(t.lit?).ok();
        if let (Some(p), Some(q)) = (nat(&x), nat(&y)) {
            let n = match op {
                BinOp::Add => p.wrapping_add(q),
                BinOp::Sub => p.wrapping_sub(q),
                _ => p.wrapping_mul(q),
            };
            return self.set(dst, Val::Whole(lit(i128::from(n))));
        }
        let word = match op {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            _ => "*",
        };
        let mut exact = made(&x, word, &y);
        if op == BinOp::Mul && x.lit.is_none() && y.lit.is_none() {
            exact = self.product(&x, &y, &exact, true);
        }
        self.unknown(dst);
        let Some(name) = self.whole(dst) else {
            return;
        };
        let bound = if op == BinOp::Sub {
            rel(&exact, "<=", &name)
        } else {
            rel(&name, "<=", &exact)
        };
        let left = made(&exact, "%", &lit(NAT_MAX + 1));
        self.facts.push(Prop {
            order: Set::new(),
            ..both(&rel(&name, "=", &left), r"/\", &bound)
        });
    }

    /// `dst` is the whole number in `a`, under another type.
    fn kept(&mut self, dst: Reg, a: Reg) {
        match self.whole(a) {
            Some(x) => self.set(dst, Val::Whole(x)),
            None => self.unknown(dst),
        }
    }

    /// A `loop`, which runs `body` again and again, or a `block` that a
    /// `break` leaves.
    fn left(&mut self, body: &[Op], again: bool) {
        let mut regs = Map::new();
        written(body, &mut regs);
        let base = self.known();
        if again {
            self.forget(&regs);
        }
        self.ops(body);
        self.back(base);
        self.forget(&regs);
    }

    /// Walks one operation; whether the one after it is reached.
    fn op(&mut self, op: &Op) -> bool {
        self.reads(op);
        match op {
            Op::Const(d, Const::Int(n)) => self.set(*d, Val::Whole(lit(i128::from(*n)))),
            Op::Const(d, Const::Nat(n)) => self.set(*d, Val::Whole(lit(i128::from(*n)))),
            Op::Const(d, Const::Str(s)) => self.set(*d, Val::Vector(lit(s.len() as i128))),
            Op::Const(d, Const::Bool(b)) => {
                let text = if *b { "True" } else { "False" };
                self.set(*d, Val::Bool(fixed(text)));
            }
            Op::Move(d, a) if bare(self.ty(*d)) == bare(self.ty(*a)) => {
                let val = self.get(*a);
                self.set(*d, val);
            }
            Op::Move(d, a) => match (self.get(*a), bare(self.ty(*d)), bare(self.ty(*a))) {
                (Val::Vector(len), Ty::Vec(ed, _), Ty::Vec(ea, _)) if ed == ea => {
                    self.set(*d, Val::Vector(len));
                }
                _ => self.unknown(*d),
            },
            Op::Bin(d, op, a, b) => match op {
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                    self.arith(*d, *op, *a, *b);
                }
                _ => self.compared(*d, *op, *a, *b),
            },
            Op::Un(d, UnOp::Neg, a) => self.negated(*d, *a),
            Op::Un(d, UnOp::Not, a) => {
                let p = self.truth(*a);
                self.set(*d, Val::Bool(not(&p)));
            }
            Op::Len(d, a) => match (self.get(*a), range(self.ty(*d))) {
                (Val::Vector(len), Some(_)) => self.set(*d, Val::Whole(len)),
                _ => self.unknown(*d),
            },
            Op::Index(d, a, i) => {
                self.indexed(*a, *i);
                if matches!(bare(self.ty(*a)), Ty::Str) {
                    let v = self.var();
                    self.facts.push(within(&v, 0, 255));
                    self.set(*d, Val::Whole(v));
                } else {
                    self.unknown(*d);
                }
            }
            Op::SetIndex(d, a, i, _) => {
                self.indexed(*a, *i);
                match self.get(*a) {
                    Val::Vector(len) => self.set(*d, Val::Vector(len)),
                    _ => self.unknown(*d),
                }
            }
            Op::List(d, items) if matches!(bare(self.ty(*d)), Ty::Vec(..)) => {
                self.set(*d, Val::Vector(lit(items.len() as i128)));
            }
            Op::Tuple(d, items) | Op::Record(d, items) => {
                let fs = items.iter().map(|r| self.get(*r)).collect();
                self.set(*d, Val::Fields(fs));
            }
            Op::Get(d, a, idx) => match self.get(*a) {
                Val::Fields(mut fs) if (*idx as usize) < fs.len() => {
                    let v = fs.swap_remove(*idx as usize);
                    if matches!(v, Val::Other) {
                        self.unknown(*d);
                    } else {
                        self.set(*d, v);
                    }
                }
                _ => self.unknown(*d),
            },
            Op::SetField(d, a, idx, val) => match self.get(*a) {
                Val::Fields(mut fs) if (*idx as usize) < fs.len() => {
                    fs[*idx as usize] = self.get(*val);
                    self.set(*d, Val::Fields(fs));
                }
                _ => self.unknown(*d),
            },
            Op::Variant(d, tag, items) => {
                let fs = items.iter().map(|r| self.get(*r)).collect();
                self.set(*d, Val::Variant(*tag, fs));
            }
            Op::IsVariant(d, a, tag) => match self.get(*a) {
                Val::Variant(t, _) => {
                    let p = settled(t == *tag);
                    self.set(*d, Val::Bool(p));
                }
                _ => self.unknown(*d),
            },
            Op::Payload(d, a, tag, idx) => match self.get(*a) {
                Val::Variant(t, mut fs) if t == *tag && (*idx as usize) < fs.len() => {
                    let v = fs.swap_remove(*idx as usize);
                    if matches!(v, Val::Other) {
                        self.unknown(*d);
                    } else {
                        self.set(*d, v);
                    }
                }
                _ => self.unknown(*d),
            },
            Op::Prim(d, name, args) => self.called(*d, name, args),
            Op::PrimRef(d, name) => {
                match name.as_str() {
                    "fin" => self.checked(Kind::Index, None),
                    _ => self.builtin(name),
                }
                self.unknown(*d);
            }
            Op::If(c, then, other) => return self.branch(*c, then, other),
            Op::Block(body) if !breaks(body) => return self.ops(body),
            Op::Block(body) => self.left(body, false),
            Op::Loop(body) => {
                self.left(body, true);
                // Nothing follows a loop that no `break` leaves.
                return breaks(body);
            }
            Op::For(var, lo, hi, body) => self.counted(*var, *lo, *hi, body),
            Op::Call(d, callee_name, args) => {
                if let Some(&callee) = self.fns.get(callee_name.as_str()) {
                    self.record_requires(callee, args);
                }
                // The result may go where an argument was.
                let given: Vec<Val> = args.iter().map(|a| self.get(*a)).collect();
                self.unknown(*d);
                if let Some(&callee) = self.fns.get(callee_name.as_str()) {
                    if !callee.ensures.is_empty() && callee.params.len() == args.len() {
                        if let Some(res_reg) = callee.result {
                            let mut body_writes = Map::new();
                            written(&callee.body, &mut body_writes);
                            let params_immutable =
                                callee.params.iter().all(|p| !body_writes.contains_key(p));
                            if params_immutable {
                                let empty_fns = HashMap::new();
                                let mut sub = Walk {
                                    next: self.next,
                                    ..Walk::new(callee, self.types, &empty_fns)
                                };
                                for (p, av) in callee.params.iter().zip(given) {
                                    if matches!(av, Val::Other) {
                                        sub.unknown(*p);
                                    } else {
                                        sub.set(*p, av);
                                    }
                                }
                                let dv = self.get(*d);
                                if matches!(dv, Val::Other) {
                                    sub.unknown(res_reg);
                                } else {
                                    sub.set(res_reg, dv);
                                }
                                for cond in &callee.ensures {
                                    sub.ops(&cond.ops);
                                    if let Val::Bool(prop) = sub.get(cond.holds) {
                                        self.given(prop);
                                    }
                                }
                                self.next = sub.next;
                            }
                        }
                    }
                }
            }
            Op::Ret(a) => {
                self.record_ensures(*a);
                return false;
            }
            Op::Break(_) => return false,
            other => {
                if let (Some(d), _) = crate::verify::parts(other) {
                    self.unknown(d);
                }
            }
        }
        true
    }
}
