//! Pure algebraic & structural simplification helpers for `src/vc.rs`.

use super::{both, rel, Prop, Term, Val};
use std::collections::BTreeSet;

pub(super) fn fields_eq_prop(fa: &[Val], fb: &[Val]) -> Option<Prop> {
    let mut acc: Option<Prop> = None;
    for (va, vb) in fa.iter().zip(fb.iter()) {
        let step = match (va, vb) {
            (Val::Whole(x), Val::Whole(y)) => {
                if let (Some(xl), Some(yl)) = (x.lit, y.lit) {
                    if xl != yl {
                        return Some(Prop {
                            text: "((1 : Int) = (0 : Int))".to_string(),
                            vars: BTreeSet::new(),
                        });
                    }
                    continue;
                }
                if x.text == y.text {
                    continue;
                }
                rel(x, "=", y)
            }
            (Val::Bool(p), Val::Bool(q)) => {
                if p.text == q.text {
                    continue;
                }
                both(p, "<->", q)
            }
            (Val::Fields(sa), Val::Fields(sb)) if sa.len() == sb.len() => fields_eq_prop(sa, sb)?,
            (Val::Variant(ta, sa), Val::Variant(tb, sb)) => {
                if ta != tb {
                    return Some(Prop {
                        text: "((1 : Int) = (0 : Int))".to_string(),
                        vars: BTreeSet::new(),
                    });
                }
                if sa.len() != sb.len() {
                    return None;
                }
                fields_eq_prop(sa, sb)?
            }
            _ => return None,
        };
        acc = Some(match acc {
            Some(prev) => both(&prev, r"/\", &step),
            None => step,
        });
    }
    Some(acc.unwrap_or_else(|| Prop {
        text: "((0 : Int) = (0 : Int))".to_string(),
        vars: BTreeSet::new(),
    }))
}

pub(super) fn strip_neg(t: &Term) -> Option<Term> {
    let inner = t
        .text
        .strip_prefix("((0 : Int) - ")
        .and_then(|s| s.strip_suffix(')'))?;
    parens_balanced(inner).then(|| Term {
        text: inner.to_string(),
        lit: None,
        vars: t.vars.clone(),
    })
}

pub(super) fn canonical_neg(t: &Term) -> Term {
    strip_neg(t).unwrap_or_else(|| Term {
        text: format!("((0 : Int) - {})", t.text),
        lit: None,
        vars: t.vars.clone(),
    })
}

pub(super) fn parens_balanced(s: &str) -> bool {
    let mut depth = 0i32;
    for b in s.bytes() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

pub(super) fn split_const_offset(expr: &Term) -> Option<(&str, i128)> {
    let body = expr.text.strip_prefix('(')?.strip_suffix(" : Int))")?;
    for (sep, sign) in [(" + (", 1i128), (" - (", -1i128)] {
        if let Some(pos) = body.rfind(sep) {
            let base = &body[..pos];
            let num_s = &body[pos + sep.len()..];
            if parens_balanced(base) {
                if let Ok(k) = num_s.parse::<i128>() {
                    return k.checked_mul(sign).map(|off| (base, off));
                }
            }
        }
    }
    None
}

pub(super) fn combine_const_offset(x: &Term, sign_y: i128, y: &Term) -> Option<Term> {
    let c2 = y.lit?.checked_mul(sign_y)?;
    let (base, c1) = split_const_offset(x)?;
    let net = c1.checked_add(c2)?;
    let text = if net == 0 {
        base.to_string()
    } else if net > 0 {
        format!("({base} + ({net} : Int))")
    } else {
        let abs_n = net.checked_neg()?;
        format!("({base} - ({abs_n} : Int))")
    };
    Some(Term {
        text,
        lit: None,
        vars: x.vars.clone(),
    })
}

pub(super) fn split_const_mul(expr: &Term) -> Option<(&str, i128)> {
    let body = expr.text.strip_prefix('(')?.strip_suffix(')')?;
    if let Some(pos) = body.rfind(" * (") {
        let base = &body[..pos];
        let num_s = body[pos + 4..].strip_suffix(" : Int)")?;
        if parens_balanced(base) {
            if let Ok(k) = num_s.parse::<i128>() {
                return Some((base, k));
            }
        }
    }
    if let Some(pos) = body.find(" : Int) * ") {
        let num_s = body[..pos].strip_prefix('(')?;
        let base = &body[pos + 10..];
        if parens_balanced(base) {
            if let Ok(k) = num_s.parse::<i128>() {
                return Some((base, k));
            }
        }
    }
    None
}

pub(super) fn combine_const_mul(x: &Term, y: &Term) -> Option<Term> {
    let c2 = y.lit?;
    let (base, c1) = split_const_mul(x)?;
    let prod = c1.checked_mul(c2)?;
    let text = if prod == 0 {
        "(0 : Int)".to_string()
    } else if prod == 1 {
        base.to_string()
    } else if prod == -1 {
        format!("((0 : Int) - {base})")
    } else {
        format!("({base} * ({prod} : Int))")
    };
    Some(Term {
        text,
        lit: (prod == 0).then_some(0),
        vars: if prod == 0 {
            BTreeSet::new()
        } else {
            x.vars.clone()
        },
    })
}

pub(super) fn cancel_bin(expr: &Term, op: &str, rhs: &Term) -> Option<Term> {
    let suffix = format!(" {op} {})", rhs.text);
    let inner = expr.text.strip_prefix('(')?.strip_suffix(&suffix)?;
    parens_balanced(inner).then(|| Term {
        text: inner.to_string(),
        lit: None,
        vars: expr.vars.clone(),
    })
}

pub(super) fn cancel_bin_left(expr: &Term, op: &str, lhs: &Term) -> Option<Term> {
    let prefix = format!("({} {op} ", lhs.text);
    let inner = expr.text.strip_prefix(&prefix)?.strip_suffix(')')?;
    parens_balanced(inner).then(|| Term {
        text: inner.to_string(),
        lit: None,
        vars: expr.vars.clone(),
    })
}

fn term_coeff(t: &Term) -> (&str, i128) {
    if let Some((base, k)) = split_const_mul(t) {
        return (base, k);
    }
    if let Some(inner) = t
        .text
        .strip_prefix("((0 : Int) - ")
        .and_then(|s| s.strip_suffix(')'))
    {
        if parens_balanced(inner) {
            return (inner, -1);
        }
    }
    (t.text.as_str(), 1)
}

pub(super) fn combine_like_terms(x: &Term, sign_y: i128, y: &Term) -> Option<Term> {
    if x.lit.is_some() || y.lit.is_some() {
        return None;
    }
    let (bx, cx) = term_coeff(x);
    let (by, cy) = term_coeff(y);
    if bx != by {
        return None;
    }
    let net = cx.checked_add(cy.checked_mul(sign_y)?)?;
    let (text, lit, vars) = match net {
        0 => ("(0 : Int)".to_string(), Some(0), BTreeSet::new()),
        1 => (bx.to_string(), None, x.vars.clone()),
        -1 => (format!("((0 : Int) - {bx})"), None, x.vars.clone()),
        k => (format!("({bx} * ({k} : Int))"), None, x.vars.clone()),
    };
    Some(Term { text, lit, vars })
}
