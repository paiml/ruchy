//! The structs and enums of a program, and `Held`: the pointer by which a type
//! holds values of itself. Rust frees what a pointer holds by a call for each
//! level, which overflows the stack for a value of a million levels.

use super::{bare, listed, plain, read, reg_ty, Emit, R};
use crate::ir::{Func, Module, Reg};
use crate::types::{Size, Ty, TypeDef, TypeDefBody};
use std::fmt::Write as _;

pub(super) const MAX_MONO_TYPES: usize = 1024;
const MAX_TYPE_NODES: usize = 4096;
const MAX_REGULAR_STATES: usize = 2048;
const MAX_TOTAL_NODES: usize = 65_536;

fn mix(h: &mut u64, v: u64) {
    *h = (*h ^ v).wrapping_mul(0x100000001b3);
}

fn hash_str(s: &str, h: &mut u64) {
    for &b in s.as_bytes() {
        mix(h, b as u64);
    }
    mix(h, 0xff);
}

fn hash_tys(ts: &[Ty], h: &mut u64) {
    mix(h, ts.len() as u64);
    for t in ts {
        hash_ty(t, h);
    }
}

fn hash_ty(t: &Ty, h: &mut u64) {
    match t {
        Ty::Int => mix(h, 1),
        Ty::Nat => mix(h, 2),
        Ty::F64 => mix(h, 3),
        Ty::F32 => mix(h, 4),
        Ty::Bool => mix(h, 5),
        Ty::Str => mix(h, 6),
        Ty::Fin(_) => mix(h, 7),
        Ty::Var(v) => {
            mix(h, 8);
            mix(h, *v as u64);
        }
        Ty::Param(s) => {
            mix(h, 9);
            hash_str(s, h);
        }
        Ty::Vec(e, _) => {
            mix(h, 10);
            hash_ty(e, h);
        }
        Ty::Secret(e) => {
            mix(h, 11);
            hash_ty(e, h);
        }
        Ty::Tuple(xs) => {
            mix(h, 12);
            hash_tys(xs, h);
        }
        Ty::Named(n, xs) => {
            mix(h, 13);
            hash_str(n, h);
            hash_tys(xs, h);
        }
        Ty::Fn(ps, r) => {
            mix(h, 14);
            hash_tys(ps, h);
            hash_ty(r, h);
        }
    }
}

pub(super) fn hash_ty_val(t: &Ty) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    hash_ty(t, &mut h);
    h
}

fn hash_state(name: &str, args: &[Ty]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    hash_str(name, &mut h);
    hash_tys(args, &mut h);
    h
}

fn collect_edges_all(ts: &[Ty], names: &[&str], out: &mut Vec<usize>) {
    for t in ts {
        collect_edges(t, names, out);
    }
}

fn collect_edges(t: &Ty, names: &[&str], out: &mut Vec<usize>) {
    match t {
        Ty::Vec(e, _) | Ty::Secret(e) => collect_edges(e, names, out),
        Ty::Tuple(xs) => collect_edges_all(xs, names, out),
        Ty::Fn(ps, r) => {
            collect_edges_all(ps, names, out);
            collect_edges(r, names, out);
        }
        Ty::Named(n, xs) => {
            if let Ok(j) = names.binary_search(&n.as_str()) {
                if !out.contains(&j) {
                    out.push(j);
                }
            }
            collect_edges_all(xs, names, out);
        }
        _ => {}
    }
}

fn build_type_graph(module: &Module) -> (Vec<&str>, Vec<Vec<usize>>) {
    let mut names = Vec::with_capacity(module.types.len());
    for k in module.types.keys() {
        names.push(k.as_str());
    }
    let mut adj = Vec::with_capacity(names.len());
    for def in module.types.values() {
        let mut edges = Vec::new();
        match &def.body {
            TypeDefBody::Record(fs) => {
                for (_, ft) in fs {
                    collect_edges(ft, &names, &mut edges);
                }
            }
            TypeDefBody::Variants(vs) => {
                for (_, vts) in vs {
                    collect_edges_all(vts, &names, &mut edges);
                }
            }
        }
        adj.push(edges);
    }
    (names, adj)
}

struct Tarjan<'a> {
    adj: &'a [Vec<usize>],
    next_idx: usize,
    index: Vec<usize>,
    low: Vec<usize>,
    on_stack: Vec<bool>,
    stack: Vec<usize>,
    scc_id: Vec<usize>,
    scc_size: Vec<usize>,
}

fn tarjan_pop(t: &mut Tarjan<'_>, v: usize) {
    let id = t.scc_size.len();
    let mut sz = 0usize;
    while let Some(w) = t.stack.pop() {
        t.on_stack[w] = false;
        t.scc_id[w] = id;
        sz += 1;
        if w == v {
            break;
        }
    }
    t.scc_size.push(sz);
}

fn tarjan_visit(t: &mut Tarjan<'_>, v: usize) {
    t.index[v] = t.next_idx;
    t.low[v] = t.next_idx;
    t.next_idx += 1;
    t.stack.push(v);
    t.on_stack[v] = true;
    for &w in &t.adj[v] {
        if t.index[w] == usize::MAX {
            tarjan_visit(t, w);
            if t.low[w] < t.low[v] {
                t.low[v] = t.low[w];
            }
        } else if t.on_stack[w] && t.index[w] < t.low[v] {
            t.low[v] = t.index[w];
        }
    }
    if t.low[v] == t.index[v] {
        tarjan_pop(t, v);
    }
}

fn compute_sccs(adj: &[Vec<usize>]) -> (Vec<usize>, Vec<usize>) {
    let n = adj.len();
    let mut t = Tarjan {
        adj,
        next_idx: 0,
        index: vec![usize::MAX; n],
        low: vec![0; n],
        on_stack: vec![false; n],
        stack: Vec::with_capacity(n),
        scc_id: vec![0; n],
        scc_size: Vec::new(),
    };
    for v in 0..n {
        if t.index[v] == usize::MAX {
            tarjan_visit(&mut t, v);
        }
    }
    (t.scc_id, t.scc_size)
}

fn charge_all(ts: &[Ty], budget: &mut usize) -> bool {
    for t in ts {
        if !charge_nodes(t, budget) {
            return false;
        }
    }
    true
}

fn charge_nodes(t: &Ty, budget: &mut usize) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    match t {
        Ty::Vec(e, _) | Ty::Secret(e) => charge_nodes(e, budget),
        Ty::Tuple(xs) | Ty::Named(_, xs) => charge_all(xs, budget),
        Ty::Fn(ps, r) => charge_all(ps, budget) && charge_nodes(r, budget),
        _ => true,
    }
}

fn any_contains_param(ts: &[Ty], name: &str) -> bool {
    for t in ts {
        if contains_param(t, name) {
            return true;
        }
    }
    false
}

fn contains_param(t: &Ty, name: &str) -> bool {
    match t {
        Ty::Param(p) => p == name,
        Ty::Vec(e, _) | Ty::Secret(e) => contains_param(e, name),
        Ty::Tuple(xs) | Ty::Named(_, xs) => any_contains_param(xs, name),
        Ty::Fn(ps, r) => any_contains_param(ps, name) || contains_param(r, name),
        _ => false,
    }
}

fn args_grow(args: &[Ty], params: &[String]) -> bool {
    for (i, arg) in args.iter().enumerate() {
        if let Some(p) = params.get(i) {
            if !matches!(bare(arg), Ty::Param(_)) && contains_param(arg, p) {
                return true;
            }
        }
    }
    false
}

fn subst_param(
    t: &Ty,
    name: &str,
    params: &[String],
    args: &[Ty],
    budget: &mut usize,
) -> Option<Ty> {
    for (i, p) in params.iter().enumerate() {
        if p == name && i < args.len() {
            if charge_nodes(&args[i], budget) {
                return Some(args[i].clone());
            }
            return None;
        }
    }
    Some(t.clone())
}

fn subst_ty(t: &Ty, params: &[String], args: &[Ty], budget: &mut usize) -> Option<Ty> {
    if *budget == 0 {
        return None;
    }
    *budget -= 1;
    Some(match t {
        Ty::Param(name) => subst_param(t, name, params, args, budget)?,
        Ty::Vec(e, _) => Ty::Vec(Box::new(subst_ty(e, params, args, budget)?), Size::Unknown),
        Ty::Secret(e) => Ty::secret(subst_ty(e, params, args, budget)?),
        Ty::Tuple(ts) => Ty::Tuple(subst_tys(ts, params, args, budget)?),
        Ty::Named(n, ts) => Ty::Named(n.clone(), subst_tys(ts, params, args, budget)?),
        Ty::Fn(ps, r) => Ty::Fn(
            subst_tys(ps, params, args, budget)?,
            Box::new(subst_ty(r, params, args, budget)?),
        ),
        _ => t.clone(),
    })
}

fn subst_tys(ts: &[Ty], params: &[String], args: &[Ty], budget: &mut usize) -> Option<Vec<Ty>> {
    let mut out = Vec::with_capacity(ts.len());
    for t in ts {
        out.push(subst_ty(t, params, args, budget)?);
    }
    Some(out)
}

/// Bounded type-parameter substitution for `Emit::fields`.
pub(super) fn subst_bounded(t: &Ty, params: &[String], args: &[Ty], name: &str) -> R<Ty> {
    let mut budget = MAX_TYPE_NODES;
    subst_ty(t, params, args, &mut budget).ok_or_else(|| {
        format!("type `{name}` exceeds maximum expanded type size ({MAX_TYPE_NODES})")
    })
}

struct CheckState<'a> {
    names: &'a [&'a str],
    scc_id: &'a [usize],
    root_scc: usize,
    root: &'a str,
    root_params: &'a [String],
    seen: Vec<(&'a str, u64, Vec<Ty>)>,
    total_nodes: usize,
}

fn push_named_all(st: &mut CheckState<'_>, ts: &[Ty]) -> R<()> {
    for t in ts {
        push_named(st, t)?;
    }
    Ok(())
}

fn record_named(st: &mut CheckState<'_>, name: &str, args: &[Ty]) -> R<()> {
    let Ok(idx) = st.names.binary_search(&name) else {
        return push_named_all(st, args);
    };
    if st.scc_id[idx] != st.root_scc {
        return push_named_all(st, args);
    }
    let k = st.names[idx];
    if k == st.root && args_grow(args, st.root_params) {
        return Err(format!(
            "non-regular recursive type `{}` grows its type arguments and cannot be monomorphized",
            st.root
        ));
    }
    let h = hash_state(k, args);
    for (sn, sh, sa) in &st.seen {
        if *sh == h && *sn == k && sa == args {
            return Ok(());
        }
    }
    if st.seen.len() >= MAX_REGULAR_STATES {
        return Err(format!(
            "non-regular recursive type `{}` exceeds monomorphization state limit ({MAX_REGULAR_STATES})",
            st.root
        ));
    }
    let mut rem = MAX_TOTAL_NODES.saturating_sub(st.total_nodes);
    if !charge_all(args, &mut rem) {
        return Err(format!(
            "non-regular recursive type `{}` exceeds monomorphization node limit ({MAX_TOTAL_NODES})",
            st.root
        ));
    }
    st.total_nodes = MAX_TOTAL_NODES - rem;
    st.seen.push((k, h, args.to_vec()));
    push_named_all(st, args)
}

fn push_named(st: &mut CheckState<'_>, t: &Ty) -> R<()> {
    match t {
        Ty::Vec(e, _) | Ty::Secret(e) => push_named(st, e),
        Ty::Tuple(xs) => push_named_all(st, xs),
        Ty::Fn(ps, r) => {
            push_named_all(st, ps)?;
            push_named(st, r)
        }
        Ty::Named(name, args) => record_named(st, name, args),
        _ => Ok(()),
    }
}

fn expand_field(st: &mut CheckState<'_>, cur_def: &TypeDef, cur_args: &[Ty], ft: &Ty) -> R<()> {
    let mut budget = MAX_TYPE_NODES;
    let Some(inst) = subst_ty(ft, &cur_def.params, cur_args, &mut budget) else {
        return Err(format!(
            "non-regular recursive type `{}` grows its type arguments and cannot be monomorphized",
            st.root
        ));
    };
    push_named(st, &inst)
}

fn check_root(
    module: &Module,
    names: &[&str],
    scc_id: &[usize],
    root_scc: usize,
    root: &str,
    def: &TypeDef,
) -> R<()> {
    let mut init = Vec::with_capacity(def.params.len());
    for p in &def.params {
        init.push(Ty::Param(p.clone()));
    }
    let h = hash_state(root, &init);
    let mut st = CheckState {
        names,
        scc_id,
        root_scc,
        root,
        root_params: &def.params,
        seen: vec![(root, h, init)],
        total_nodes: def.params.len(),
    };
    let mut idx = 0;
    while idx < st.seen.len() {
        let cur_name = st.seen[idx].0;
        let cur_args = st.seen[idx].2.clone();
        idx += 1;
        let Some(cur_def) = module.types.get(cur_name) else {
            continue;
        };
        match &cur_def.body {
            TypeDefBody::Record(fs) => {
                for (_, ft) in fs {
                    expand_field(&mut st, cur_def, &cur_args, ft)?;
                }
            }
            TypeDefBody::Variants(vs) => {
                for (_, vts) in vs {
                    for ft in vts {
                        expand_field(&mut st, cur_def, &cur_args, ft)?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Refuses non-regular (polymorphically recursive) declared types whose type
/// arguments grow along a recursion cycle.
pub(super) fn check_regular(module: &Module) -> R<()> {
    let (names, adj) = build_type_graph(module);
    let (scc_id, scc_size) = compute_sccs(&adj);
    for (i, &name) in names.iter().enumerate() {
        let is_rec = scc_size[scc_id[i]] > 1 || adj[i].contains(&i);
        if !is_rec {
            continue;
        }
        let def = &module.types[name];
        if def.params.is_empty() {
            continue;
        }
        check_root(module, &names, &scc_id, scc_id[i], name, def)?;
    }
    Ok(())
}

/// The `Held` of the emitted program.
pub(super) const RUNTIME_HELD: &str = "
/// A pointer by which a type holds values of itself. What lies more than 500
/// of them deep is put on a list and freed after the rest, not by one more call.
struct Held<T: 'static>(Option<Rc<T>>);

thread_local! {
    static DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LATER: std::cell::RefCell<Vec<Rc<dyn std::any::Any>>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl<T> Drop for Held<T> {
    #[inline]
    fn drop(&mut self) {
        if self.0.as_ref().is_none_or(|rc| Rc::strong_count(rc) > 1) {
            return;
        }
        let depth = DEPTH.get();
        if depth < 500 {
            DEPTH.set(depth + 1);
            self.0 = None;
            if depth == 0 {
                free_later();
            }
            DEPTH.set(depth);
        } else if let Some(rc) = self.0.take() {
            LATER.with_borrow_mut(|later| later.push(rc));
        }
    }
}

#[inline(never)]
fn free_later() {
    while let Some(rc) = LATER.with_borrow_mut(Vec::pop) {
        drop(rc);
    }
}

impl<T> Clone for Held<T> {
    fn clone(&self) -> Self {
        Held(self.0.clone())
    }
}

impl<T: PartialEq> PartialEq for Held<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T> std::ops::Deref for Held<T> {
    type Target = Rc<T>;
    fn deref(&self) -> &Rc<T> {
        self.0.as_ref().expect(\"it is taken only when it is freed\")
    }
}
";

impl Emit<'_> {
    /// Whether a value of type `from` can hold one of type `to`.
    fn leads(&self, from: &Ty, to: &Ty, seen: &mut Vec<Ty>) -> R<bool> {
        if !matches!(bare(from), Ty::Vec(..) | Ty::Tuple(_) | Ty::Named(..)) {
            return Ok(false);
        }
        let key = plain(from, false);
        if key == *to {
            return Ok(true);
        }
        if seen.contains(&key) {
            return Ok(false);
        }
        if seen.len() >= MAX_MONO_TYPES {
            return Err(format!(
                "type nesting limit ({MAX_MONO_TYPES}) exceeded at `{key}`"
            ));
        }
        seen.push(key);
        let parts = match bare(from) {
            Ty::Vec(item, _) => return self.leads(item, to, seen),
            Ty::Tuple(ts) => ts.clone(),
            Ty::Named(name, args) => {
                let fields = self.fields(name, args)?;
                fields.into_iter().flat_map(|(_, ts)| ts).collect()
            }
            _ => return Ok(false),
        };
        for t in &parts {
            if self.leads(t, to, seen)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether a field of type `field` in a value of type `of` is a `Held`.
    fn is_held(&self, of: &Ty, field: &Ty) -> R<bool> {
        let pointer = match bare(field) {
            Ty::Vec(..) => true,
            Ty::Named(name, _) => self.sum(name)?,
            _ => false,
        };
        Ok(pointer && self.leads(field, &plain(of, false), &mut Vec::new())?)
    }

    /// `value` as a field of type `field` in a value of type `of`.
    pub(super) fn keep(&self, of: &Ty, field: &Ty, value: String) -> R<String> {
        Ok(match self.is_held(of, field)? {
            true => format!("Held(Some({value}))"),
            false => value,
        })
    }

    /// The registers as the fields of the value in `d`.
    pub(super) fn kept(&self, f: &Func, d: Reg, items: &[Reg]) -> R<String> {
        let of = reg_ty(f, d)?;
        let kept = |r: &Reg| self.keep(of, reg_ty(f, *r)?, read(f, *r)?);
        Ok(listed(items.iter().map(kept).collect::<R<Vec<_>>>()?))
    }

    /// A copy of the field at `place` of a value of type `of`.
    pub(super) fn copied(&self, of: &Ty, field: &Ty, place: &str) -> R<String> {
        Ok(match self.is_held(of, field)? {
            true if place.contains('.') => format!("Rc::clone(&{place})"),
            true => format!("Rc::clone({place})"),
            false => format!("{place}.clone()"),
        })
    }

    fn listed_fields(&mut self, of: &Ty, ts: &[Ty]) -> R<String> {
        let mut fields = Vec::with_capacity(ts.len());
        for t in ts {
            let text = self.ty(t)?;
            fields.push(match self.is_held(of, t)? {
                true => text.replacen("Rc<", "Held<", 1),
                false => text,
            });
        }
        Ok(listed(fields))
    }

    /// Writes the structs and enums, those their fields need too.
    pub(super) fn types(&mut self) -> R<()> {
        let mut i = 0;
        while let Some((_, t)) = self.made.get(i).cloned() {
            if i >= MAX_MONO_TYPES {
                return Err(format!(
                    "type monomorphization limit ({MAX_MONO_TYPES}) exceeded at `{t}`"
                ));
            }
            let text = match &t {
                Ty::Fn(ps, r) => {
                    let (ps, r) = (self.tys(ps)?, self.ty(r)?);
                    let ps: String = ps.iter().map(|p| format!(", {p}")).collect();
                    format!(
                        "#[derive(Clone)]\nstruct T{i}(Rc<dyn Fn(&mut Rt{ps}) -> Result<{r}, Box<Fault>>>);\n\n\
                         impl PartialEq for T{i} {{\n    fn eq(&self, _: &Self) -> bool {{\n        false\n    }}\n}}"
                    )
                }
                Ty::Named(name, args) if self.sum(name)? => {
                    let mut text = format!("#[derive(Clone, PartialEq)]\nenum T{i} {{\n");
                    for (v, (_, ts)) in self.fields(name, args)?.iter().enumerate() {
                        let _ = writeln!(text, "    V{v}({}),", self.listed_fields(&t, ts)?);
                    }
                    text + "}"
                }
                Ty::Named(name, args) => {
                    let fields = self.fields(name, args)?;
                    let ts: Vec<Ty> = fields.into_iter().flat_map(|(_, ts)| ts).collect();
                    let ts = self.listed_fields(&t, &ts)?;
                    format!("#[derive(Clone, PartialEq)]\nstruct T{i}({ts});")
                }
                Ty::Tuple(ts) => {
                    let ts = self.listed_fields(&t, ts)?;
                    format!("#[derive(Clone, PartialEq)]\nstruct T{i}({ts});")
                }
                _ => return Err("a type that is no struct and no enum".to_string()),
            };
            let _ = writeln!(self.out, "\n{text}");
            i += 1;
        }
        Ok(())
    }
}
