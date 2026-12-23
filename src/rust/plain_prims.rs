//! The built-ins of [`super::plain`].

use super::plain::Style;
use super::plain_expr::Expr;
use super::R;
use crate::det_math::RUNTIME_DET_MATH;
use crate::ir::Const;
use std::collections::BTreeSet;

/// The built-ins written, and the helpers they need.
pub(super) struct PrimCx<'a> {
    style: &'a Style,
    needs: BTreeSet<String>,
}

/// The built-ins that are one method of the float type.
const METHODS: [(&str, &str); 8] = [
    ("fma", "mul_add"),
    ("sqrt", "sqrt"),
    ("abs", "abs"),
    ("floor", "floor"),
    ("ceil", "ceil"),
    ("trunc", "trunc"),
    ("nearest", "round_ties_even"),
    ("is_finite", "is_finite"),
];

impl<'a> PrimCx<'a> {
    pub fn new(style: &'a Style) -> Self {
        PrimCx {
            style,
            needs: BTreeSet::new(),
        }
    }

    pub fn style(&self) -> &'a Style {
        self.style
    }

    /// Whether the argument at `k` may be written more than once.
    pub fn reads_twice(&self, name: &str, k: usize) -> bool {
        let bound = ["min_f", "max_f", "clamp_f", "relu_f"];
        name.starts_with("copysign_f") && k == 1
            || self.style.fixed_bounds && k < 2 && bound.iter().any(|b| name.starts_with(b))
    }

    pub fn call(&mut self, name: &str, args: &[Expr]) -> R<Expr> {
        let given: Vec<&Expr> = args.iter().collect();
        let (stem, ty) = name.rsplit_once('_').unwrap_or((name, ""));
        let bounds = self.style.fixed_bounds.then(|| fixed(stem, &given));
        if let Some(e) = bounds.flatten() {
            return Ok(e);
        }
        if let Some(theirs) = self.style.have.get(name) {
            return Ok(Expr::call(theirs, &given));
        }
        if let Some((_, method)) = METHODS.iter().find(|(n, _)| *n == stem) {
            return Ok(Expr::method(method, ty, &given));
        }
        if let Some(e) = short(stem, ty, &given) {
            return Ok(e);
        }
        if helper(name).is_none() {
            return Err(format!(
                "the built-in `{name}` cannot be written as plain Rust yet"
            ));
        }
        self.needs.insert(name.to_string());
        Ok(Expr::call(&format!("det_{name}"), &given))
    }

    /// The text of the helpers the calls need, and of those they need.
    pub fn helpers(&self) -> R<String> {
        let mut all: BTreeSet<String> = BTreeSet::new();
        let mut next: Vec<String> = self.needs.iter().cloned().collect();
        while let Some(name) = next.pop() {
            let text = helper(&name).ok_or_else(|| format!("no helper `{name}`"))?;
            if all.insert(name) {
                let mut rest = text;
                while let Some(at) = rest.find("det_") {
                    rest = &rest[at + 4..];
                    let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
                    next.push(rest[..end.unwrap_or(rest.len())].to_string());
                }
            }
        }
        Ok(all.iter().filter_map(|name| helper(name)).collect())
    }
}

/// The source of `det_NAME`, which starts at the start of a line and ends
/// with a `}` that ends its first line or stands at the start of one.
fn helper(name: &str) -> Option<&'static str> {
    let at = RUNTIME_DET_MATH.find(&format!("\nfn det_{name}("))? + 1;
    let text = &RUNTIME_DET_MATH[at..];
    let line = text.find('\n')?;
    let end = if text[..line].ends_with('}') {
        line + 1
    } else {
        text.find("\n}\n")? + 3
    };
    Some(&text[..end])
}

/// A sum in the order of the elements, from +0.
fn sum(zero: &str, xs: &Expr) -> Expr {
    let mut e = Expr::call("", &[xs]);
    e.text = format!("{}.iter().fold({zero}, |t, x| t + x)", xs.text);
    e
}

/// A built-in that is one short expression.
fn short(stem: &str, ty: &str, given: &[&Expr]) -> Option<Expr> {
    Some(match (stem, given) {
        ("int_to", [x]) => x.typed("i64").cast(ty),
        ("nat_to", [x]) => x.typed("u64").cast(ty),
        ("f64_to", [x]) if x.float.is_some_and(|x| (x as f32).is_finite()) => {
            let known = x.float.map(|x| Const::F32(x as f32))?;
            Expr::constant(&known)?
        }
        ("f64_to", [x]) => x.typed("f64").cast("f32"),
        ("f32_to", [x]) => Expr::call("f64::from", &[&x.typed("f32")]),
        ("copysign", [x, sign]) => copysign(ty, x, sign),
        // `wrapping_add` and the like: the end of the name is not a type.
        ("wrapping", [_, _]) => Expr::method(&format!("wrapping_{ty}"), "u64", given),
        ("sum", [xs]) if ty == "f32" => sum("0.0_f32", xs),
        ("sum", [xs]) if ty.is_empty() => sum("0.0_f64", xs),
        _ => return None,
    })
}

/// A NaN counts as positive.
fn copysign(ty: &str, x: &Expr, sign: &Expr) -> Expr {
    if sign.float.is_some_and(|s| !s.is_nan()) {
        return Expr::method("copysign", ty, &[x, sign]);
    }
    let mut known = sign.clone();
    known.text = format!("if {0}.is_nan() {{ 1.0 }} else {{ {0} }}", sign.text);
    Expr::method("copysign", ty, &[x, &known])
}

/// `min`, `max`, `clamp` and `relu` with constant bounds, as comparisons.
/// They give what the built-ins give for both zeros, and a NaN for a NaN.
fn fixed(stem: &str, args: &[&Expr]) -> Option<Expr> {
    let bound = |e: &Expr| e.float.filter(|x| !x.is_nan());
    match (stem, args) {
        ("relu", [x]) => Some(one("<= 0.0", "0.0", x)),
        ("min" | "max", [a, b]) => {
            let (x, c, value) = match (bound(a), bound(b)) {
                (None, Some(value)) => (a, b, value),
                (Some(value), None) => (b, a, value),
                _ => return None,
            };
            let test = if stem == "min" {
                above(value, c)
            } else {
                below(value, c)
            };
            Some(one(&test, &c.text, x))
        }
        ("clamp", [x, lo, hi]) => {
            let (low, high) = (bound(lo)?, bound(hi)?);
            if low >= high || bound(x).is_some() {
                return None;
            }
            let rest = one(&above(high, hi), &hi.text, x);
            let mut e = one(&below(low, lo), &lo.text, x);
            e.text = format!(
                "if {} {} {{\n{}\n}} else {}",
                x.text,
                below(low, lo),
                lo.text,
                rest.text
            );
            Some(e)
        }
        _ => None,
    }
}

/// The test for a value that `min` with the bound does not keep.
fn above(value: f64, c: &Expr) -> String {
    if value == 0.0 && value.is_sign_negative() {
        ">= 0.0".to_string()
    } else {
        format!("> {}", c.text)
    }
}

/// The test for a value that `max` with the bound does not keep.
fn below(value: f64, c: &Expr) -> String {
    if value == 0.0 && value.is_sign_positive() {
        "<= 0.0".to_string()
    } else {
        format!("< {}", c.text)
    }
}

/// `if x TEST { bound } else { x }`.
fn one(test: &str, bound: &str, x: &Expr) -> Expr {
    let mut cond = x.clone();
    cond.text = format!("{} {test}", x.text);
    let mut e = Expr::choice(
        &cond,
        &format!("{bound}\n"),
        &format!("{}\n", x.text),
        false,
    );
    e.panics = false;
    e
}
