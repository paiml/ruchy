//! MCP: the functions marked `tool`, served over JSON-RPC, on the
//! standard library alone.
//!
//! What is here: the rule for the types of a tool, the JSON Schema of
//! each tool, the reading of JSON arguments into values and of a result
//! back into JSON, the answers to `initialize`, `ping`, `tools/list` and
//! `tools/call`, and the stdio transport (one message a line).
//!
//! How a type is written in JSON:
//!
//! - `Int`, `Nat`: a whole number in the range of the type. A number
//!   written with a fraction or an exponent is refused, `1.0` too.
//! - `f64`, `f32`: a number. A result that is not finite has no JSON
//!   form, and the call fails.
//! - `Bool`, `Str`: `true`/`false`, a string.
//! - `Vec T n`: an array, of exactly `n` items when `n` is a number.
//!   When `n` is a size name, every vector of that size in the
//!   arguments of one call must have the same length: the checker
//!   took that for granted, so it is checked here.
//! - A tuple: an array with one item for each part.
//! - A record: an object with exactly its fields.
//! - A variant: `{"tag": "Name"}`, or `{"tag": "Name", "args": [..]}`
//!   when it has fields.
//! - `Result T E` as the type a tool gives: `T` is the result, and an
//!   `Err` is a JSON-RPC error whose code is `ERR_FIRST` less the
//!   place of the variant of `E` (or `ERR_FIRST` when `E` is no sum
//!   type), with the value in `data.error`.
//!
//! Each call runs from a fresh start. A fault is the error `FAULT`.
//! What a tool prints comes back as text before the result.
//!
//! Not done here: the HTTP transport, and a ruchy program calling a
//! tool.

use crate::agg::AggRc;
use crate::ir::Module;
use crate::json::{self, Json};
use crate::typed::TFn;
use crate::types::{Size, Ty, TypeDef, TypeDefBody};
use crate::value::Value;
use crate::vm::{Engine, Fault, Ready};
use crate::Error;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, Write};
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};

type Types = BTreeMap<String, TypeDef>;

/// The message is not JSON.
pub const PARSE: i64 = -32700;
/// The message is not a request of JSON-RPC 2.0.
pub const INVALID: i64 = -32600;
pub const NO_METHOD: i64 = -32601;
/// No such tool, or arguments that are not values of its parameters.
pub const BAD_PARAMS: i64 = -32602;
/// The result of the tool has no JSON form.
pub const NO_FORM: i64 = -32603;
/// The tool faulted.
pub const FAULT: i64 = -32000;
/// The tool gave the first variant of its error type; the next
/// variants follow downwards.
pub const ERR_FIRST: i64 = -32001;
/// The last code a variant can have, so the most variants an error
/// type of a tool can have is 99.
const ERR_LAST: i64 = -32099;

/// The longest message read, in bytes.
pub const MAX_MESSAGE: usize = 4 << 20;
/// The most a tool can print in one call, in bytes; past it `print`
/// fails.
pub const MAX_PRINTED: usize = 1 << 20;
/// The most declared types one tool can reach.
const MAX_TYPES: usize = 256;

/// How many objects of an answer a result is inside (the answer, its
/// `result`, and `structuredContent`), and the value of an error too
/// (the answer, its `error`, and `data`).
const INSIDE: u32 = 3;

const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// A function served as a tool.
#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub name: String,
    pub params: Vec<(String, Ty)>,
    pub ret: Ty,
    pub pure: bool,
}

/// The fields or variants of a declared type at these arguments.
fn opened(name: &str, args: &[Ty], types: &Types) -> Option<TypeDefBody> {
    let def = types.get(name)?;
    let by_name: HashMap<String, Ty> = def.params.iter().cloned().zip(args.to_vec()).collect();
    let of = |t: &Ty| t.subst(&by_name, &HashMap::new());
    Some(match &def.body {
        TypeDefBody::Record(fields) => {
            TypeDefBody::Record(fields.iter().map(|(n, t)| (n.clone(), of(t))).collect())
        }
        TypeDefBody::Variants(variants) => {
            let fields = |ts: &Vec<Ty>| ts.iter().map(of).collect();
            TypeDefBody::Variants(
                variants
                    .iter()
                    .map(|(n, ts)| (n.clone(), fields(ts)))
                    .collect(),
            )
        }
    })
}

/// `T` and `E` of a `Result T E`.
fn result_of(ret: &Ty) -> Option<(&Ty, &Ty)> {
    match ret {
        Ty::Named(name, args) if name == "Result" && args.len() == 2 => Some((&args[0], &args[1])),
        _ => None,
    }
}

/// Looks through a type for what a tool cannot take or give.
struct Served<'a> {
    types: &'a Types,
    /// The declared types looked into, as written.
    seen: Vec<String>,
}

impl Served<'_> {
    /// `inside` a declared type a size name has nothing to stand for.
    fn ty(&mut self, ty: &Ty, inside: bool) -> Result<(), &'static str> {
        match ty {
            Ty::Int | Ty::Nat | Ty::F64 | Ty::F32 | Ty::Bool | Ty::Str => Ok(()),
            Ty::Secret(_) => Err("a `secret` value"),
            // One from outside would be a place no check has held.
            Ty::Fin(_) => Err("a `Fin` value"),
            Ty::Fn(..) => Err("a function"),
            Ty::Param(_) | Ty::Var(_) | Ty::Vec(_, Size::Var(_)) => Err("a type left open"),
            Ty::Vec(_, Size::Param(_)) if inside => Err("a size name inside a declared type"),
            Ty::Vec(elem, _) => self.ty(elem, inside),
            Ty::Tuple(items) => items.iter().try_for_each(|t| self.ty(t, inside)),
            Ty::Named(name, args) => {
                let key = ty.to_string();
                if self.seen.contains(&key) {
                    return Ok(());
                }
                if self.seen.len() >= MAX_TYPES {
                    return Err("more declared types than a tool can have");
                }
                self.seen.push(key);
                match opened(name, args, self.types) {
                    Some(TypeDefBody::Record(fields)) => {
                        fields.iter().try_for_each(|(_, t)| self.ty(t, true))
                    }
                    Some(TypeDefBody::Variants(variants)) => {
                        let mut all = variants.iter().flat_map(|(_, ts)| ts);
                        all.try_for_each(|t| self.ty(t, true))
                    }
                    None => Err("an unknown type"),
                }
            }
        }
    }
}

/// The tool a function marked `tool` is, or why it cannot be one.
pub fn tool_of(f: &TFn, types: &Types) -> Result<Tool, Error> {
    let refuse = |what: &str, place: &str| {
        let msg = format!(
            "`{}` is a `tool`, and {what} cannot be {place} of a tool",
            f.name
        );
        Error::at(f.pos, msg)
    };
    let mut served = Served {
        types,
        seen: Vec::new(),
    };
    for (_, ty) in &f.params {
        served
            .ty(ty, false)
            .map_err(|what| refuse(what, "an argument"))?;
    }
    served
        .ty(&f.ret, false)
        .map_err(|what| refuse(what, "the result"))?;
    if let Some((_, Ty::Named(name, args))) = result_of(&f.ret) {
        if let Some(TypeDefBody::Variants(variants)) = opened(name, args, types) {
            if variants.len() as i64 > ERR_FIRST - ERR_LAST + 1 {
                return Err(refuse(
                    "an error type of more than 99 variants",
                    "the error",
                ));
            }
        }
    }
    Ok(Tool {
        name: f.name.clone(),
        params: f.params.clone(),
        ret: f.ret.clone(),
        pure: f.effects == crate::effect::Effects::default(),
    })
}

fn text(s: &str) -> Json {
    Json::Str(s.to_string())
}

fn object(members: Vec<(&str, Json)>) -> Json {
    Json::Object(
        members
            .into_iter()
            .map(|(n, v)| (n.to_string(), v))
            .collect(),
    )
}

fn count(n: usize) -> Json {
    i64::try_from(n).map_or(Json::Big(n as u64), Json::Int)
}

/// The schemas of the types of one tool, with the declared types it
/// reaches kept apart under `$defs`.
struct Schemas<'a> {
    types: &'a Types,
    defs: Vec<(String, Json)>,
}

impl Schemas<'_> {
    fn tuple(&mut self, items: &[Ty]) -> Json {
        let each = items.iter().map(|t| self.ty(t)).collect();
        object(vec![
            ("type", text("array")),
            ("prefixItems", Json::Array(each)),
            ("items", Json::Bool(false)),
            ("minItems", count(items.len())),
            ("maxItems", count(items.len())),
        ])
    }

    fn ty(&mut self, ty: &Ty) -> Json {
        let whole = |least: Json, most: Json| {
            object(vec![
                ("type", text("integer")),
                ("minimum", least),
                ("maximum", most),
            ])
        };
        match ty {
            Ty::Int => whole(Json::Int(i64::MIN), Json::Int(i64::MAX)),
            Ty::Nat => whole(Json::Int(0), Json::Big(u64::MAX)),
            Ty::F64 | Ty::F32 => object(vec![("type", text("number"))]),
            Ty::Bool => object(vec![("type", text("boolean"))]),
            Ty::Str => object(vec![("type", text("string"))]),
            Ty::Vec(elem, size) => {
                let mut members = vec![("type", text("array")), ("items", self.ty(elem))];
                if let Size::Const(n) = size {
                    let n = i64::try_from(*n).map_or(Json::Big(*n), Json::Int);
                    members.extend([("minItems", n.clone()), ("maxItems", n)]);
                }
                object(members)
            }
            Ty::Tuple(items) => self.tuple(items),
            Ty::Named(name, args) => self.named(ty, name, args),
            // `tool_of` let none of these through.
            Ty::Fn(..) | Ty::Secret(_) | Ty::Fin(_) | Ty::Param(_) | Ty::Var(_) => {
                Json::Bool(false)
            }
        }
    }

    /// A reference to the schema of a declared type, which is made on
    /// its first use. A type that names itself refers to itself.
    fn named(&mut self, ty: &Ty, name: &str, args: &[Ty]) -> Json {
        let key = ty.to_string();
        if !self.defs.iter().any(|d| d.0 == key) {
            let at = self.defs.len();
            self.defs.push((key.clone(), Json::Bool(false)));
            let schema = match opened(name, args, self.types) {
                Some(TypeDefBody::Record(fields)) => self.record(&fields),
                Some(TypeDefBody::Variants(variants)) => {
                    let each = variants.iter().map(|(v, ts)| self.variant(v, ts)).collect();
                    object(vec![("oneOf", Json::Array(each))])
                }
                None => Json::Bool(false),
            };
            self.defs[at].1 = schema;
        }
        object(vec![(
            "$ref",
            Json::Str(format!("#/$defs/{}", pointer(&key))),
        )])
    }

    fn record(&mut self, fields: &[(String, Ty)]) -> Json {
        let props = fields
            .iter()
            .map(|(n, t)| (n.clone(), self.ty(t)))
            .collect();
        let names = fields.iter().map(|(n, _)| text(n)).collect();
        object(vec![
            ("type", text("object")),
            ("properties", Json::Object(props)),
            ("required", Json::Array(names)),
            ("additionalProperties", Json::Bool(false)),
        ])
    }

    fn variant(&mut self, name: &str, fields: &[Ty]) -> Json {
        let mut props = vec![("tag", object(vec![("const", text(name))]))];
        let mut required = vec![text("tag")];
        if !fields.is_empty() {
            props.push(("args", self.tuple(fields)));
            required.push(text("args"));
        }
        object(vec![
            ("type", text("object")),
            ("properties", object(props)),
            ("required", Json::Array(required)),
            ("additionalProperties", Json::Bool(false)),
        ])
    }

    /// An object schema with these members, and the declared types
    /// reached so far beside it.
    fn top(&mut self, fields: &[(String, Ty)]) -> Json {
        let Json::Object(mut members) = self.record(fields) else {
            return Json::Bool(false);
        };
        if !self.defs.is_empty() {
            members.push((
                "$defs".to_string(),
                Json::Object(std::mem::take(&mut self.defs)),
            ));
        }
        Json::Object(members)
    }
}

/// A name as a step of a JSON pointer in a URI fragment.
fn pointer(key: &str) -> String {
    let mut out = String::new();
    for b in key.bytes() {
        match b {
            b'~' => out.push_str("~0"),
            b'/' => out.push_str("~1"),
            b if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.' => {
                out.push(b as char);
            }
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

impl Tool {
    /// The header of the function, as the terse skin writes it.
    fn signature(&self) -> String {
        let mut out = self.name.clone();
        for (name, ty) in &self.params {
            out.push_str(&format!(" ({name} : {ty})"));
        }
        format!("{out} : {}", self.ret)
    }

    /// What `tools/list` says of the tool.
    fn listed(&self, types: &Types) -> Json {
        let gives = result_of(&self.ret).map_or(&self.ret, |(t, _)| t);
        let mut schemas = Schemas {
            types,
            defs: Vec::new(),
        };
        let input = schemas.top(&self.params);
        let output = schemas.top(&[("result".to_string(), gives.clone())]);
        let mut fields = vec![
            ("name", text(&self.name)),
            ("description", text(&self.signature())),
            ("inputSchema", input),
            ("outputSchema", output),
        ];
        if self.pure {
            fields.push((
                "annotations",
                object(vec![
                    ("readOnlyHint", Json::Bool(true)),
                    ("destructiveHint", Json::Bool(false)),
                    ("idempotentHint", Json::Bool(true)),
                    ("openWorldHint", Json::Bool(false)),
                ]),
            ));
        }
        object(fields)
    }
}

/// Reads the arguments of one call into values.
struct Reading<'a> {
    types: &'a Types,
    /// The length each size name has so far.
    sizes: HashMap<String, usize>,
    /// Where in the arguments the value being read is.
    path: String,
}

impl Reading<'_> {
    fn err<T>(&self, msg: impl std::fmt::Display) -> Result<T, String> {
        Err(format!("`{}`: {msg}", self.path))
    }

    /// Reads `j` at `step` further along the path.
    fn at(&mut self, step: &str, j: &Json, ty: &Ty) -> Result<Value, String> {
        let len = self.path.len();
        self.path.push_str(step);
        let value = self.value(j, ty)?;
        self.path.truncate(len);
        Ok(value)
    }

    fn items(&mut self, items: &[Json], tys: &[Ty]) -> Result<Vec<Value>, String> {
        if items.len() != tys.len() {
            return self.err(format!(
                "expected {} items, found {}",
                tys.len(),
                items.len()
            ));
        }
        let each = items.iter().zip(tys).enumerate();
        each.map(|(i, (j, t))| self.at(&format!("[{i}]"), j, t))
            .collect()
    }

    fn vector(&mut self, items: &[Json], elem: &Ty, size: &Size) -> Result<Value, String> {
        match size {
            Size::Const(n) if items.len() as u64 != *n => {
                return self.err(format!("expected {n} items, found {}", items.len()));
            }
            Size::Param(name) => {
                let first = *self.sizes.entry(name.clone()).or_insert(items.len());
                if first != items.len() {
                    let found = items.len();
                    return self.err(format!(
                        "the size `{name}` is {first} earlier in the arguments and {found} here"
                    ));
                }
            }
            _ => {}
        }
        let each = items.iter().enumerate();
        let values: Result<Vec<Value>, String> = each
            .map(|(i, j)| self.at(&format!("[{i}]"), j, elem))
            .collect();
        Ok(Value::agg(values?))
    }

    fn value(&mut self, j: &Json, ty: &Ty) -> Result<Value, String> {
        match (ty, j) {
            // `-0` is a float here: see `Json::int`.
            (Ty::Int, Json::Float(_)) if j.int().is_some() => Ok(Value::Int(0)),
            (Ty::Nat, Json::Float(_)) if j.int().is_some() => Ok(Value::Nat(0)),
            (Ty::Int, Json::Int(n)) => Ok(Value::Int(*n)),
            (Ty::Int, Json::Big(_)) => self.err("a number too large for `Int`"),
            (Ty::Nat, Json::Int(n)) => match u64::try_from(*n) {
                Ok(n) => Ok(Value::Nat(n)),
                Err(_) => self.err("a `Nat` is not negative"),
            },
            (Ty::Nat, Json::Big(n)) => Ok(Value::Nat(*n)),
            (Ty::Int | Ty::Nat, _) => self.err("expected a whole number in the range of the type"),
            (Ty::F64 | Ty::F32, Json::Int(_) | Json::Big(_) | Json::Float(_)) => {
                let x = match j {
                    Json::Int(n) => *n as f64,
                    Json::Big(n) => *n as f64,
                    Json::Float(x) => *x,
                    _ => 0.0,
                };
                if *ty == Ty::F64 {
                    return Ok(Value::F64(x));
                }
                let narrow = x as f32;
                if !narrow.is_finite() {
                    return self.err("a number too large for `f32`");
                }
                Ok(Value::F32(narrow))
            }
            (Ty::F64 | Ty::F32, _) => self.err("expected a number"),
            (Ty::Bool, Json::Bool(b)) => Ok(Value::Bool(*b)),
            (Ty::Bool, _) => self.err("expected `true` or `false`"),
            (Ty::Str, Json::Str(s)) => Ok(Value::Str(Rc::from(s.as_str()))),
            (Ty::Str, _) => self.err("expected a string"),
            (Ty::Vec(elem, size), Json::Array(items)) => self.vector(items, elem, size),
            (Ty::Tuple(tys), Json::Array(items)) => Ok(Value::agg(self.items(items, tys)?)),
            (Ty::Vec(..) | Ty::Tuple(_), _) => self.err("expected an array"),
            (Ty::Named(name, args), Json::Object(members)) => {
                match opened(name, args, self.types) {
                    Some(TypeDefBody::Record(fields)) => self.record(j, members.len(), &fields),
                    Some(TypeDefBody::Variants(variants)) => {
                        self.variant(j, members.len(), &variants)
                    }
                    None => self.err("a type this server does not know"),
                }
            }
            (Ty::Named(..), _) => self.err("expected an object"),
            (Ty::Fn(..) | Ty::Secret(_) | Ty::Fin(_) | Ty::Param(_) | Ty::Var(_), _) => {
                self.err("a type a tool cannot take")
            }
        }
    }

    /// An object with exactly the fields: `given` is how many members
    /// it has, and no name is there twice.
    fn record(&mut self, j: &Json, given: usize, fields: &[(String, Ty)]) -> Result<Value, String> {
        let mut values = Vec::new();
        for (name, ty) in fields {
            let Some(member) = j.get(name) else {
                return self.err(format!("`{name}` is missing"));
            };
            values.push(self.at(&format!(".{name}"), member, ty)?);
        }
        if given != fields.len() {
            return self.err("a member that is none of the fields");
        }
        Ok(Value::agg(values))
    }

    fn variant(
        &mut self,
        j: &Json,
        given: usize,
        variants: &[(String, Vec<Ty>)],
    ) -> Result<Value, String> {
        let Some(tag) = j.get("tag").and_then(Json::as_str) else {
            return self.err("expected `tag` with the name of a variant");
        };
        let Some(index) = variants.iter().position(|v| v.0 == tag) else {
            return self.err(format!("no variant `{tag}`"));
        };
        let tys = &variants[index].1;
        let values = match j.get("args") {
            None if tys.is_empty() && given == 1 => Vec::new(),
            Some(Json::Array(items)) if !tys.is_empty() && given == 2 => {
                let len = self.path.len();
                self.path.push_str(".args");
                let values = self.items(items, tys)?;
                self.path.truncate(len);
                values
            }
            _ if tys.is_empty() => return self.err(format!("`{tag}` is `tag` alone")),
            _ => return self.err(format!("`{tag}` is `tag` and `args`, an array")),
        };
        Ok(Value::Variant(index as u32, AggRc::new(values)))
    }
}

/// Whether one more array or object can open inside `depth` of them
/// and still be read back.
fn room(depth: u32) -> Result<(), String> {
    if depth >= json::MAX_DEPTH {
        return Err(format!(
            "nested deeper than {} arrays and objects",
            json::MAX_DEPTH
        ));
    }
    Ok(())
}

/// The JSON of a value of type `ty`, inside `depth` arrays and objects.
fn written(v: &Value, ty: &Ty, types: &Types, depth: u32) -> Result<Json, String> {
    let each = |items: &[Value], tys: &mut dyn Iterator<Item = &Ty>, depth: u32| {
        room(depth)?;
        let all = items.iter().zip(tys);
        let all: Result<Vec<Json>, String> =
            all.map(|(v, t)| written(v, t, types, depth + 1)).collect();
        all
    };
    let wrong = || Err("a value that is not of its type".to_string());
    let finite = |x: f64| match x.is_finite() {
        true => Ok(Json::Float(x)),
        false => Err("a number that is not finite".to_string()),
    };
    match (ty, v) {
        (Ty::Int, Value::Int(n)) => Ok(Json::Int(*n)),
        (Ty::Nat, Value::Nat(n)) => Ok(i64::try_from(*n).map_or(Json::Big(*n), Json::Int)),
        (Ty::F64, Value::F64(x)) => finite(*x),
        (Ty::F32, Value::F32(x)) => finite(f64::from(*x)),
        (Ty::Bool, Value::Bool(b)) => Ok(Json::Bool(*b)),
        (Ty::Str, Value::Str(s)) => Ok(text(s)),
        (Ty::Vec(elem, _), Value::Agg(items)) => {
            let mut tys = std::iter::repeat(&**elem);
            Ok(Json::Array(each(items, &mut tys, depth)?))
        }
        (Ty::Tuple(tys), Value::Agg(items)) if tys.len() == items.len() => {
            Ok(Json::Array(each(items, &mut tys.iter(), depth)?))
        }
        (Ty::Named(name, args), _) => match (opened(name, args, types), v) {
            (Some(TypeDefBody::Record(fields)), Value::Agg(items))
                if fields.len() == items.len() =>
            {
                let values = each(items, &mut fields.iter().map(|f| &f.1), depth)?;
                let names = fields.iter().map(|f| f.0.clone());
                Ok(Json::Object(names.zip(values).collect()))
            }
            (Some(TypeDefBody::Variants(variants)), Value::Variant(index, items)) => {
                let Some((tag, tys)) = variants.get(*index as usize) else {
                    return wrong();
                };
                if tys.len() != items.len() {
                    return wrong();
                }
                room(depth)?;
                let mut members = vec![("tag", text(tag))];
                if !tys.is_empty() {
                    let args = each(items, &mut tys.iter(), depth + 1)?;
                    members.push(("args", Json::Array(args)));
                }
                Ok(object(members))
            }
            _ => wrong(),
        },
        _ => wrong(),
    }
}

/// A JSON-RPC error to be sent for the request `id`.
struct Refusal {
    code: i64,
    msg: String,
    data: Option<Json>,
}

fn refusal(code: i64, msg: impl Into<String>) -> Refusal {
    Refusal {
        code,
        msg: msg.into(),
        data: None,
    }
}

fn reply(id: &Json, outcome: Result<Json, Refusal>) -> String {
    let mut members = vec![("jsonrpc", text("2.0")), ("id", id.clone())];
    match outcome {
        Ok(result) => members.push(("result", result)),
        Err(r) => {
            let mut error = vec![("code", Json::Int(r.code)), ("message", text(&r.msg))];
            error.extend(r.data.map(|d| ("data", d)));
            members.push(("error", object(error)));
        }
    }
    object(members).write()
}

/// A module ready to answer messages. It stays on the thread that made
/// it.
pub(crate) struct Session<'m> {
    ready: Ready<'m>,
    types: &'m Types,
    tools: &'m [Tool],
}

impl<'m> Session<'m> {
    pub(crate) fn new(module: &'m Module, tools: &'m [Tool]) -> Result<Session<'m>, String> {
        for tool in tools {
            let is_it = |f: &&crate::ir::Func| f.name == tool.name && f.tool;
            let found = module.fns.iter().find(is_it);
            if found.map(|f| f.params.len()) != Some(tool.params.len()) {
                return Err(format!(
                    "the program has no tool `{}` of that shape",
                    tool.name
                ));
            }
        }
        let ready = Ready::new(module, Engine::Jit).map_err(|fault| fault.to_string())?;
        Ok(Session {
            ready,
            types: &module.types,
            tools,
        })
    }

    /// The answer to the bytes of one message, if it is to have one.
    pub(crate) fn answer(&self, message: &[u8]) -> Option<String> {
        match std::str::from_utf8(message) {
            Ok(message) => self.handle(message),
            Err(_) => Some(reply(&Json::Null, Err(refusal(PARSE, "not UTF-8")))),
        }
    }

    /// The answer to one message, if it is to have one.
    fn handle(&self, message: &str) -> Option<String> {
        let no_id = Json::Null;
        let msg = match json::read(message) {
            Ok(msg) => msg,
            Err(e) => return Some(reply(&no_id, Err(refusal(PARSE, format!("not JSON: {e}"))))),
        };
        // A refusal carries the `id` of the message when it has one
        // that is an `id`, and `null` when it has none to give back.
        let id = msg.get("id");
        let fit = matches!(id, None | Some(Json::Big(_) | Json::Str(_)))
            || id.and_then(Json::int).is_some();
        let back = id.filter(|_| fit).unwrap_or(&no_id);
        let invalid = |why: &str| Some(reply(back, Err(refusal(INVALID, why))));
        if !matches!(msg, Json::Object(_)) {
            return invalid("a message is one JSON object; a batch is not taken");
        }
        if msg.get("jsonrpc").and_then(Json::as_str) != Some("2.0") {
            return invalid("expected `\"jsonrpc\": \"2.0\"`");
        }
        if !fit {
            return invalid("an `id` is a string or a whole number");
        }
        let Some(method) = msg.get("method").and_then(Json::as_str) else {
            // An answer to a request: this server makes none.
            let answer = msg.get("result").is_some() || msg.get("error").is_some();
            return if answer {
                None
            } else {
                invalid("expected `method`, a string")
            };
        };
        // A notification is never answered.
        let id = id?;
        let params = match msg.get("params") {
            None => Json::Object(Vec::new()),
            Some(params @ Json::Object(_)) => params.clone(),
            Some(_) => {
                return Some(reply(id, Err(refusal(BAD_PARAMS, "`params` is an object"))));
            }
        };
        let outcome = match method {
            "initialize" => Ok(Self::initialized(&params)),
            "ping" => Ok(Json::Object(Vec::new())),
            "tools/list" => {
                let all = self.tools.iter().map(|t| t.listed(self.types)).collect();
                Ok(object(vec![("tools", Json::Array(all))]))
            }
            "tools/call" => self.call(&params),
            other => Err(refusal(NO_METHOD, format!("no method `{other}`"))),
        };
        Some(reply(id, outcome))
    }

    fn initialized(params: &Json) -> Json {
        let asked = params.get("protocolVersion").and_then(Json::as_str);
        let version = asked
            .filter(|v| VERSIONS.contains(v))
            .unwrap_or(VERSIONS[0]);
        let info = vec![
            ("name", text("ruchy")),
            ("version", text(env!("CARGO_PKG_VERSION"))),
        ];
        object(vec![
            ("protocolVersion", text(version)),
            (
                "capabilities",
                object(vec![("tools", Json::Object(Vec::new()))]),
            ),
            ("serverInfo", object(info)),
        ])
    }

    /// The values of the arguments, in the order of the parameters.
    fn arguments(&self, tool: &Tool, params: &Json) -> Result<Vec<Value>, String> {
        let none = Json::Object(Vec::new());
        let given = params.get("arguments").unwrap_or(&none);
        let Json::Object(members) = given else {
            return Err("`arguments` is an object".to_string());
        };
        let mut reading = Reading {
            types: self.types,
            sizes: HashMap::new(),
            path: String::new(),
        };
        let mut values = Vec::new();
        for (name, ty) in &tool.params {
            let Some(j) = given.get(name) else {
                return Err(format!("the argument `{name}` is missing"));
            };
            values.push(reading.at(name, j, ty)?);
        }
        if let Some((extra, _)) = members
            .iter()
            .find(|m| tool.params.iter().all(|p| p.0 != m.0))
        {
            return Err(format!("`{}` has no parameter `{extra}`", tool.name));
        }
        Ok(values)
    }

    fn call(&self, params: &Json) -> Result<Json, Refusal> {
        let Some(name) = params.get("name").and_then(Json::as_str) else {
            return Err(refusal(BAD_PARAMS, "expected `name`, a string"));
        };
        let Some(tool) = self.tools.iter().find(|t| t.name == name) else {
            return Err(refusal(BAD_PARAMS, format!("no tool `{name}`")));
        };
        let args = self
            .arguments(tool, params)
            .map_err(|why| refusal(BAD_PARAMS, why))?;
        let printed = Mutex::new(Vec::new());
        let print = |bytes: &[u8]| {
            let mut all = printed.lock().unwrap_or_else(PoisonError::into_inner);
            if all.len() + bytes.len() > MAX_PRINTED {
                return Err(std::io::Error::other("the tool printed too much"));
            }
            all.extend_from_slice(bytes);
            Ok(())
        };
        let value = self.ready.call(&tool.name, args, &print);
        let value = value.map_err(|fault| refusal(FAULT, format!("fault: {fault}")))?;
        let printed = printed.into_inner().unwrap_or_else(PoisonError::into_inner);
        let (value, ty) = self.outcome(tool, &value)?;
        let no_form = |why: String| refusal(NO_FORM, format!("the result has no JSON form: {why}"));
        let result = written(value, ty, self.types, INSIDE).map_err(no_form)?;
        let piece = |s: &str| object(vec![("type", text("text")), ("text", text(s))]);
        let mut content = Vec::new();
        if !printed.is_empty() {
            content.push(piece(&String::from_utf8_lossy(&printed)));
        }
        content.push(piece(&result.write()));
        Ok(object(vec![
            ("content", Json::Array(content)),
            ("structuredContent", object(vec![("result", result)])),
            ("isError", Json::Bool(false)),
        ]))
    }

    /// What the tool gave and its type: the value itself, or what is in
    /// the `Ok` of a `Result`. An `Err` is the refusal with its code.
    fn outcome<'v>(
        &self,
        tool: &'v Tool,
        value: &'v Value,
    ) -> Result<(&'v Value, &'v Ty), Refusal> {
        let Some((gives, error)) = result_of(&tool.ret) else {
            return Ok((value, &tool.ret));
        };
        let internal = || refusal(NO_FORM, "a `Result` that is neither `Ok` nor `Err`");
        let Some(TypeDefBody::Variants(variants)) = self.types.get("Result").map(|d| &d.body)
        else {
            return Err(internal());
        };
        let (Value::Variant(index, items), [inner]) = (value, items_of(value)) else {
            return Err(internal());
        };
        match variants.get(*index as usize).map(|v| v.0.as_str()) {
            Some("Ok") => Ok((inner, gives)),
            Some("Err") => {
                let _ = items;
                Err(self.failed(inner, error))
            }
            _ => Err(internal()),
        }
    }

    /// The refusal an `Err` of the tool is.
    fn failed(&self, value: &Value, ty: &Ty) -> Refusal {
        let variants = match ty {
            Ty::Named(name, args) => match opened(name, args, self.types) {
                Some(TypeDefBody::Variants(variants)) => variants,
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let (code, msg) = match value {
            Value::Variant(index, _) if (*index as usize) < variants.len() => (
                ERR_FIRST - i64::from(*index),
                variants[*index as usize].0.clone(),
            ),
            _ => (ERR_FIRST, "the tool gave an error".to_string()),
        };
        let data = written(value, ty, self.types, INSIDE).ok();
        Refusal {
            code: code.max(ERR_LAST),
            msg,
            data: data.map(|d| object(vec![("error", d)])),
        }
    }

    /// Answers each line of `input` on `out` until the input ends.
    fn stdio(&self, input: &mut dyn BufRead, out: &mut dyn Write) -> Result<(), String> {
        let mut line = Vec::new();
        loop {
            let answer = match read_line(input, &mut line) {
                Err(e) => return Err(format!("reading a message: {e}")),
                Ok(Line::End) => return Ok(()),
                Ok(Line::TooLong) => {
                    let why = format!("a message of more than {MAX_MESSAGE} bytes");
                    Some(reply(&Json::Null, Err(refusal(PARSE, why))))
                }
                Ok(Line::Whole) if line.iter().all(u8::is_ascii_whitespace) => None,
                Ok(Line::Whole) => self.answer(&line),
            };
            if let Some(answer) = answer {
                let sent = out.write_all(answer.as_bytes());
                let sent = sent
                    .and_then(|()| out.write_all(b"\n"))
                    .and_then(|()| out.flush());
                if sent.is_err() {
                    // No one is left to answer.
                    return Ok(());
                }
            }
        }
    }
}

fn items_of(value: &Value) -> &[Value] {
    match value {
        Value::Agg(items) => items.as_slice(),
        Value::Variant(_, items) => items.as_slice(),
        _ => &[],
    }
}

enum Line {
    /// The line is in the buffer, without its end.
    Whole,
    /// A line longer than `MAX_MESSAGE` was read past.
    TooLong,
    End,
}

/// Reads one line into `line`, holding no more than `MAX_MESSAGE` bytes
/// however long the line is.
fn read_line(input: &mut dyn BufRead, line: &mut Vec<u8>) -> std::io::Result<Line> {
    line.clear();
    let (mut long, mut any) = (false, false);
    loop {
        let ahead = match input.fill_buf() {
            Ok(ahead) => ahead,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        let ended = ahead.is_empty();
        let newline = ahead.iter().position(|b| *b == b'\n');
        let take = newline.map_or(ahead.len(), |i| i + 1);
        let kept = newline.unwrap_or(ahead.len());
        any |= take > 0;
        long = long || line.len() + kept > MAX_MESSAGE;
        if long {
            line.clear();
        } else {
            line.extend_from_slice(&ahead[..kept]);
        }
        input.consume(take);
        if ended || newline.is_some() {
            return Ok(line_read(line, long, any));
        }
    }
}

/// What `read_line` read, once the line or the input has ended.
fn line_read(line: &mut Vec<u8>, long: bool, any: bool) -> Line {
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    match (long, any) {
        (true, _) => Line::TooLong,
        (false, true) => Line::Whole,
        (false, false) => Line::End,
    }
}

/// Serves the tools of the module on the stdio transport: one JSON-RPC
/// message a line on `input`, one answer a line on `out`, until the
/// input ends. `tools` are those `tool_of` gave for the functions of
/// the module.
pub fn serve(
    module: &Module,
    tools: &[Tool],
    input: &mut (dyn BufRead + Send),
    out: &mut (dyn Write + Send),
) -> Result<(), String> {
    let streams = Mutex::new((input, out));
    crate::stack::deep(|| {
        let mut streams = streams.lock().unwrap_or_else(PoisonError::into_inner);
        let (input, out) = &mut *streams;
        Session::new(module, tools)?.stdio(&mut **input, &mut **out)
    })
}

/// What a program knows of a function marked `tool`: the types a call
/// of it on another server is written and read with.
pub(crate) struct Remote {
    pub params: Vec<Ty>,
    pub ret: Ty,
}

/// Why a call of a tool on another server gave no value: a variant of
/// `McpError` each, in the order the prelude declares them.
#[derive(Debug, PartialEq)]
pub(crate) enum Refused {
    /// No connection, or it ended or went quiet before a reply.
    Unreachable,
    /// The server answered 401, or the token to send is not fit to be
    /// sent.
    Unauthorized,
    /// The server answered with a JSON-RPC error, or the tool with
    /// `isError`: the code (0 for `isError`) and the message.
    Failed(i64, String),
    /// A reply that is not what a call of this tool is answered with.
    BadReply(String),
    /// An argument that has no JSON form.
    BadArgument(String),
}

impl Refused {
    fn value(self) -> Value {
        let s = |t: String| Value::Str(Rc::from(t));
        let (index, fields) = match self {
            Refused::Unreachable => (0, Vec::new()),
            Refused::Unauthorized => (1, Vec::new()),
            Refused::Failed(code, message) => (2, vec![Value::Int(code), s(message)]),
            Refused::BadReply(why) => (3, vec![s(why)]),
            Refused::BadArgument(why) => (4, vec![s(why)]),
        };
        crate::aprender::err(index, fields)
    }
}

/// Whether `token` can be the value of an `Authorization` header as
/// this client writes it: not empty, and visible ASCII with no space.
pub(crate) fn fit(token: &str) -> bool {
    !token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic())
}

/// What `declassify authorization token` gives: whether the token is
/// taken, and `Ok ()` or `Err Unauthorized` to say so.
pub(crate) fn declassified(token: &str) -> (bool, Value) {
    if fit(token) {
        let unit = Value::agg(Vec::new());
        (
            true,
            crate::aprender::variant(crate::aprender::OK, vec![unit]),
        )
    } else {
        (false, Refused::Unauthorized.value())
    }
}

/// Where a tool on another server is: its address, which is numeric
/// and loopback, and the path. Without TLS a program connects to no
/// other address, so no name is looked up.
pub fn peer(url: &str) -> Result<(std::net::SocketAddr, &str), String> {
    let refuse = |why: &str| {
        Err(format!(
            "`{}` {why}: the address of a tool is `http://`, a loopback address and a port \
             in numbers, and a path, as in `http://127.0.0.1:8080/mcp`",
            url.escape_debug()
        ))
    };
    let Some(rest) = url.strip_prefix("http://") else {
        return refuse("does not start with `http://`");
    };
    let Some(slash) = rest.find('/') else {
        return refuse("has no path");
    };
    let (host, path) = rest.split_at(slash);
    let Ok(addr) = host.parse::<std::net::SocketAddr>() else {
        return refuse("does not name its host by an address and a port in numbers");
    };
    if !addr.ip().is_loopback() {
        return refuse("is not a loopback address, and this build connects to no other");
    }
    if !path.bytes().all(|b| b.is_ascii_graphic()) {
        return refuse(
            "has a path with a space or another byte that is not a visible ASCII character",
        );
    }
    Ok((addr, path))
}

/// The built-in `tool`: calls the tool named on the server named, and
/// gives its result as `Ok`, or as `Err` why there is none. A fault
/// only when the arguments are not those the parser writes.
///
/// `token` is the one `declassify authorization` gave, if any.
pub(crate) fn call_remote(
    prog: &crate::code::Program,
    args: &[Value],
    token: Option<&str>,
) -> Result<Value, Fault> {
    let bad = || Fault::Internal("the built-in `tool`, not as the parser writes it".to_string());
    let [Value::Str(url), Value::Str(name), Value::Str(names), given] = args else {
        return Err(bad());
    };
    let remote = prog.tools.get(&**name).ok_or_else(bad)?;
    let names: Vec<&str> = names.split_whitespace().collect();
    let values: Vec<&Value> = match given {
        one if names.len() == 1 => vec![one],
        Value::Agg(items) => items.iter().collect(),
        _ => return Err(bad()),
    };
    if names.len() != values.len() || names.len() != remote.params.len() {
        return Err(bad());
    }
    let (Some((gives, _)), Ok((addr, path))) = (result_of(&remote.ret), peer(url)) else {
        return Err(bad());
    };
    let mut arguments = Vec::new();
    for ((name, value), ty) in names.iter().zip(values).zip(&remote.params) {
        match written(value, ty, &prog.types, INSIDE) {
            Ok(j) => arguments.push((name.to_string(), j)),
            Err(why) => return Ok(Refused::BadArgument(format!("`{name}`: {why}")).value()),
        }
    }
    let request = object(vec![
        ("jsonrpc", text("2.0")),
        ("id", Json::Int(1)),
        ("method", text("tools/call")),
        (
            "params",
            object(vec![
                ("name", text(name)),
                ("arguments", Json::Object(arguments)),
            ]),
        ),
    ]);
    let reply = post(addr, path, &request.write(), token).and_then(|(status, body)| {
        let mut reading = Reading {
            types: &prog.types,
            sizes: HashMap::new(),
            path: "the result".to_string(),
        };
        let j = answered(status, &body)?;
        reading.value(&j, gives).map_err(Refused::BadReply)
    });
    Ok(match reply {
        Ok(value) => crate::aprender::variant(crate::aprender::OK, vec![value]),
        Err(refused) => refused.value(),
    })
}

#[cfg(not(target_family = "wasm"))]
use crate::mcp_client::post;

/// A WebAssembly module has no socket to connect with.
#[cfg(target_family = "wasm")]
fn post(
    _: std::net::SocketAddr,
    _: &str,
    _: &str,
    _: Option<&str>,
) -> Result<(u16, String), Refused> {
    Err(Refused::Unreachable)
}

/// What a server's reply to `tools/call` holds: the JSON of the result
/// of the tool, or why there is none.
fn answered(status: u16, body: &str) -> Result<Json, Refused> {
    match status {
        200 => {}
        401 => return Err(Refused::Unauthorized),
        other => return Err(Refused::BadReply(format!("the status {other}"))),
    }
    let bad = |why: &str| Refused::BadReply(why.to_string());
    let answer = json::read(body).map_err(|e| Refused::BadReply(format!("not JSON: {e}")))?;
    // `null` is what a server gives back that could not read the `id`.
    let id = answer.get("id").filter(|id| **id != Json::Null);
    if id.is_some_and(|id| *id != Json::Int(1)) {
        return Err(bad("a reply whose `id` does not match the request"));
    }
    let said = |j: &Json, name: &str| {
        let s = j.get(name).and_then(Json::as_str);
        s.unwrap_or_default().to_string()
    };
    if let Some(error) = answer.get("error") {
        let code = error.get("code").and_then(Json::int);
        let code = code.ok_or_else(|| bad("an `error` with no `code`"))?;
        return Err(Refused::Failed(code, said(error, "message")));
    }
    let Some(result) = answer.get("result") else {
        return Err(bad("neither a `result` nor an `error`"));
    };
    // An error may come without one: the server may not have read it.
    if id.is_none() {
        return Err(bad("a `result` with no `id`"));
    }
    if matches!(result.get("isError"), Some(Json::Bool(true))) {
        let first = match result.get("content") {
            Some(Json::Array(pieces)) => pieces.first().map(|p| said(p, "text")),
            _ => None,
        };
        return Err(Refused::Failed(0, first.unwrap_or_default()));
    }
    let structured = result
        .get("structuredContent")
        .and_then(|s| s.get("result"));
    let given = structured.cloned();
    given.ok_or_else(|| bad("a `result` with no `structuredContent.result`"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// A reader that gives its bytes a few at a time, and is told to
    /// try again once.
    struct Slow<'a>(&'a [u8], bool);

    impl Read for Slow<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if !self.1 {
                self.1 = true;
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            let n = self.0.len().min(buf.len()).min(3);
            buf[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    /// The lines of `bytes`, each as `Some(text)` or `None` when too long.
    fn lines(bytes: &[u8], buffer: usize) -> Vec<Option<String>> {
        let mut input = std::io::BufReader::with_capacity(buffer, Slow(bytes, false));
        let (mut line, mut all) = (Vec::new(), Vec::new());
        loop {
            match read_line(&mut input, &mut line).expect("read") {
                Line::End => return all,
                Line::TooLong => all.push(None),
                Line::Whole => all.push(Some(String::from_utf8(line.clone()).expect("text"))),
            }
        }
    }

    #[test]
    fn lines_are_read_whole_across_small_reads() {
        let want: Vec<Option<String>> = ["ab", "", "cdefgh", "i", "last"]
            .iter()
            .map(|s| Some(s.to_string()))
            .collect();
        for buffer in [1, 2, 5, 64] {
            assert_eq!(lines(b"ab\n\r\ncdefgh\r\ni\nlast", buffer), want);
        }
        assert_eq!(lines(b"", 8), Vec::new());
        assert_eq!(lines(b"\n", 8), vec![Some(String::new())]);
    }

    #[test]
    fn a_line_too_long_is_passed_over_and_the_next_is_read() {
        let mut bytes = vec![b'x'; MAX_MESSAGE];
        bytes.extend_from_slice(b"\n");
        bytes.extend(vec![b'y'; MAX_MESSAGE + 1]);
        bytes.extend_from_slice(b"\nok\n");
        bytes.extend(vec![b'z'; MAX_MESSAGE + 7]);
        let mut input = std::io::BufReader::new(&bytes[..]);
        let mut line = Vec::new();
        let mut seen = Vec::new();
        loop {
            match read_line(&mut input, &mut line).expect("read") {
                Line::End => break,
                Line::TooLong => seen.push(0),
                Line::Whole => seen.push(line.len()),
            }
            assert!(line.capacity() <= 2 * MAX_MESSAGE + 16);
        }
        assert_eq!(seen, [MAX_MESSAGE, 0, 2, 0]);
    }

    #[test]
    fn a_read_that_fails_is_given_back() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("gone"))
            }
        }
        let mut input = std::io::BufReader::new(Broken);
        assert!(read_line(&mut input, &mut Vec::new()).is_err());
    }

    #[test]
    fn a_name_is_made_a_step_of_a_pointer() {
        assert_eq!(pointer("Pt"), "Pt");
        assert_eq!(
            pointer("Result (Vec f64 ?) My_Err"),
            "Result%20%28Vec%20f64%20%3F%29%20My_Err"
        );
        assert_eq!(pointer("a/b~c-d.e"), "a~1b~0c-d.e");
    }

    #[test]
    fn a_value_that_is_not_of_its_type_has_no_json() {
        let types = Types::new();
        let wrong = Err("a value that is not of its type".to_string());
        assert_eq!(written(&Value::Int(1), &Ty::Nat, &types, 0), wrong);
        let pair = Value::agg(vec![Value::Int(1)]);
        assert_eq!(
            written(&pair, &Ty::Tuple(vec![Ty::Int, Ty::Int]), &types, 0),
            wrong
        );
        assert_eq!(
            written(&pair, &Ty::Named("Gone".into(), Vec::new()), &types, 0),
            wrong
        );
        assert_eq!(
            written(
                &Value::Int(1),
                &Ty::Fn(Vec::new(), Box::new(Ty::Int)),
                &types,
                0
            ),
            wrong
        );
    }
}
