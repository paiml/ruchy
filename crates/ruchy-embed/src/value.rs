//! Zero-dependency value representation, verdicts, and host ABI traits.

use std::collections::BTreeMap;
use std::fmt;

/// Reason why a script evaluation failed closed instead of producing a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnmeasuredReason {
    FuelExhausted,
    MemoryLimitExceeded,
    OutputLimitExceeded,
    NonTotalCall(String),
    ParseError(String),
    TypeError(String),
    EffectViolation(String),
    RuntimeError(String),
}

impl fmt::Display for UnmeasuredReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FuelExhausted => f.write_str("fuel exhausted"),
            Self::MemoryLimitExceeded => f.write_str("memory limit exceeded"),
            Self::OutputLimitExceeded => f.write_str("output limit exceeded"),
            Self::NonTotalCall(msg) => write!(f, "non-total call: {msg}"),
            Self::ParseError(msg) => write!(f, "parse error: {msg}"),
            Self::TypeError(msg) => write!(f, "type error: {msg}"),
            Self::EffectViolation(msg) => write!(f, "effect violation: {msg}"),
            Self::RuntimeError(msg) => write!(f, "runtime error: {msg}"),
        }
    }
}

impl std::error::Error for UnmeasuredReason {}

/// Fail-closed check/decision outcome returned by embedded Ruchy scripts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Fail(String),
    Unmeasured(UnmeasuredReason),
}

impl Verdict {
    pub fn is_pass(&self) -> bool {
        matches!(self, Self::Pass)
    }
}

/// Runtime value exchanged across the zero-dependency `ruchy-embed` host ABI.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Unit,
    Bool(bool),
    Int(i64),
    Nat(u64),
    F64(f64),
    Str(String),
    Vec(Vec<Value>),
    Map(BTreeMap<String, Value>),
    Record(String, BTreeMap<String, Value>),
    Variant(String, Vec<Value>),
    Verdict(Verdict),
}

impl Value {
    /// Human-readable type tag for diagnostics.
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Unit => "Unit",
            Self::Bool(_) => "Bool",
            Self::Int(_) => "Int",
            Self::Nat(_) => "Nat",
            Self::F64(_) => "F64",
            Self::Str(_) => "Str",
            Self::Vec(_) => "Vec",
            Self::Map(_) => "Map",
            Self::Record(_, _) => "Record",
            Self::Variant(_, _) => "Variant",
            Self::Verdict(_) => "Verdict",
        }
    }

    /// Approximate heap + inline footprint in bytes for deterministic memory fuel.
    pub fn approx_bytes(&self) -> usize {
        let base = std::mem::size_of::<Value>();
        match self {
            Self::Unit | Self::Bool(_) | Self::Int(_) | Self::Nat(_) | Self::F64(_) => base,
            Self::Str(s) => base.saturating_add(s.len()),
            Self::Vec(items) => items
                .iter()
                .fold(base, |acc, v| acc.saturating_add(v.approx_bytes())),
            Self::Map(entries) => entries.iter().fold(base, |acc, (k, v)| {
                acc.saturating_add(k.len()).saturating_add(v.approx_bytes())
            }),
            Self::Record(name, fields) => fields
                .iter()
                .fold(base.saturating_add(name.len()), |acc, (k, v)| {
                    acc.saturating_add(k.len()).saturating_add(v.approx_bytes())
                }),
            Self::Variant(tag, args) => {
                args.iter().fold(base.saturating_add(tag.len()), |acc, v| {
                    acc.saturating_add(v.approx_bytes())
                })
            }
            Self::Verdict(v) => match v {
                Verdict::Pass => base,
                Verdict::Fail(msg) => base.saturating_add(msg.len()),
                Verdict::Unmeasured(reason) => base.saturating_add(reason.to_string().len()),
            },
        }
    }
}

/// Convert a `ruchy_embed::Value` into a typed Rust value without serde/JSON.
pub trait FromRuchyValue: Sized {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason>;
}

/// Convert a typed Rust value into a `ruchy_embed::Value` without serde/JSON.
pub trait IntoRuchyValue {
    fn into_ruchy_value(self) -> Value;
}

fn type_mismatch(expected: &str, got: &Value) -> UnmeasuredReason {
    UnmeasuredReason::TypeError(format!("expected {expected}, got {}", got.type_name()))
}

impl FromRuchyValue for Value {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        Ok(value)
    }
}

impl IntoRuchyValue for Value {
    fn into_ruchy_value(self) -> Value {
        self
    }
}

impl FromRuchyValue for () {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        match value {
            Value::Unit => Ok(()),
            other => Err(type_mismatch("Unit", &other)),
        }
    }
}

impl IntoRuchyValue for () {
    fn into_ruchy_value(self) -> Value {
        Value::Unit
    }
}

impl FromRuchyValue for bool {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        match value {
            Value::Bool(b) => Ok(b),
            other => Err(type_mismatch("Bool", &other)),
        }
    }
}

impl IntoRuchyValue for bool {
    fn into_ruchy_value(self) -> Value {
        Value::Bool(self)
    }
}

impl FromRuchyValue for i64 {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        match value {
            Value::Int(n) => Ok(n),
            Value::Nat(n) => i64::try_from(n)
                .map_err(|_| UnmeasuredReason::TypeError(format!("Nat {n} overflows i64"))),
            other => Err(type_mismatch("Int", &other)),
        }
    }
}

impl IntoRuchyValue for i64 {
    fn into_ruchy_value(self) -> Value {
        Value::Int(self)
    }
}

impl FromRuchyValue for i32 {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        let n = i64::from_ruchy_value(value)?;
        i32::try_from(n).map_err(|_| UnmeasuredReason::TypeError(format!("Int {n} overflows i32")))
    }
}

impl IntoRuchyValue for i32 {
    fn into_ruchy_value(self) -> Value {
        Value::Int(i64::from(self))
    }
}

impl FromRuchyValue for u64 {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        match value {
            Value::Nat(n) => Ok(n),
            Value::Int(n) => u64::try_from(n)
                .map_err(|_| UnmeasuredReason::TypeError(format!("Int {n} cannot convert to u64"))),
            other => Err(type_mismatch("Nat", &other)),
        }
    }
}

impl IntoRuchyValue for u64 {
    fn into_ruchy_value(self) -> Value {
        Value::Nat(self)
    }
}

impl FromRuchyValue for u32 {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        let n = u64::from_ruchy_value(value)?;
        u32::try_from(n).map_err(|_| UnmeasuredReason::TypeError(format!("Nat {n} overflows u32")))
    }
}

impl IntoRuchyValue for u32 {
    fn into_ruchy_value(self) -> Value {
        Value::Nat(u64::from(self))
    }
}

impl FromRuchyValue for usize {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        let n = u64::from_ruchy_value(value)?;
        usize::try_from(n)
            .map_err(|_| UnmeasuredReason::TypeError(format!("Nat {n} overflows usize")))
    }
}

impl IntoRuchyValue for usize {
    fn into_ruchy_value(self) -> Value {
        Value::Nat(self as u64)
    }
}

impl FromRuchyValue for f64 {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        match value {
            Value::F64(x) => Ok(x),
            other => Err(type_mismatch("F64", &other)),
        }
    }
}

impl IntoRuchyValue for f64 {
    fn into_ruchy_value(self) -> Value {
        Value::F64(self)
    }
}

impl FromRuchyValue for String {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        match value {
            Value::Str(s) => Ok(s),
            other => Err(type_mismatch("Str", &other)),
        }
    }
}

impl IntoRuchyValue for String {
    fn into_ruchy_value(self) -> Value {
        Value::Str(self)
    }
}

impl IntoRuchyValue for &str {
    fn into_ruchy_value(self) -> Value {
        Value::Str(self.to_owned())
    }
}

impl<T: FromRuchyValue> FromRuchyValue for Vec<T> {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        match value {
            Value::Vec(items) => items.into_iter().map(T::from_ruchy_value).collect(),
            other => Err(type_mismatch("Vec", &other)),
        }
    }
}

impl<T: IntoRuchyValue> IntoRuchyValue for Vec<T> {
    fn into_ruchy_value(self) -> Value {
        Value::Vec(self.into_iter().map(T::into_ruchy_value).collect())
    }
}

impl<T: FromRuchyValue> FromRuchyValue for BTreeMap<String, T> {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        match value {
            Value::Map(entries) | Value::Record(_, entries) => entries
                .into_iter()
                .map(|(k, v)| Ok((k, T::from_ruchy_value(v)?)))
                .collect(),
            other => Err(type_mismatch("Map", &other)),
        }
    }
}

impl<T: IntoRuchyValue> IntoRuchyValue for BTreeMap<String, T> {
    fn into_ruchy_value(self) -> Value {
        Value::Map(
            self.into_iter()
                .map(|(k, v)| (k, v.into_ruchy_value()))
                .collect(),
        )
    }
}

impl<T: FromRuchyValue> FromRuchyValue for Option<T> {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        match value {
            Value::Variant(tag, args) if tag == "None" && args.is_empty() => Ok(None),
            Value::Variant(tag, mut args) if tag == "Some" && args.len() == 1 => {
                Ok(Some(T::from_ruchy_value(args.remove(0))?))
            }
            other => Err(type_mismatch("Option", &other)),
        }
    }
}

impl<T: IntoRuchyValue> IntoRuchyValue for Option<T> {
    fn into_ruchy_value(self) -> Value {
        match self {
            None => Value::Variant("None".to_owned(), Vec::new()),
            Some(v) => Value::Variant("Some".to_owned(), vec![v.into_ruchy_value()]),
        }
    }
}

impl FromRuchyValue for Verdict {
    fn from_ruchy_value(value: Value) -> Result<Self, UnmeasuredReason> {
        match value {
            Value::Verdict(v) => Ok(v),
            Value::Variant(tag, mut args) => match (tag.as_str(), args.len()) {
                ("Pass", 0) => Ok(Verdict::Pass),
                ("Fail", 1) => Ok(Verdict::Fail(String::from_ruchy_value(args.remove(0))?)),
                ("Unmeasured", 1) => Ok(Verdict::Unmeasured(UnmeasuredReason::RuntimeError(
                    String::from_ruchy_value(args.remove(0))?,
                ))),
                _ => Err(UnmeasuredReason::TypeError(format!(
                    "expected Verdict, got Variant({tag})"
                ))),
            },
            other => Err(type_mismatch("Verdict", &other)),
        }
    }
}

impl IntoRuchyValue for Verdict {
    fn into_ruchy_value(self) -> Value {
        Value::Verdict(self)
    }
}
