//! Expressions of [`super::plain`]: a text, how tightly it binds, and what
//! must be known to move it to the place it is read.

use crate::ir::{Const, Reg};

/// How tightly an expression binds, the tightest last.
const BLOCK: u8 = 0;
const OR: u8 = 1;
const AND: u8 = 2;
const COMPARE: u8 = 3;
const CAST: u8 = 4;
const SUM: u8 = 6;
const PRODUCT: u8 = 7;
pub(super) const UNARY: u8 = 8;
const POSTFIX: u8 = 9;

#[derive(Clone, Debug)]
pub(super) struct Expr {
    pub text: String,
    binds: u8,
    /// The same test the other way round, if that is another operator.
    other_way: Option<String>,
    /// The variables it reads that may change.
    pub vars: Vec<Reg>,
    /// Whether it can panic.
    pub panics: bool,
    /// Whether Rust cannot tell its type: made of literals only.
    pub untyped: bool,
    /// Whether it is an `if` over several lines.
    pub block: bool,
    /// For `v + e`: the variable, the operator and `e`.
    pub step: Option<(Reg, &'static str, String)>,
    /// For `e + f`: `e`, the operator and `f`.
    pub update: Option<(String, &'static str, String)>,
    /// The same value as a `usize`.
    pub place: Option<String>,
    /// That value may be so large that a small number added to it wraps.
    pub far: bool,
    /// The value, if it is a float literal.
    pub float: Option<f64>,
}

impl Expr {
    fn new(text: String, binds: u8, from: &[&Expr]) -> Expr {
        let mut vars: Vec<Reg> = from.iter().flat_map(|e| e.vars.clone()).collect();
        vars.sort_unstable();
        vars.dedup();
        Expr {
            text,
            binds,
            other_way: None,
            vars,
            panics: from.iter().any(|e| e.panics),
            untyped: !from.is_empty() && from.iter().all(|e| e.untyped),
            block: false,
            step: None,
            update: None,
            place: None,
            far: false,
            float: None,
        }
    }

    /// A name that always has the same value.
    pub fn name(name: &str) -> Expr {
        Expr::new(name.to_string(), POSTFIX, &[])
    }

    /// A name that is written at several places.
    pub fn variable(name: &str, reg: Reg) -> Expr {
        let mut e = Expr::name(name);
        e.vars.push(reg);
        e
    }

    /// A loop variable that is a `usize`.
    pub fn place(name: &str) -> Expr {
        let mut e = Expr::name(name);
        e.place = Some(name.to_string());
        e
    }

    pub fn constant(c: &Const) -> Option<Expr> {
        let text = match c {
            Const::Int(n) => n.to_string(),
            Const::Nat(n) => n.to_string(),
            Const::F64(x) => known(*x).map_or_else(|| float(*x, "f64"), str::to_string),
            Const::F32(x) => match (x.is_finite(), f64::from(*x)) {
                (true, _) => format!("{x:?}"),
                (false, wide) => float(wide, "f32"),
            },
            Const::Bool(b) => b.to_string(),
            Const::Str(_) => return None,
        };
        let binds = if text.starts_with('-') {
            UNARY
        } else {
            POSTFIX
        };
        let mut e = Expr::new(text, binds, &[]);
        e.untyped = !matches!(c, Const::Bool(_)) && !e.text.contains("::");
        match c {
            Const::Nat(n) => {
                e.place = Some(n.to_string());
                e.far = *n > 1 << 62;
            }
            Const::F64(x) => e.float = Some(*x),
            Const::F32(x) => e.float = Some(f64::from(*x)),
            _ => {}
        }
        Some(e)
    }

    pub fn nan(ty: &str) -> Expr {
        let mut e = Expr::name(&format!("{ty}::NAN"));
        e.float = Some(f64::NAN);
        e
    }

    /// Whether it is a name or a constant, which can be written twice.
    pub fn atom(&self) -> bool {
        self.binds == POSTFIX && !self.text.contains(['(', '[']) || self.literal()
    }

    pub fn literal(&self) -> bool {
        self.untyped && !self.panics && self.binds >= UNARY || self.float.is_some()
    }

    /// The text where something that binds this tightly is needed.
    pub fn operand(&self, binds: u8) -> String {
        if self.binds < binds {
            format!("({})", self.text)
        } else {
            self.text.clone()
        }
    }

    /// The text as an argument of a call.
    pub fn argument(&self) -> &str {
        &self.text
    }

    pub fn arithmetic(sign: &'static str, a: &Expr, b: &Expr) -> Expr {
        let binds = if matches!(sign, "+" | "-") {
            SUM
        } else {
            PRODUCT
        };
        let right = b.operand(binds + 1);
        let text = format!("{} {sign} {right}", a.operand(binds));
        let mut e = Expr::new(text, binds, &[a, b]);
        e.update = Some((a.text.clone(), sign, b.text.clone()));
        if let ([var], POSTFIX, true) = (&a.vars[..], a.binds, a.atom()) {
            e.step = Some((*var, sign, b.text.clone()));
        }
        e
    }

    pub fn compare(sign: &str, other_way: Option<&str>, a: &Expr, b: &Expr) -> Expr {
        let (left, right) = (a.operand(SUM), b.operand(SUM));
        let mut e = Expr::new(format!("{left} {sign} {right}"), COMPARE, &[a, b]);
        e.untyped = false;
        e.other_way = other_way.map(|sign| format!("{left} {sign} {right}"));
        e
    }

    /// `!e`.
    pub fn negated(&self) -> Expr {
        let mut e = match &self.other_way {
            Some(text) => Expr::new(text.clone(), COMPARE, &[self]),
            None => Expr::new(format!("!{}", self.operand(UNARY)), UNARY, &[self]),
        };
        if self.other_way.is_some() {
            e.other_way = Some(self.text.clone());
        }
        e
    }

    /// `-e` of a float.
    pub fn minus(&self) -> Expr {
        let mut e = Expr::new(format!("-{}", self.operand(UNARY)), UNARY, &[self]);
        if let Some(x) = self.float.filter(|_| self.binds == POSTFIX) {
            e.float = Some(-x);
        }
        e
    }

    /// A method of a scalar type; `f64::sqrt(2.0)` if the type of the
    /// value is not to be seen from its text.
    pub fn method(name: &str, ty: &str, args: &[&Expr]) -> Expr {
        let Some((first, rest)) = args.split_first() else {
            return Expr::name(name);
        };
        let rest: Vec<&str> = rest.iter().map(|e| e.argument()).collect();
        let text = if first.untyped {
            let mut all = vec![first.argument()];
            all.extend(rest);
            format!("{ty}::{name}({})", all.join(", "))
        } else {
            format!("{}.{name}({})", first.operand(POSTFIX), rest.join(", "))
        };
        let mut e = Expr::new(text, POSTFIX, args);
        e.untyped = false;
        e
    }

    /// Whole-number arithmetic, which panics when the result does not fit.
    pub fn checked(name: &str, ty: &str, args: &[&Expr]) -> Expr {
        let mut e = Expr::method(name, ty, args);
        e.text += ".expect(\"integer overflow\")";
        e.panics = true;
        e
    }

    /// A call of a function by name.
    pub fn call(name: &str, args: &[&Expr]) -> Expr {
        let given: Vec<&str> = args.iter().map(|e| e.argument()).collect();
        let mut e = Expr::new(format!("{name}({})", given.join(", ")), POSTFIX, args);
        e.untyped = false;
        e
    }

    /// The same with its type to be seen: `0.1_f32`. A conversion would
    /// otherwise choose a type for a literal, and round it once less.
    pub fn typed(&self, ty: &str) -> Expr {
        let mut e = self.clone();
        let digit = |c: char| c.is_ascii_digit();
        if let Some(at) = self.text.find(digit).filter(|_| self.untyped) {
            let mut end = at;
            let mut last = ' ';
            for c in self.text[at..].chars() {
                if !(digit(c) || matches!(c, '.' | 'e') || last == 'e' && c == '-') {
                    break;
                }
                last = c;
                end += 1;
            }
            e.text.insert_str(end, &format!("_{ty}"));
        }
        e.untyped = false;
        e
    }

    pub fn cast(&self, ty: &str) -> Expr {
        let mut e = Expr::new(format!("{} as {ty}", self.operand(UNARY)), CAST, &[self]);
        e.untyped = false;
        e
    }

    /// The length of a slice, a `u64`.
    pub fn length(a: &Expr) -> Expr {
        let len = format!("{}.len()", a.operand(POSTFIX));
        let mut e = Expr::new(format!("{len} as u64"), CAST, &[a]);
        e.place = Some(len);
        e
    }

    /// A smaller whole number of the type `item` as a `u64`.
    pub fn widened(&self, item: &str) -> Expr {
        let mut e = match item {
            "usize" => Expr::new(format!("{} as u64", self.operand(CAST)), CAST, &[self]),
            _ => Expr::new(format!("u64::from({})", self.text), POSTFIX, &[self]),
        };
        e.place = (item == "usize").then(|| self.text.clone());
        e.far = true;
        e
    }

    /// `[x; n]`.
    pub fn filled(x: &Expr, n: u64) -> Expr {
        Expr::new(format!("[{}; {n}]", x.text), POSTFIX, &[x])
    }

    /// `[a, b, c]`.
    pub fn list(items: &[Expr]) -> Expr {
        let texts: Vec<&str> = items.iter().map(|e| &*e.text).collect();
        let given: Vec<&Expr> = items.iter().collect();
        let mut e = Expr::new(format!("[{}]", texts.join(", ")), POSTFIX, &given);
        e.untyped = items.iter().all(|e| e.untyped);
        e
    }

    /// An element of a slice. An index that is no `usize` is out of bounds.
    pub fn index(a: &Expr, i: &Expr) -> Expr {
        let at = i.place.clone().unwrap_or_else(|| {
            format!(
                "usize::try_from({}).expect(\"index out of bounds\")",
                i.text
            )
        });
        let mut e = Expr::new(format!("{}[{at}]", a.operand(POSTFIX)), POSTFIX, &[a, i]);
        e.panics = true;
        e.untyped = a.untyped;
        e
    }

    /// `if cond { then } else { other }`, each side whole lines.
    pub fn choice(cond: &Expr, then: &str, other: &str, value: bool) -> Expr {
        if value {
            if let Some(e) = both_or_either(cond, then, other) {
                return e;
            }
        }
        let text = if then.is_empty() && !other.is_empty() {
            format!("if {} {{\n{other}}}", cond.negated().text)
        } else if other.is_empty() {
            format!("if {} {{\n{then}}}", cond.text)
        } else if one_if(other) {
            format!("if {} {{\n{then}}} else {}", cond.text, other.trim_end())
        } else {
            format!("if {} {{\n{then}}} else {{\n{other}}}", cond.text)
        };
        let mut e = Expr::new(text, BLOCK, &[cond]);
        e.block = true;
        e.untyped = false;
        // Its branches were written where it stands, so it stays there.
        e.panics = true;
        e
    }
}

/// `a && b` and `a || b`, which the compiler lowers to an `if`.
fn both_or_either(cond: &Expr, then: &str, other: &str) -> Option<Expr> {
    let line = |text: &str| {
        let text = text.strip_suffix('\n')?;
        let plain = !text.contains('\n') && !text.ends_with(';');
        plain.then(|| text.to_string())
    };
    let (sign, binds, text) = match (then, other) {
        (_, "false\n") => ("&&", AND, line(then)?),
        ("true\n", _) => ("||", OR, line(other)?),
        _ => return None,
    };
    let text = if text.contains("||") || text.contains("&&") {
        format!("({text})")
    } else {
        text
    };
    let mut e = Expr::new(
        format!("{} {sign} {text}", cond.operand(binds)),
        binds,
        &[cond],
    );
    // What the second side reads is not known here, so it stays in place.
    e.panics = true;
    e.untyped = false;
    Some(e)
}

/// Whether a text is one `if` with its `else`s and nothing more.
fn one_if(text: &str) -> bool {
    let text = text.trim_end();
    let mut depth = 0;
    let closes = |(k, c): (usize, char)| {
        depth += i32::from(c == '{') - i32::from(c == '}');
        (c == '}' && depth == 0).then_some(k + 1)
    };
    text.starts_with("if ")
        && text
            .char_indices()
            .filter_map(closes)
            .all(|end| end == text.len() || text[end..].starts_with(" else "))
}

/// A float literal, or the name of a value that has none.
fn float(x: f64, ty: &str) -> String {
    if x.is_nan() {
        format!("{ty}::NAN")
    } else if x.is_infinite() {
        let sign = if x < 0.0 { "NEG_" } else { "" };
        format!("{ty}::{sign}INFINITY")
    } else {
        format!("{x:?}")
    }
}

/// The name the standard library has for a constant.
fn known(x: f64) -> Option<&'static str> {
    use std::f64::consts as c;
    let all = [
        (c::PI, "std::f64::consts::PI"),
        (c::TAU, "std::f64::consts::TAU"),
        (c::E, "std::f64::consts::E"),
        (c::LN_2, "std::f64::consts::LN_2"),
        (c::LN_10, "std::f64::consts::LN_10"),
        (c::LOG2_E, "std::f64::consts::LOG2_E"),
        (c::LOG10_E, "std::f64::consts::LOG10_E"),
        (c::LOG2_10, "std::f64::consts::LOG2_10"),
        (c::LOG10_2, "std::f64::consts::LOG10_2"),
        (c::SQRT_2, "std::f64::consts::SQRT_2"),
        (c::FRAC_1_SQRT_2, "std::f64::consts::FRAC_1_SQRT_2"),
        (c::FRAC_1_PI, "std::f64::consts::FRAC_1_PI"),
        (c::FRAC_2_PI, "std::f64::consts::FRAC_2_PI"),
        (c::FRAC_2_SQRT_PI, "std::f64::consts::FRAC_2_SQRT_PI"),
        (c::FRAC_PI_2, "std::f64::consts::FRAC_PI_2"),
        (c::FRAC_PI_3, "std::f64::consts::FRAC_PI_3"),
        (c::FRAC_PI_4, "std::f64::consts::FRAC_PI_4"),
        (c::FRAC_PI_6, "std::f64::consts::FRAC_PI_6"),
        (c::FRAC_PI_8, "std::f64::consts::FRAC_PI_8"),
    ];
    let same = |(value, _): &&(f64, &str)| value.to_bits() == x.to_bits();
    all.iter().find(same).map(|(_, name)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn float(x: f64) -> Expr {
        Expr::constant(&Const::F64(x)).expect("a number")
    }

    #[test]
    fn a_literal_is_given_its_type() {
        let third = Expr::arithmetic("/", &float(-1.0), &float(3.0));
        assert_eq!(third.typed("f32").text, "-1.0_f32 / 3.0");
        assert_eq!(float(1.0e-300).typed("f64").text, "1e-300_f64");
        assert_eq!(Expr::name("x").typed("f64").text, "x");
    }
}
