//! Fuel-bounded evaluator and host-facing `Engine` for `ruchy-embed`.

use crate::effect::EffectSet;
use crate::syntax::{parse_program, BinOp, Expr, FnDecl, MatchArm, Pattern, Stmt, UnOp};
use crate::validate::{builtin_effect, validate_total};
use crate::value::{FromRuchyValue, UnmeasuredReason, Value, Verdict};
use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

const MAX_CALL_DEPTH: usize = 64;

/// Deterministic resource budgets enforced on every embedded evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FuelLimits {
    pub max_steps: u64,
    pub max_memory_bytes: usize,
    pub max_output_bytes: usize,
}

impl Default for FuelLimits {
    fn default() -> Self {
        Self {
            max_steps: 100_000,
            max_memory_bytes: 16 * 1024 * 1024,
            max_output_bytes: 64 * 1024,
        }
    }
}

type HostCallback = Box<dyn Fn(&[Value]) -> Result<Value, UnmeasuredReason> + Send + Sync>;

struct HostEntry {
    effect: EffectSet,
    handler: HostCallback,
}

/// Embedded Ruchy evaluator with strict `total def` validation, effect
/// slot enforcement, and step/memory/output fuel accounting.
pub struct Engine {
    limits: FuelLimits,
    allowed_effects: EffectSet,
    hosts: BTreeMap<String, HostEntry>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// Creates a pure (`EffectSet::PURE`) engine with default fuel limits.
    pub fn new() -> Self {
        Self {
            limits: FuelLimits::default(),
            allowed_effects: EffectSet::PURE,
            hosts: BTreeMap::new(),
        }
    }

    /// Slot preset for `decide`: pure computation only.
    pub fn decide() -> Self {
        Self::new().with_allowed_effects(EffectSet::PURE)
    }

    /// Slot preset for `check`: read-only host probes (`EffectSet::READ`).
    pub fn check() -> Self {
        Self::new().with_allowed_effects(EffectSet::READ)
    }

    /// Slot preset for `act`: read + change host operations.
    pub fn act() -> Self {
        Self::new().with_allowed_effects(EffectSet::READ.with(EffectSet::CHANGE))
    }

    #[must_use]
    pub fn with_limits(mut self, limits: FuelLimits) -> Self {
        self.limits = limits;
        self
    }

    #[must_use]
    pub fn with_allowed_effects(mut self, allowed_effects: EffectSet) -> Self {
        self.allowed_effects = allowed_effects;
        self
    }

    pub fn limits(&self) -> FuelLimits {
        self.limits
    }

    pub fn allowed_effects(&self) -> EffectSet {
        self.allowed_effects
    }

    /// Register a typed host function tagged with its required `EffectSet`.
    pub fn register_host<F>(&mut self, name: impl Into<String>, effect: EffectSet, handler: F)
    where
        F: Fn(&[Value]) -> Result<Value, UnmeasuredReason> + Send + Sync + 'static,
    {
        self.hosts.insert(
            name.into(),
            HostEntry {
                effect,
                handler: Box::new(handler),
            },
        );
    }

    /// Parse, statically validate totality + effects, and evaluate a `total def`
    /// function under fuel limits, converting the return value via `FromRuchyValue`.
    pub fn call_total<T: FromRuchyValue>(
        &self,
        src: &str,
        fn_name: &str,
        args: &[Value],
    ) -> Result<T, UnmeasuredReason> {
        if src.len() > self.limits.max_memory_bytes {
            return Err(UnmeasuredReason::MemoryLimitExceeded);
        }
        let program = parse_program(src)?;
        let host_effects: BTreeMap<String, EffectSet> = self
            .hosts
            .iter()
            .map(|(k, v)| (k.clone(), v.effect))
            .collect();
        validate_total(&program, fn_name, self.allowed_effects, &host_effects)?;

        let fns: BTreeMap<&str, &FnDecl> =
            program.fns.iter().map(|f| (f.name.as_str(), f)).collect();

        let mut rt = Runtime {
            engine: self,
            fns,
            allowed_effects: self.allowed_effects,
            steps: 0,
            memory_bytes: src.len(),
            output_bytes: 0,
            depth: 0,
        };
        for arg in args {
            rt.charge_memory(arg.approx_bytes())?;
        }
        let val = rt.call_fn(fn_name, args)?;
        T::from_ruchy_value(val)
    }

    /// Convenience fail-closed wrapper returning `Verdict::Unmeasured(reason)`
    /// whenever validation, fuel, effect, or runtime evaluation fails.
    pub fn eval_verdict(&self, src: &str, fn_name: &str, args: &[Value]) -> Verdict {
        match self.call_total::<Verdict>(src, fn_name, args) {
            Ok(v) => v,
            Err(reason) => Verdict::Unmeasured(reason),
        }
    }
}

#[derive(Clone)]
struct Binding {
    mutable: bool,
    value: Value,
}

struct Env {
    scopes: Vec<BTreeMap<String, Binding>>,
}

impl Env {
    fn new() -> Self {
        Self {
            scopes: vec![BTreeMap::new()],
        }
    }

    fn push(&mut self) {
        self.scopes.push(BTreeMap::new());
    }

    fn pop(&mut self) {
        self.scopes.pop();
    }

    fn define(&mut self, name: String, mutable: bool, value: Value) {
        if let Some(top) = self.scopes.last_mut() {
            top.insert(name, Binding { mutable, value });
        }
    }

    fn get(&self, name: &str) -> Option<&Value> {
        for scope in self.scopes.iter().rev() {
            if let Some(b) = scope.get(name) {
                return Some(&b.value);
            }
        }
        None
    }

    fn assign(&mut self, name: &str, value: Value) -> Result<(), UnmeasuredReason> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(b) = scope.get_mut(name) {
                if !b.mutable {
                    return Err(UnmeasuredReason::RuntimeError(format!(
                        "cannot assign to immutable variable `{name}`"
                    )));
                }
                b.value = value;
                return Ok(());
            }
        }
        Err(UnmeasuredReason::RuntimeError(format!(
            "undefined variable `{name}`"
        )))
    }
}

struct Runtime<'a> {
    engine: &'a Engine,
    fns: BTreeMap<&'a str, &'a FnDecl>,
    allowed_effects: EffectSet,
    steps: u64,
    memory_bytes: usize,
    output_bytes: usize,
    depth: usize,
}

impl<'a> Runtime<'a> {
    fn tick(&mut self) -> Result<(), UnmeasuredReason> {
        self.steps = self.steps.saturating_add(1);
        if self.steps > self.engine.limits.max_steps {
            return Err(UnmeasuredReason::FuelExhausted);
        }
        Ok(())
    }

    fn charge_memory(&mut self, bytes: usize) -> Result<(), UnmeasuredReason> {
        self.memory_bytes = self.memory_bytes.saturating_add(bytes);
        if self.memory_bytes > self.engine.limits.max_memory_bytes {
            return Err(UnmeasuredReason::MemoryLimitExceeded);
        }
        Ok(())
    }

    fn charge_clone(&mut self, val: &Value) -> Result<Value, UnmeasuredReason> {
        self.charge_memory(val.approx_bytes())?;
        Ok(val.clone())
    }

    fn charge_output(&mut self, bytes: usize) -> Result<(), UnmeasuredReason> {
        self.output_bytes = self.output_bytes.saturating_add(bytes);
        if self.output_bytes > self.engine.limits.max_output_bytes {
            return Err(UnmeasuredReason::OutputLimitExceeded);
        }
        Ok(())
    }

    fn call_fn(&mut self, name: &str, args: &[Value]) -> Result<Value, UnmeasuredReason> {
        self.tick()?;
        if let Some(decl) = self.fns.get(name).copied() {
            return self.call_declared(decl, args);
        }
        if let Some(host) = self.engine.hosts.get(name) {
            if !host.effect.within(self.allowed_effects) {
                return Err(UnmeasuredReason::EffectViolation(format!(
                    "`{name}` requires effect `{}`, allowed `{}`",
                    host.effect, self.allowed_effects
                )));
            }
            let val = (host.handler)(args)?;
            self.charge_memory(val.approx_bytes())?;
            return Ok(val);
        }
        self.call_builtin(name, args)
    }

    fn call_declared(&mut self, decl: &FnDecl, args: &[Value]) -> Result<Value, UnmeasuredReason> {
        if decl.params.len() != args.len() {
            return Err(UnmeasuredReason::TypeError(format!(
                "`{}` expects {} argument(s), got {}",
                decl.name,
                decl.params.len(),
                args.len()
            )));
        }
        if self.depth >= MAX_CALL_DEPTH {
            return Err(UnmeasuredReason::RuntimeError(
                "maximum call depth exceeded".to_owned(),
            ));
        }
        self.depth += 1;
        let mut env = Env::new();
        for (param, val) in decl.params.iter().zip(args) {
            let cloned = self.charge_clone(val)?;
            env.define(param.clone(), false, cloned);
        }
        let res = self.eval_declared_body(decl, &mut env);
        self.depth -= 1;
        res
    }

    fn eval_declared_body(
        &mut self,
        decl: &FnDecl,
        env: &mut Env,
    ) -> Result<Value, UnmeasuredReason> {
        self.check_contracts(&decl.requires, "requires", &decl.name, env)?;
        let out = self.eval_expr(&decl.body, env)?;
        if !decl.ensures.is_empty() {
            let result_copy = self.charge_clone(&out)?;
            env.push();
            env.define("result".to_owned(), false, result_copy);
            let check = self.check_contracts(&decl.ensures, "ensures", &decl.name, env);
            env.pop();
            check?;
        }
        Ok(out)
    }

    fn check_contracts(
        &mut self,
        clauses: &[Expr],
        kind: &str,
        fn_name: &str,
        env: &mut Env,
    ) -> Result<(), UnmeasuredReason> {
        let saved = self.allowed_effects;
        self.allowed_effects = EffectSet::PURE;
        let res = self.eval_contract_clauses(clauses, kind, fn_name, env);
        self.allowed_effects = saved;
        res
    }

    fn eval_contract_clauses(
        &mut self,
        clauses: &[Expr],
        kind: &str,
        fn_name: &str,
        env: &mut Env,
    ) -> Result<(), UnmeasuredReason> {
        for clause in clauses {
            let val = self.eval_expr(clause, env)?;
            match val {
                Value::Bool(true) => {}
                Value::Bool(false) => {
                    return Err(UnmeasuredReason::RuntimeError(format!(
                        "`{kind}` contract failed in `{fn_name}`"
                    )));
                }
                other => {
                    return Err(UnmeasuredReason::TypeError(format!(
                        "`{kind}` contract in `{fn_name}` must be Bool, got {}",
                        other.type_name()
                    )));
                }
            }
        }
        Ok(())
    }

    fn call_builtin(&mut self, name: &str, args: &[Value]) -> Result<Value, UnmeasuredReason> {
        if let Some(fx) = builtin_effect(name) {
            if !fx.within(self.allowed_effects) {
                return Err(UnmeasuredReason::EffectViolation(format!(
                    "`{name}` requires effect `{fx}`, allowed `{}`",
                    self.allowed_effects
                )));
            }
        }
        match name {
            "len" | "vec_len" | "str_len" => builtin_len(name, args),
            "str_contains" | "str_starts_with" | "str_ends_with" | "str_concat" | "str_repeat" => {
                self.builtin_str(name, args)
            }
            "vec_push" | "vec_get" | "map_get" | "map_has" => self.builtin_collection(name, args),
            "abs" | "min" | "max" => builtin_math(name, args),
            "to_str" | "print" => self.builtin_format_io(name, args),
            other => Err(UnmeasuredReason::RuntimeError(format!(
                "unknown function `{other}`"
            ))),
        }
    }

    fn builtin_str(&mut self, name: &str, args: &[Value]) -> Result<Value, UnmeasuredReason> {
        match name {
            "str_contains" => {
                let [Value::Str(hay), Value::Str(needle)] = args else {
                    return Err(UnmeasuredReason::TypeError(
                        "`str_contains` expects (Str, Str)".to_owned(),
                    ));
                };
                Ok(Value::Bool(hay.contains(needle.as_str())))
            }
            "str_starts_with" => {
                let [Value::Str(hay), Value::Str(prefix)] = args else {
                    return Err(UnmeasuredReason::TypeError(
                        "`str_starts_with` expects (Str, Str)".to_owned(),
                    ));
                };
                Ok(Value::Bool(hay.starts_with(prefix.as_str())))
            }
            "str_ends_with" => {
                let [Value::Str(hay), Value::Str(suffix)] = args else {
                    return Err(UnmeasuredReason::TypeError(
                        "`str_ends_with` expects (Str, Str)".to_owned(),
                    ));
                };
                Ok(Value::Bool(hay.ends_with(suffix.as_str())))
            }
            "str_concat" => {
                let [Value::Str(a), Value::Str(b)] = args else {
                    return Err(UnmeasuredReason::TypeError(
                        "`str_concat` expects (Str, Str)".to_owned(),
                    ));
                };
                let out_len = a.len().saturating_add(b.len());
                self.charge_memory(out_len)?;
                let mut out = String::with_capacity(out_len);
                out.push_str(a);
                out.push_str(b);
                Ok(Value::Str(out))
            }
            _ => {
                let [Value::Str(s), count] = args else {
                    return Err(UnmeasuredReason::TypeError(
                        "`str_repeat` expects (Str, Int)".to_owned(),
                    ));
                };
                let n = as_nonneg_usize(count, "str_repeat")?;
                let out_len = s.len().saturating_mul(n);
                self.charge_memory(out_len)?;
                Ok(Value::Str(s.repeat(n)))
            }
        }
    }

    fn builtin_collection(
        &mut self,
        name: &str,
        args: &[Value],
    ) -> Result<Value, UnmeasuredReason> {
        match name {
            "vec_push" => {
                let [vec_val @ Value::Vec(items), elem] = args else {
                    return Err(UnmeasuredReason::TypeError(
                        "`vec_push` expects (Vec, Value)".to_owned(),
                    ));
                };
                let needed = vec_val.approx_bytes().saturating_add(elem.approx_bytes());
                self.charge_memory(needed)?;
                let mut next = Vec::with_capacity(items.len().saturating_add(1));
                next.extend(items.iter().cloned());
                next.push(elem.clone());
                Ok(Value::Vec(next))
            }
            "vec_get" => {
                let [Value::Vec(items), idx] = args else {
                    return Err(UnmeasuredReason::TypeError(
                        "`vec_get` expects (Vec, Int)".to_owned(),
                    ));
                };
                let i = as_nonneg_usize(idx, "vec_get")?;
                let item = items.get(i).ok_or_else(|| {
                    UnmeasuredReason::RuntimeError(format!(
                        "index {i} out of bounds for len {}",
                        items.len()
                    ))
                })?;
                self.charge_clone(item)
            }
            "map_get" => {
                let (entries, key) = as_map_and_key(args, "map_get")?;
                match entries.get(key) {
                    Some(v) => {
                        let cloned = self.charge_clone(v)?;
                        Ok(Value::Variant("Some".to_owned(), vec![cloned]))
                    }
                    None => Ok(Value::Variant("None".to_owned(), Vec::new())),
                }
            }
            _ => {
                let (entries, key) = as_map_and_key(args, "map_has")?;
                Ok(Value::Bool(entries.contains_key(key)))
            }
        }
    }

    fn builtin_format_io(&mut self, name: &str, args: &[Value]) -> Result<Value, UnmeasuredReason> {
        let [v] = args else {
            return Err(UnmeasuredReason::TypeError(format!(
                "`{name}` expects 1 argument"
            )));
        };
        if name == "print" {
            let remaining = self
                .engine
                .limits
                .max_output_bytes
                .saturating_sub(self.output_bytes);
            if remaining == 0 {
                return Err(UnmeasuredReason::OutputLimitExceeded);
            }
            let mut w = BoundedWriter::new(remaining - 1);
            write_value(&mut w, v).map_err(|_| UnmeasuredReason::OutputLimitExceeded)?;
            self.charge_output(w.buf.len().saturating_add(1))?;
            Ok(Value::Unit)
        } else {
            self.charge_memory(std::mem::size_of::<Value>())?;
            let remaining = self
                .engine
                .limits
                .max_memory_bytes
                .saturating_sub(self.memory_bytes);
            let mut w = BoundedWriter::new(remaining);
            write_value(&mut w, v).map_err(|_| UnmeasuredReason::MemoryLimitExceeded)?;
            self.charge_memory(w.buf.len())?;
            Ok(Value::Str(w.buf))
        }
    }

    fn eval_block(&mut self, stmts: &[Stmt], env: &mut Env) -> Result<Value, UnmeasuredReason> {
        env.push();
        let mut last = Value::Unit;
        for stmt in stmts {
            last = self.eval_stmt(stmt, env)?;
        }
        env.pop();
        Ok(last)
    }

    fn eval_stmt(&mut self, stmt: &Stmt, env: &mut Env) -> Result<Value, UnmeasuredReason> {
        self.tick()?;
        match stmt {
            Stmt::Let {
                mutable,
                name,
                value,
            } => {
                let val = self.eval_expr(value, env)?;
                self.charge_memory(std::mem::size_of::<Value>().saturating_add(name.len()))?;
                env.define(name.clone(), *mutable, val);
                Ok(Value::Unit)
            }
            Stmt::Assign { name, value } => {
                let val = self.eval_expr(value, env)?;
                env.assign(name, val)?;
                Ok(Value::Unit)
            }
            Stmt::For { var, lo, hi, body } => self.eval_for(var, lo, hi, body, env),
            Stmt::While { .. } => Err(UnmeasuredReason::NonTotalCall(
                "`while` loop is forbidden in `total def`".to_owned(),
            )),
            Stmt::Expr(expr) => self.eval_expr(expr, env),
        }
    }

    fn eval_for(
        &mut self,
        var: &str,
        lo: &Expr,
        hi: &Expr,
        body: &[Stmt],
        env: &mut Env,
    ) -> Result<Value, UnmeasuredReason> {
        let lo_val = as_i64(&self.eval_expr(lo, env)?, "for range start")?;
        let hi_val = as_i64(&self.eval_expr(hi, env)?, "for range end")?;
        let mut i = lo_val;
        while i < hi_val {
            self.tick()?;
            env.push();
            env.define(var.to_owned(), false, Value::Int(i));
            for s in body {
                self.eval_stmt(s, env)?;
            }
            env.pop();
            i = i.checked_add(1).ok_or_else(|| {
                UnmeasuredReason::RuntimeError("loop counter overflow".to_owned())
            })?;
        }
        Ok(Value::Unit)
    }

    fn eval_expr(&mut self, expr: &Expr, env: &mut Env) -> Result<Value, UnmeasuredReason> {
        self.tick()?;
        match expr {
            Expr::Unit => Ok(Value::Unit),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Int(n) => Ok(Value::Int(*n)),
            Expr::F64(x) => Ok(Value::F64(*x)),
            Expr::Str(s) => {
                self.charge_memory(std::mem::size_of::<Value>().saturating_add(s.len()))?;
                Ok(Value::Str(s.clone()))
            }
            Expr::Var(name) => self.eval_var(name, env),
            Expr::Ctor(tag, args) => self.eval_ctor(tag, args, env),
            Expr::List(items) => self.eval_list(items, env),
            Expr::Record(fields) => self.eval_record(fields, env),
            Expr::Call(name, args) => self.eval_call(name, args, env),
            Expr::Field(base, field) => self.eval_field(base, field, env),
            Expr::Index(base, idx) => self.eval_index(base, idx, env),
            Expr::Unary(op, inner) => self.eval_unary(*op, inner, env),
            Expr::Binary(op, a, b) => self.eval_bin_expr(*op, a, b, env),
            Expr::If {
                cond,
                then_branch,
                else_branch,
            } => self.eval_if(cond, then_branch, else_branch.as_deref(), env),
            Expr::Match { scrutinee, arms } => self.eval_match(scrutinee, arms, env),
            Expr::Block(stmts) => self.eval_block(stmts, env),
        }
    }

    fn eval_var(&mut self, name: &str, env: &Env) -> Result<Value, UnmeasuredReason> {
        if let Some(val) = env.get(name) {
            self.charge_clone(val)
        } else if self.fns.contains_key(name) || self.engine.hosts.contains_key(name) {
            self.call_fn(name, &[])
        } else {
            Err(UnmeasuredReason::RuntimeError(format!(
                "undefined variable `{name}`"
            )))
        }
    }

    fn eval_ctor(
        &mut self,
        tag: &str,
        args: &[Expr],
        env: &mut Env,
    ) -> Result<Value, UnmeasuredReason> {
        let header_bytes = tag
            .len()
            .saturating_add(args.len().saturating_mul(std::mem::size_of::<Value>()));
        self.charge_memory(header_bytes)?;
        let mut vals = Vec::with_capacity(args.len());
        for a in args {
            vals.push(self.eval_expr(a, env)?);
        }
        let val = match (tag, vals.as_slice()) {
            ("Pass", []) => Value::Verdict(Verdict::Pass),
            ("Fail", [Value::Str(msg)]) => Value::Verdict(Verdict::Fail(msg.clone())),
            ("Unmeasured", [Value::Str(msg)]) => Value::Verdict(Verdict::Unmeasured(
                UnmeasuredReason::RuntimeError(msg.clone()),
            )),
            _ => Value::Variant(tag.to_owned(), vals),
        };
        Ok(val)
    }

    fn eval_list(&mut self, items: &[Expr], env: &mut Env) -> Result<Value, UnmeasuredReason> {
        self.charge_memory(items.len().saturating_mul(std::mem::size_of::<Value>()))?;
        let mut vals = Vec::with_capacity(items.len());
        for item in items {
            vals.push(self.eval_expr(item, env)?);
        }
        Ok(Value::Vec(vals))
    }

    fn eval_record(
        &mut self,
        fields: &[(String, Expr)],
        env: &mut Env,
    ) -> Result<Value, UnmeasuredReason> {
        let overhead = fields.iter().fold(0usize, |acc, (k, _)| {
            acc.saturating_add(k.len())
                .saturating_add(std::mem::size_of::<Value>())
        });
        self.charge_memory(overhead)?;
        let mut map = BTreeMap::new();
        for (k, e) in fields {
            map.insert(k.clone(), self.eval_expr(e, env)?);
        }
        Ok(Value::Map(map))
    }

    fn eval_call(
        &mut self,
        name: &str,
        args: &[Expr],
        env: &mut Env,
    ) -> Result<Value, UnmeasuredReason> {
        self.charge_memory(args.len().saturating_mul(std::mem::size_of::<Value>()))?;
        let mut vals = Vec::with_capacity(args.len());
        for a in args {
            vals.push(self.eval_expr(a, env)?);
        }
        self.call_fn(name, &vals)
    }

    fn eval_field(
        &mut self,
        base: &Expr,
        field: &str,
        env: &mut Env,
    ) -> Result<Value, UnmeasuredReason> {
        let v = self.eval_expr(base, env)?;
        match v {
            Value::Map(m) | Value::Record(_, m) => {
                let item = m.get(field).ok_or_else(|| {
                    UnmeasuredReason::RuntimeError(format!("missing field `{field}`"))
                })?;
                self.charge_clone(item)
            }
            Value::Vec(items) if field == "len" => Ok(Value::Int(items.len() as i64)),
            Value::Str(s) if field == "len" => Ok(Value::Int(s.len() as i64)),
            other => Err(UnmeasuredReason::TypeError(format!(
                "cannot access field `{field}` on {}",
                other.type_name()
            ))),
        }
    }

    fn eval_index(
        &mut self,
        base: &Expr,
        idx: &Expr,
        env: &mut Env,
    ) -> Result<Value, UnmeasuredReason> {
        let v = self.eval_expr(base, env)?;
        let i = self.eval_expr(idx, env)?;
        match v {
            Value::Vec(items) => {
                let k = as_nonneg_usize(&i, "index")?;
                let item = items.get(k).ok_or_else(|| {
                    UnmeasuredReason::RuntimeError(format!(
                        "index {k} out of bounds for len {}",
                        items.len()
                    ))
                })?;
                self.charge_clone(item)
            }
            Value::Map(m) | Value::Record(_, m) => {
                let Value::Str(key) = i else {
                    return Err(UnmeasuredReason::TypeError(
                        "map index must be Str".to_owned(),
                    ));
                };
                let item = m.get(&key).ok_or_else(|| {
                    UnmeasuredReason::RuntimeError(format!("missing key `{key}`"))
                })?;
                self.charge_clone(item)
            }
            other => Err(UnmeasuredReason::TypeError(format!(
                "cannot index {}",
                other.type_name()
            ))),
        }
    }

    fn eval_unary(
        &mut self,
        op: UnOp,
        inner: &Expr,
        env: &mut Env,
    ) -> Result<Value, UnmeasuredReason> {
        let v = self.eval_expr(inner, env)?;
        match (op, v) {
            (UnOp::Neg, Value::Int(n)) => n
                .checked_neg()
                .map(Value::Int)
                .ok_or_else(|| UnmeasuredReason::RuntimeError("integer overflow".to_owned())),
            (UnOp::Neg, Value::Nat(n)) => i64::try_from(-i128::from(n))
                .map(Value::Int)
                .map_err(|_| UnmeasuredReason::RuntimeError("integer overflow".to_owned())),
            (UnOp::Neg, Value::F64(x)) => Ok(Value::F64(-x)),
            (UnOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
            (op, other) => Err(UnmeasuredReason::TypeError(format!(
                "invalid unary op {op:?} on {}",
                other.type_name()
            ))),
        }
    }

    fn eval_bin_expr(
        &mut self,
        op: BinOp,
        a: &Expr,
        b: &Expr,
        env: &mut Env,
    ) -> Result<Value, UnmeasuredReason> {
        if matches!(op, BinOp::And | BinOp::Or) {
            return self.eval_logical(op, a, b, env);
        }
        let lv = self.eval_expr(a, env)?;
        let rv = self.eval_expr(b, env)?;
        self.eval_binary(op, lv, rv)
    }

    fn eval_logical(
        &mut self,
        op: BinOp,
        a: &Expr,
        b: &Expr,
        env: &mut Env,
    ) -> Result<Value, UnmeasuredReason> {
        let label = if op == BinOp::And { "&&" } else { "||" };
        let Value::Bool(lb) = self.eval_expr(a, env)? else {
            return Err(UnmeasuredReason::TypeError(format!(
                "`{label}` expects Bool"
            )));
        };
        if (op == BinOp::And && !lb) || (op == BinOp::Or && lb) {
            return Ok(Value::Bool(lb));
        }
        let Value::Bool(rb) = self.eval_expr(b, env)? else {
            return Err(UnmeasuredReason::TypeError(format!(
                "`{label}` expects Bool"
            )));
        };
        Ok(Value::Bool(rb))
    }

    fn eval_if(
        &mut self,
        cond: &Expr,
        then_branch: &Expr,
        else_branch: Option<&Expr>,
        env: &mut Env,
    ) -> Result<Value, UnmeasuredReason> {
        let Value::Bool(c) = self.eval_expr(cond, env)? else {
            return Err(UnmeasuredReason::TypeError(
                "`if` condition must be Bool".to_owned(),
            ));
        };
        if c {
            self.eval_expr(then_branch, env)
        } else if let Some(eb) = else_branch {
            self.eval_expr(eb, env)
        } else {
            Ok(Value::Unit)
        }
    }

    fn eval_match(
        &mut self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        env: &mut Env,
    ) -> Result<Value, UnmeasuredReason> {
        let val = self.eval_expr(scrutinee, env)?;
        for arm in arms {
            let mut bindings = Vec::new();
            if match_pattern(&arm.pat, &val, &mut bindings) {
                env.push();
                let res = self.bind_and_eval_arm(&bindings, &arm.body, env);
                env.pop();
                return res;
            }
        }
        Err(UnmeasuredReason::RuntimeError(
            "non-exhaustive `match` expression".to_owned(),
        ))
    }

    fn bind_and_eval_arm(
        &mut self,
        bindings: &[(String, BoundVal<'_>)],
        body: &Expr,
        env: &mut Env,
    ) -> Result<Value, UnmeasuredReason> {
        for (k, bv) in bindings {
            let owned = match bv {
                BoundVal::Val(v) => self.charge_clone(v)?,
                BoundVal::Str(s) => {
                    self.charge_memory(std::mem::size_of::<Value>().saturating_add(s.len()))?;
                    Value::Str((*s).to_owned())
                }
                BoundVal::Unmeasured(reason) => {
                    let remaining = self
                        .engine
                        .limits
                        .max_memory_bytes
                        .saturating_sub(self.memory_bytes);
                    let mut w = BoundedWriter::new(remaining);
                    write!(w, "{reason}").map_err(|_| UnmeasuredReason::MemoryLimitExceeded)?;
                    self.charge_memory(std::mem::size_of::<Value>().saturating_add(w.buf.len()))?;
                    Value::Str(w.buf)
                }
            };
            env.define(k.clone(), false, owned);
        }
        self.eval_expr(body, env)
    }

    fn eval_binary(&mut self, op: BinOp, lv: Value, rv: Value) -> Result<Value, UnmeasuredReason> {
        match (op, lv, rv) {
            (BinOp::Eq, a, b) => Ok(Value::Bool(values_equal(&a, &b))),
            (BinOp::Ne, a, b) => Ok(Value::Bool(!values_equal(&a, &b))),
            (BinOp::Add, Value::Str(a), Value::Str(b)) => {
                let len = a.len().saturating_add(b.len());
                self.charge_memory(len)?;
                let mut out = String::with_capacity(len);
                out.push_str(&a);
                out.push_str(&b);
                Ok(Value::Str(out))
            }
            (op, Value::Int(a), Value::Int(b)) => eval_int_bin(op, a, b),
            (op, Value::Nat(a), Value::Nat(b)) => eval_nat_bin(op, a, b),
            (op, Value::Int(a), Value::Nat(b)) => {
                eval_mixed_int_bin(op, i128::from(a), i128::from(b))
            }
            (op, Value::Nat(a), Value::Int(b)) => {
                eval_mixed_int_bin(op, i128::from(a), i128::from(b))
            }
            (op, Value::F64(a), Value::F64(b)) => eval_f64_bin(op, a, b),
            (op, a, b) => Err(UnmeasuredReason::TypeError(format!(
                "invalid binary op {op:?} on {} and {}",
                a.type_name(),
                b.type_name()
            ))),
        }
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int(x), Value::Nat(y)) | (Value::Nat(y), Value::Int(x)) => {
            i128::from(*x) == i128::from(*y)
        }
        (Value::Vec(xs), Value::Vec(ys)) => {
            xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| values_equal(x, y))
        }
        (Value::Map(xs), Value::Map(ys)) => {
            xs.len() == ys.len()
                && xs
                    .iter()
                    .zip(ys)
                    .all(|((kx, vx), (ky, vy))| kx == ky && values_equal(vx, vy))
        }
        (Value::Record(nx, xs), Value::Record(ny, ys)) => {
            nx == ny
                && xs.len() == ys.len()
                && xs
                    .iter()
                    .zip(ys)
                    .all(|((kx, vx), (ky, vy))| kx == ky && values_equal(vx, vy))
        }
        (Value::Variant(tx, xs), Value::Variant(ty, ys)) => {
            tx == ty && xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| values_equal(x, y))
        }
        _ => a == b,
    }
}

fn builtin_len(name: &str, args: &[Value]) -> Result<Value, UnmeasuredReason> {
    let [v] = args else {
        return Err(UnmeasuredReason::TypeError(format!(
            "`{name}` expects 1 argument"
        )));
    };
    let n = match v {
        Value::Str(s) => s.len(),
        Value::Vec(items) => items.len(),
        Value::Map(m) | Value::Record(_, m) => m.len(),
        other => {
            return Err(UnmeasuredReason::TypeError(format!(
                "`{name}` unsupported on {}",
                other.type_name()
            )))
        }
    };
    Ok(Value::Int(n as i64))
}

fn as_i128_num(val: &Value, ctx: &str) -> Result<i128, UnmeasuredReason> {
    match val {
        Value::Int(n) => Ok(i128::from(*n)),
        Value::Nat(n) => Ok(i128::from(*n)),
        other => Err(UnmeasuredReason::TypeError(format!(
            "`{ctx}` expects Int or Nat, got {}",
            other.type_name()
        ))),
    }
}

fn i128_to_value(n: i128, prefer_nat: bool) -> Result<Value, UnmeasuredReason> {
    if prefer_nat {
        u64::try_from(n)
            .map(Value::Nat)
            .map_err(|_| UnmeasuredReason::RuntimeError("integer overflow".to_owned()))
    } else {
        i64::try_from(n)
            .map(Value::Int)
            .map_err(|_| UnmeasuredReason::RuntimeError("integer overflow".to_owned()))
    }
}

fn builtin_math(name: &str, args: &[Value]) -> Result<Value, UnmeasuredReason> {
    match name {
        "abs" => {
            let [v] = args else {
                return Err(UnmeasuredReason::TypeError(
                    "`abs` expects Int or Nat".to_owned(),
                ));
            };
            match v {
                Value::Int(n) => n
                    .checked_abs()
                    .map(Value::Int)
                    .ok_or_else(|| UnmeasuredReason::RuntimeError("integer overflow".to_owned())),
                Value::Nat(n) => Ok(Value::Nat(*n)),
                other => Err(UnmeasuredReason::TypeError(format!(
                    "`abs` expects Int or Nat, got {}",
                    other.type_name()
                ))),
            }
        }
        "min" | "max" => {
            let [a, b] = args else {
                return Err(UnmeasuredReason::TypeError(format!(
                    "`{name}` expects 2 integer arguments"
                )));
            };
            let ai = as_i128_num(a, name)?;
            let bi = as_i128_num(b, name)?;
            let chosen = if name == "min" {
                ai.min(bi)
            } else {
                ai.max(bi)
            };
            let both_nat = matches!((a, b), (Value::Nat(_), Value::Nat(_)));
            i128_to_value(chosen, both_nat)
        }
        _ => Err(UnmeasuredReason::RuntimeError(format!(
            "unknown math function `{name}`"
        ))),
    }
}

fn as_map_and_key<'a>(
    args: &'a [Value],
    name: &str,
) -> Result<(&'a BTreeMap<String, Value>, &'a str), UnmeasuredReason> {
    let [map, Value::Str(key)] = args else {
        return Err(UnmeasuredReason::TypeError(format!(
            "`{name}` expects (Map, Str)"
        )));
    };
    match map {
        Value::Map(m) | Value::Record(_, m) => Ok((m, key.as_str())),
        other => Err(UnmeasuredReason::TypeError(format!(
            "`{name}` expects Map or Record, got {}",
            other.type_name()
        ))),
    }
}

fn eval_int_bin(op: BinOp, a: i64, b: i64) -> Result<Value, UnmeasuredReason> {
    let out = match op {
        BinOp::Lt => return Ok(Value::Bool(a < b)),
        BinOp::Le => return Ok(Value::Bool(a <= b)),
        BinOp::Gt => return Ok(Value::Bool(a > b)),
        BinOp::Ge => return Ok(Value::Bool(a >= b)),
        BinOp::Add => a.checked_add(b),
        BinOp::Sub => a.checked_sub(b),
        BinOp::Mul => a.checked_mul(b),
        BinOp::Div => {
            if b == 0 {
                return Err(UnmeasuredReason::RuntimeError(
                    "division by zero".to_owned(),
                ));
            }
            a.checked_div(b)
        }
        BinOp::Rem => {
            if b == 0 {
                return Err(UnmeasuredReason::RuntimeError(
                    "division by zero".to_owned(),
                ));
            }
            a.checked_rem(b)
        }
        other => {
            return Err(UnmeasuredReason::TypeError(format!(
                "invalid binary op {other:?} on Int and Int"
            )));
        }
    };
    out.map(Value::Int)
        .ok_or_else(|| UnmeasuredReason::RuntimeError("integer overflow".to_owned()))
}

fn eval_nat_bin(op: BinOp, a: u64, b: u64) -> Result<Value, UnmeasuredReason> {
    match op {
        BinOp::Lt => Ok(Value::Bool(a < b)),
        BinOp::Le => Ok(Value::Bool(a <= b)),
        BinOp::Gt => Ok(Value::Bool(a > b)),
        BinOp::Ge => Ok(Value::Bool(a >= b)),
        BinOp::Add => a
            .checked_add(b)
            .map(Value::Nat)
            .ok_or_else(|| UnmeasuredReason::RuntimeError("integer overflow".to_owned())),
        BinOp::Sub => a
            .checked_sub(b)
            .map(Value::Nat)
            .ok_or_else(|| UnmeasuredReason::RuntimeError("integer underflow".to_owned())),
        BinOp::Mul => a
            .checked_mul(b)
            .map(Value::Nat)
            .ok_or_else(|| UnmeasuredReason::RuntimeError("integer overflow".to_owned())),
        BinOp::Div => a
            .checked_div(b)
            .map(Value::Nat)
            .ok_or_else(|| UnmeasuredReason::RuntimeError("division by zero".to_owned())),
        BinOp::Rem => a
            .checked_rem(b)
            .map(Value::Nat)
            .ok_or_else(|| UnmeasuredReason::RuntimeError("division by zero".to_owned())),
        other => Err(UnmeasuredReason::TypeError(format!(
            "invalid binary op {other:?} on Nat and Nat"
        ))),
    }
}

fn eval_mixed_int_bin(op: BinOp, a: i128, b: i128) -> Result<Value, UnmeasuredReason> {
    let out = match op {
        BinOp::Lt => return Ok(Value::Bool(a < b)),
        BinOp::Le => return Ok(Value::Bool(a <= b)),
        BinOp::Gt => return Ok(Value::Bool(a > b)),
        BinOp::Ge => return Ok(Value::Bool(a >= b)),
        BinOp::Add => a.checked_add(b),
        BinOp::Sub => a.checked_sub(b),
        BinOp::Mul => a.checked_mul(b),
        BinOp::Div => {
            if b == 0 {
                return Err(UnmeasuredReason::RuntimeError(
                    "division by zero".to_owned(),
                ));
            }
            a.checked_div(b)
        }
        BinOp::Rem => {
            if b == 0 {
                return Err(UnmeasuredReason::RuntimeError(
                    "division by zero".to_owned(),
                ));
            }
            a.checked_rem(b)
        }
        other => {
            return Err(UnmeasuredReason::TypeError(format!(
                "invalid binary op {other:?} on integers"
            )));
        }
    };
    let n = out.ok_or_else(|| UnmeasuredReason::RuntimeError("integer overflow".to_owned()))?;
    i128_to_value(n, false)
}

fn eval_f64_bin(op: BinOp, a: f64, b: f64) -> Result<Value, UnmeasuredReason> {
    match op {
        BinOp::Add => Ok(Value::F64(a + b)),
        BinOp::Sub => Ok(Value::F64(a - b)),
        BinOp::Mul => Ok(Value::F64(a * b)),
        BinOp::Div => Ok(Value::F64(a / b)),
        BinOp::Lt => Ok(Value::Bool(a < b)),
        BinOp::Le => Ok(Value::Bool(a <= b)),
        BinOp::Gt => Ok(Value::Bool(a > b)),
        BinOp::Ge => Ok(Value::Bool(a >= b)),
        other => Err(UnmeasuredReason::TypeError(format!(
            "invalid binary op {other:?} on F64 and F64"
        ))),
    }
}

fn as_i64(val: &Value, ctx: &str) -> Result<i64, UnmeasuredReason> {
    match val {
        Value::Int(n) => Ok(*n),
        Value::Nat(n) => i64::try_from(*n)
            .map_err(|_| UnmeasuredReason::RuntimeError(format!("{ctx}: integer overflow"))),
        other => Err(UnmeasuredReason::TypeError(format!(
            "{ctx}: expected Int, got {}",
            other.type_name()
        ))),
    }
}

fn as_nonneg_usize(val: &Value, ctx: &str) -> Result<usize, UnmeasuredReason> {
    match val {
        Value::Int(n) if *n >= 0 => usize::try_from(*n)
            .map_err(|_| UnmeasuredReason::TypeError(format!("{ctx}: Int overflows usize"))),
        Value::Nat(n) => usize::try_from(*n)
            .map_err(|_| UnmeasuredReason::TypeError(format!("{ctx}: Nat overflows usize"))),
        Value::Int(n) => Err(UnmeasuredReason::RuntimeError(format!(
            "{ctx}: negative index/count {n}"
        ))),
        other => Err(UnmeasuredReason::TypeError(format!(
            "{ctx}: expected Int/Nat, got {}",
            other.type_name()
        ))),
    }
}

struct BoundedWriter {
    buf: String,
    limit: usize,
}

impl BoundedWriter {
    fn new(limit: usize) -> Self {
        Self {
            buf: String::new(),
            limit,
        }
    }
}

impl fmt::Write for BoundedWriter {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if self.buf.len().saturating_add(s.len()) > self.limit {
            return Err(fmt::Error);
        }
        self.buf.push_str(s);
        Ok(())
    }
}

fn write_value(w: &mut BoundedWriter, v: &Value) -> fmt::Result {
    match v {
        Value::Unit => w.write_str("()"),
        Value::Bool(b) => write!(w, "{b}"),
        Value::Int(n) => write!(w, "{n}"),
        Value::Nat(n) => write!(w, "{n}"),
        Value::F64(x) => write!(w, "{x}"),
        Value::Str(s) => w.write_str(s),
        Value::Vec(items) => write_seq(w, "[", "]", items),
        Value::Map(entries) => write_map(w, entries),
        Value::Record(name, fields) => {
            w.write_str(name)?;
            write_map(w, fields)
        }
        Value::Variant(tag, args) => {
            w.write_str(tag)?;
            if !args.is_empty() {
                write_seq(w, "(", ")", args)?;
            }
            Ok(())
        }
        Value::Verdict(verdict) => match verdict {
            Verdict::Pass => w.write_str("Pass"),
            Verdict::Fail(msg) => write!(w, "Fail({msg})"),
            Verdict::Unmeasured(reason) => write!(w, "Unmeasured({reason})"),
        },
    }
}

fn write_seq(w: &mut BoundedWriter, open: &str, close: &str, items: &[Value]) -> fmt::Result {
    w.write_str(open)?;
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            w.write_str(", ")?;
        }
        write_value(w, item)?;
    }
    w.write_str(close)
}

fn write_map(w: &mut BoundedWriter, entries: &BTreeMap<String, Value>) -> fmt::Result {
    w.write_str("{")?;
    for (idx, (k, v)) in entries.iter().enumerate() {
        if idx > 0 {
            w.write_str(", ")?;
        }
        w.write_str(k)?;
        w.write_str(": ")?;
        write_value(w, v)?;
    }
    w.write_str("}")
}

enum BoundVal<'v> {
    Val(&'v Value),
    Str(&'v str),
    Unmeasured(&'v UnmeasuredReason),
}

fn match_pattern<'v>(
    pat: &Pattern,
    val: &'v Value,
    bindings: &mut Vec<(String, BoundVal<'v>)>,
) -> bool {
    match (pat, val) {
        (Pattern::Wild, _) => true,
        (Pattern::Var(name), v) => {
            bindings.push((name.clone(), BoundVal::Val(v)));
            true
        }
        (Pattern::Bool(a), Value::Bool(b)) => a == b,
        (Pattern::Int(a), Value::Int(b)) => a == b,
        (Pattern::Int(a), Value::Nat(b)) => i128::from(*a) == i128::from(*b),
        (Pattern::Str(a), Value::Str(b)) => a == b,
        (Pattern::Variant(tag, pats), Value::Variant(vtag, vargs))
            if tag == vtag && pats.len() == vargs.len() =>
        {
            pats.iter()
                .zip(vargs)
                .all(|(p, v)| match_pattern(p, v, bindings))
        }
        (Pattern::Variant(tag, pats), Value::Verdict(Verdict::Pass))
            if tag == "Pass" && pats.is_empty() =>
        {
            true
        }
        (Pattern::Variant(tag, pats), Value::Verdict(Verdict::Fail(msg)))
            if tag == "Fail" && pats.len() == 1 =>
        {
            match_str_pattern(&pats[0], msg, bindings)
        }
        (Pattern::Variant(tag, pats), Value::Verdict(Verdict::Unmeasured(reason)))
            if tag == "Unmeasured" && pats.len() == 1 =>
        {
            match_unmeasured_pattern(&pats[0], reason, bindings)
        }
        _ => false,
    }
}

fn match_str_pattern<'v>(
    pat: &Pattern,
    s: &'v str,
    bindings: &mut Vec<(String, BoundVal<'v>)>,
) -> bool {
    match pat {
        Pattern::Wild => true,
        Pattern::Var(name) => {
            bindings.push((name.clone(), BoundVal::Str(s)));
            true
        }
        Pattern::Str(expected) => expected == s,
        _ => false,
    }
}

fn match_unmeasured_pattern<'v>(
    pat: &Pattern,
    reason: &'v UnmeasuredReason,
    bindings: &mut Vec<(String, BoundVal<'v>)>,
) -> bool {
    match pat {
        Pattern::Wild => true,
        Pattern::Var(name) => {
            bindings.push((name.clone(), BoundVal::Unmeasured(reason)));
            true
        }
        Pattern::Str(expected) => {
            let mut w = BoundedWriter::new(expected.len());
            write!(w, "{reason}").is_ok() && w.buf == *expected
        }
        _ => false,
    }
}
