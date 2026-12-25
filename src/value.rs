//! The values a program computes, as the interpreter holds them.
//!
//! Values are immutable and shared by reference count. Nothing here
//! recurses over a value: a program can build one of any height in a
//! loop, so dropping, comparing and printing each keep a work list.

use crate::agg::AggRc;
use crate::code::Prim;
use crate::types::{Ty, TypeDef, TypeDefBody};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// The layout is fixed for the machine code of `jit`: the tag in the
/// first eight bytes, then the value.
#[derive(Clone)]
#[repr(C, u64)]
pub(crate) enum Value {
    Int(i64) = 0,
    Nat(u64) = 1,
    F64(f64) = 2,
    F32(f32) = 3,
    Bool(bool) = 4,
    Str(Rc<str>),
    /// A tuple, a record (fields in the order declared) or a vector.
    Agg(AggRc),
    /// A variant, by its index in its type, with its fields.
    Variant(u32, AggRc) = 7,
    Fn(Rc<FnVal>),
}

/// The tags of the values without a reference count: no other value
/// has a tag this low.
#[cfg(all(
    any(target_arch = "x86_64", target_arch = "aarch64"),
    target_os = "linux"
))]
impl Value {
    pub(crate) const TAG_INT: u8 = 0;
    pub(crate) const TAG_NAT: u8 = 1;
    pub(crate) const TAG_F64: u8 = 2;
    pub(crate) const TAG_F32: u8 = 3;
    pub(crate) const TAG_BOOL: u8 = 4;
    /// The tag of a tuple, a record or a vector.
    pub(crate) const TAG_AGG: u8 = 6;
    /// The tag of a tagged enum variant.
    pub(crate) const TAG_VARIANT: u8 = 7;
}

/// The values held by another value.
#[derive(Clone, Default)]
pub(crate) struct Items(pub Vec<Value>);

impl std::ops::Deref for Items {
    type Target = [Value];
    fn deref(&self) -> &[Value] {
        &self.0
    }
}

#[derive(Clone)]
pub(crate) struct FnVal {
    pub target: Target,
    /// The values captured: the first arguments of the target.
    pub caps: Items,
}

#[derive(Clone, Copy)]
pub(crate) enum Target {
    /// A function of the program, by index.
    Fn(u32),
    Prim(Prim),
}

impl Value {
    pub fn agg(items: Vec<Value>) -> Value {
        Value::Agg(AggRc::new(items))
    }

    /// Writes over this value. Most registers hold a number when they
    /// are written, and those have nothing to free: the test for it is
    /// here and not behind a call.
    #[inline(always)]
    pub(crate) fn put(&mut self, new: Value) {
        if self.counts_nothing() {
            std::mem::forget(std::mem::replace(self, new));
        } else {
            *self = new;
        }
    }

    /// Whether this is a number or a `Bool`.
    #[inline]
    fn counts_nothing(&self) -> bool {
        use Value::{Bool, Int, Nat, F32, F64};
        matches!(self, Int(_) | Nat(_) | F64(_) | F32(_) | Bool(_))
    }

    /// Moves the values this one holds to `work`, when no other value
    /// shares them.
    fn empty_into(&mut self, work: &mut Vec<Value>) {
        match self {
            Value::Agg(agg) | Value::Variant(_, agg) => agg.empty_into(work),
            Value::Fn(rc) => {
                if let Some(f) = Rc::get_mut(rc) {
                    work.append(&mut f.caps.0);
                }
            }
            _ => {}
        }
    }

    /// Whether this holds values that go when it does.
    pub(crate) fn holds_alone(&self) -> bool {
        match self {
            Value::Agg(agg) | Value::Variant(_, agg) => agg.strong_count() == 1,
            Value::Fn(f) => Rc::strong_count(f) == 1,
            _ => false,
        }
    }
}

/// Frees a value of any height without recursion: the values held are
/// moved to a work list before their holder is freed.
impl Drop for Items {
    fn drop(&mut self) {
        if !self.0.iter().any(Value::holds_alone) {
            return;
        }
        let mut work = std::mem::take(&mut self.0);
        while let Some(mut value) = work.pop() {
            value.empty_into(&mut work);
        }
    }
}

/// `a == b` for two values of one type the checker allows `==` on.
/// Floats compare as IEEE 754 says: a NaN equals nothing. `None` when the
/// two are not values of one such type.
pub(crate) fn equal(a: &Value, b: &Value) -> Option<bool> {
    let mut work = vec![(a, b)];
    while let Some(pair) = work.pop() {
        let same = match pair {
            (Value::Int(x), Value::Int(y)) => x == y,
            (Value::Nat(x), Value::Nat(y)) => x == y,
            (Value::F64(x), Value::F64(y)) => x == y,
            (Value::F32(x), Value::F32(y)) => x == y,
            (Value::Bool(x), Value::Bool(y)) => x == y,
            (Value::Str(x), Value::Str(y)) => x == y,
            (Value::Agg(x), Value::Agg(y)) => {
                work.extend(x.iter().zip(y.iter()));
                x.len() == y.len()
            }
            (Value::Variant(i, x), Value::Variant(j, y)) => {
                // Two values of one variant have the same number of fields.
                if i == j {
                    work.extend(x.as_slice().iter().zip(y.as_slice()));
                }
                i == j
            }
            _ => return None,
        };
        if !same {
            return Some(false);
        }
    }
    Some(true)
}

/// A piece of the text still to be written.
enum Piece<'a> {
    /// A value, its type, and whether it stands as an argument of a
    /// variant.
    Val(&'a Value, Ty, bool),
    Text(&'static str),
    Name(String),
}

/// The canonical text of a value of type `ty`: the text every back end
/// prints for a result.
///
/// - `Int` and `Nat` in decimal; `f64` as the shortest decimal that reads
///   back to the same bits, always with a `.` or an exponent, and `NaN`,
///   `inf`, `-inf`.
/// - A string in double quotes, with `\"`, `\\`, `\n`, `\t`, `\r`, and
///   `\u{..}` for the other control characters.
/// - `[a, b]`, `(a, b)`, `{x := a, y := b}`, `Circle 2.0`; an argument of
///   a variant is in parentheses when it has arguments itself or starts
///   with `-`.
/// - `<secret>` for a `secret` value and `<fn>` for a function.
pub(crate) fn show(value: &Value, ty: &Ty, types: &BTreeMap<String, TypeDef>) -> String {
    let mut out = String::new();
    let mut work = vec![Piece::Val(value, ty.clone(), false)];
    while let Some(piece) = work.pop() {
        match piece {
            Piece::Text(s) => out.push_str(s),
            Piece::Name(s) => out.push_str(&s),
            Piece::Val(v, ty, arg) => {
                let mut parts = Vec::new();
                one(v, &ty, arg, types, &mut parts);
                work.extend(parts.into_iter().rev());
            }
        }
    }
    out
}

fn wrapped(text: String, wrap: bool) -> String {
    if wrap {
        format!("({text})")
    } else {
        text
    }
}

/// The pieces of one value, in order.
fn one<'a>(
    v: &'a Value,
    ty: &Ty,
    arg: bool,
    types: &BTreeMap<String, TypeDef>,
    parts: &mut Vec<Piece<'a>>,
) {
    let text = match (ty, v) {
        (Ty::Secret(_), _) => "<secret>".to_string(),
        (Ty::Fn(..), _) => "<fn>".to_string(),
        (Ty::Int, Value::Int(n)) => wrapped(n.to_string(), arg && *n < 0),
        (Ty::Nat | Ty::Fin(_), Value::Nat(n)) => n.to_string(),
        (Ty::F64, Value::F64(x)) => wrapped(format!("{x:?}"), arg && minus(*x)),
        (Ty::F32, Value::F32(x)) => wrapped(format!("{x:?}"), arg && minus((*x).into())),
        (Ty::Bool, Value::Bool(b)) => b.to_string(),
        (Ty::Str, Value::Str(s)) => quoted(s),
        (Ty::Vec(elem, _), Value::Agg(items)) => {
            let tys = vec![(None, (**elem).clone()); items.len()];
            return listed("[", "]", items.as_slice(), tys, parts);
        }
        (Ty::Tuple(tys), Value::Agg(items)) if tys.len() == items.len() => {
            let tys = tys.iter().map(|t| (None, t.clone())).collect();
            return listed("(", ")", items.as_slice(), tys, parts);
        }
        (Ty::Named(name, args), _) => return named(v, name, args, arg, types, parts),
        _ => "<?>".to_string(),
    };
    parts.push(Piece::Name(text));
}

/// `open a, b close`, each item after its field name if it has one.
fn listed<'a>(
    open: &'static str,
    close: &'static str,
    items: &'a [Value],
    tys: Vec<(Option<&str>, Ty)>,
    parts: &mut Vec<Piece<'a>>,
) {
    parts.push(Piece::Text(open));
    for (i, (item, (field, ty))) in items.iter().zip(tys).enumerate() {
        if i > 0 {
            parts.push(Piece::Text(", "));
        }
        if let Some(field) = field {
            parts.push(Piece::Name(format!("{field} := ")));
        }
        parts.push(Piece::Val(item, ty, false));
    }
    parts.push(Piece::Text(close));
}

/// A value of a declared type.
fn named<'a>(
    v: &'a Value,
    name: &str,
    args: &[Ty],
    arg: bool,
    types: &BTreeMap<String, TypeDef>,
    parts: &mut Vec<Piece<'a>>,
) {
    let Some(def) = types.get(name) else {
        return parts.push(Piece::Text("<?>"));
    };
    let by_name: HashMap<String, Ty> = def.params.iter().cloned().zip(args.to_vec()).collect();
    let of = |t: &Ty| t.subst(&by_name, &HashMap::new());
    match (&def.body, v) {
        (TypeDefBody::Record(fields), Value::Agg(items)) if fields.len() == items.len() => {
            let tys = fields.iter().map(|(f, t)| (Some(f.as_str()), of(t)));
            listed("{", "}", items.as_slice(), tys.collect(), parts);
        }
        (TypeDefBody::Variants(variants), Value::Variant(index, items)) => {
            let Some((variant, tys)) = variants.get(*index as usize) else {
                return parts.push(Piece::Text("<?>"));
            };
            let wrap = arg && !items.is_empty();
            if wrap {
                parts.push(Piece::Text("("));
            }
            parts.push(Piece::Name(variant.clone()));
            for (item, ty) in items.iter().zip(tys) {
                parts.push(Piece::Text(" "));
                parts.push(Piece::Val(item, of(ty), true));
            }
            if wrap {
                parts.push(Piece::Text(")"));
            }
        }
        _ => parts.push(Piece::Text("<?>")),
    }
}

/// Whether it is written with a `-`: a NaN has none, whatever its bits.
fn minus(x: f64) -> bool {
    x.is_sign_negative() && !x.is_nan()
}

fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{{{:x}}}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested(height: usize) -> Value {
        let mut v = Value::Variant(0, AggRc::new(Vec::new()));
        for _ in 0..height {
            v = Value::Variant(1, AggRc::new(vec![Value::Int(1), v]));
        }
        v
    }

    fn list_types() -> BTreeMap<String, TypeDef> {
        let list = TypeDef {
            params: Vec::new(),
            body: TypeDefBody::Variants(vec![
                ("Nil".to_string(), Vec::new()),
                (
                    "Cons".to_string(),
                    vec![Ty::Int, Ty::Named("L".to_string(), Vec::new())],
                ),
            ]),
        };
        BTreeMap::from([("L".to_string(), list)])
    }

    /// A value a million high is compared, printed and freed on an
    /// ordinary stack.
    #[test]
    fn a_tall_value_is_compared_printed_and_freed_without_recursion() {
        let (a, b) = (nested(1_000_000), nested(1_000_000));
        assert_eq!(equal(&a, &b), Some(true));
        assert_eq!(equal(&a, &nested(999_999)), Some(false));
        let text = show(&a, &Ty::Named("L".to_string(), Vec::new()), &list_types());
        assert!(text.starts_with("Cons 1 (Cons 1 (Cons 1 ("));
        assert!(text.contains("(Cons 1 Nil)") && text.ends_with("))))"));
        assert_eq!(text.len(), 9 * 999_999 + 10);
        // A value shared with another holder is left to that holder.
        let shared = nested(3);
        let holder = Value::agg(vec![shared.clone(), shared.clone()]);
        drop(holder);
        assert_eq!(equal(&shared, &nested(3)), Some(true));
        // A function value frees what it captured the same way.
        let f = Value::Fn(Rc::new(FnVal {
            target: Target::Fn(0),
            caps: Items(vec![nested(1_000_000)]),
        }));
        drop(Value::agg(vec![f]));
    }

    #[test]
    fn equality_by_kind() {
        let s = |t: &str| Value::Str(Rc::from(t));
        assert_eq!(equal(&Value::Nat(1), &Value::Nat(1)), Some(true));
        assert_eq!(equal(&Value::Bool(true), &Value::Bool(false)), Some(false));
        assert_eq!(equal(&s("a"), &s("a")), Some(true));
        assert_eq!(
            equal(&Value::F64(f64::NAN), &Value::F64(f64::NAN)),
            Some(false)
        );
        assert_eq!(equal(&Value::F64(0.0), &Value::F64(-0.0)), Some(true));
        let (short, long) = (
            Value::agg(vec![Value::Int(1)]),
            Value::agg(vec![Value::Int(1), Value::Int(2)]),
        );
        assert_eq!(equal(&short, &long), Some(false));
        assert_eq!(equal(&nested(1), &nested(0)), Some(false));
        // Not values of one type, or of a type without `==`.
        assert_eq!(equal(&Value::Int(1), &Value::Nat(1)), None);
        let f = Value::Fn(Rc::new(FnVal {
            target: Target::Prim(Prim::Sum),
            caps: Items::default(),
        }));
        assert_eq!(equal(&f, &f.clone()), None);
    }

    #[test]
    fn text_of_a_value_that_does_not_fit_its_type() {
        let types = list_types();
        let l = Ty::Named("L".to_string(), Vec::new());
        assert_eq!(show(&Value::Int(1), &Ty::Nat, &types), "<?>");
        assert_eq!(show(&Value::Int(1), &l, &types), "<?>");
        let none = Ty::Named("Gone".to_string(), Vec::new());
        assert_eq!(show(&Value::Int(1), &none, &types), "<?>");
        let third = Value::Variant(2, AggRc::new(Vec::new()));
        assert_eq!(show(&third, &l, &types), "<?>");
        assert_eq!(
            show(&Value::agg(Vec::new()), &Ty::Param("a".into()), &types),
            "<?>"
        );
    }

    #[test]
    fn strings_are_quoted() {
        assert_eq!(
            quoted("a\"b\\c\n\t\r\u{1}\u{7f}é"),
            "\"a\\\"b\\\\c\\n\\t\\r\\u{1}\\u{7f}é\""
        );
    }
}
