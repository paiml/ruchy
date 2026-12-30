//! M5 (#456): Direct typed-IR-to-WASM (`wasm32-unknown-unknown`) binary
//! emitter for deterministic simulation and zero-WASI sandboxing.
//!
//! - Zero third-party crates; emits core WASM 1.0 MVP binary directly.
//! - Zero WASI imports (instantiates in bare `wasmtime` and browser `WebAssembly.instantiate`).
//! - Complete state containment in exported linear `memory` (max 64 pages = 4 MiB)
//!   plus mutable globals (`__ruchy_fault`, `__ruchy_depth`, `__ruchy_heap`).
//! - Canonical IEEE-754 `f64` (`0x7ff8_0000_0000_0000`) and `f32` (`0x7fc0_0000`) NaN.
//! - Zero `relaxed-simd` opcodes (`0xfd`).
//! - Loud compile-time refusal on unsupported constructs (zero silent fallback).

use crate::ast::UnOp;
use crate::ir::{Const, Func, Module, Op, Reg};
use crate::ordered::{Map, Set};
use crate::types::{Size, Ty, TypeDef, TypeDefBody};
use crate::vm::MAX_STACK_REGISTERS;
use shared::Shared;
use std::collections::{BTreeMap, HashMap};

const HEADER: [u8; 8] = [0, b'a', b's', b'm', 1, 0, 0, 0];
const SEC_TYPE: u8 = 1;
const SEC_FUNC: u8 = 3;
const SEC_TABLE: u8 = 4;
const SEC_MEM: u8 = 5;
const SEC_GLOBAL: u8 = 6;
const SEC_EXPORT: u8 = 7;
const SEC_ELEM: u8 = 9;
const SEC_CODE: u8 = 10;

// WASM value types
const I32: u8 = 0x7f;
const I64: u8 = 0x7e;
const F32: u8 = 0x7d;
const F64: u8 = 0x7c;

// Globals: 0 = __ruchy_fault (i32), 1 = __ruchy_depth (i32), 2 = __ruchy_heap (i32)
const G_FAULT: u32 = 0;
const G_DEPTH: u32 = 1;
const G_HEAP: u32 = 2;
/// Only in a module that counts them: see `frames`.
const G_REGS: u32 = 3;

const MAX_CALL_DEPTH: i32 = crate::vm::MAX_CALL_DEPTH as i32;
const MAX_MEM_PAGES: u32 = 64; // 4 MiB
const MAX_MEM_BYTES: i32 = (MAX_MEM_PAGES as i32) * 65536;
const HEAP_BASE: i32 = 16;

// Fault codes stored in `__ruchy_fault`
const FAULT_OVERFLOW: i32 = 1;
const FAULT_DIV_ZERO: i32 = 2;
const FAULT_INDEX: i32 = 3;
const FAULT_DEPTH: i32 = 4;
const FAULT_MEMORY: i32 = 5;
const FAULT_CONTRACT: i32 = 6;
const FAULT_REGISTERS: i32 = 7;
const TOO_WIDE: &str = "direct WASM refuses a function with more registers than a program may use";

fn uleb(out: &mut Vec<u8>, mut n: u64) {
    loop {
        let mut b = (n & 0x7f) as u8;
        n >>= 7;
        if n != 0 {
            b |= 0x80;
        }
        out.push(b);
        if n == 0 {
            break;
        }
    }
}

fn sleb(out: &mut Vec<u8>, mut n: i64) {
    loop {
        let mut b = (n & 0x7f) as u8;
        n >>= 7;
        let done = (n == 0 && b & 0x40 == 0) || (n == -1 && b & 0x40 != 0);
        if !done {
            b |= 0x80;
        }
        out.push(b);
        if done {
            break;
        }
    }
}

/// An instruction and its operand. It is written in a thousand places, so
/// the code for it is not in each of them.
#[inline(never)]
fn numbered(c: &mut Vec<u8>, op: u8, n: u64) {
    c.push(op);
    uleb(c, n);
}

/// The same for an operand with a sign.
#[inline(never)]
fn signed(c: &mut Vec<u8>, op: u8, n: i64) {
    c.push(op);
    sleb(c, n);
}

fn lget(c: &mut Vec<u8>, l: u32) {
    numbered(c, 0x20, l.into());
}
fn lset(c: &mut Vec<u8>, l: u32) {
    numbered(c, 0x21, l.into());
}
fn ltee(c: &mut Vec<u8>, l: u32) {
    numbered(c, 0x22, l.into());
}
fn i32c(c: &mut Vec<u8>, v: i32) {
    signed(c, 0x41, v.into());
}
fn i64c(c: &mut Vec<u8>, v: i64) {
    signed(c, 0x42, v);
}
#[inline(never)]
fn f64c(c: &mut Vec<u8>, v: f64) {
    c.push(0x44);
    c.extend_from_slice(&v.to_le_bytes());
}

fn push_section(out: &mut Vec<u8>, id: u8, body: &[u8]) {
    out.push(id);
    uleb(out, body.len() as u64);
    out.extend_from_slice(body);
}

fn push_name(out: &mut Vec<u8>, s: &str) {
    uleb(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

fn wasm_ty_in(
    ty: &Ty,
    types: &BTreeMap<String, TypeDef>,
    visiting: &mut Vec<String>,
) -> Result<u8, String> {
    match ty {
        Ty::Int | Ty::Nat | Ty::Fin(_) => Ok(I64),
        Ty::F64 => Ok(F64),
        Ty::F32 => Ok(F32),
        Ty::Bool => Ok(I32),
        Ty::Tuple(ts) => {
            for t in ts {
                wasm_ty_in(t, types, visiting)?;
            }
            Ok(I32)
        }
        Ty::Named(name, args) => wasm_named_ty(name, args, types, visiting),
        Ty::Fn(..) => Ok(I32),
        Ty::Vec(elem, _) => {
            wasm_ty_in(elem, types, visiting)?;
            Ok(I32)
        }
        other => Err(format!("direct WASM does not yet support type `{other}`")),
    }
}

fn wasm_named_ty(
    name: &str,
    args: &[Ty],
    types: &BTreeMap<String, TypeDef>,
    visiting: &mut Vec<String>,
) -> Result<u8, String> {
    let td = types
        .get(name)
        .ok_or_else(|| format!("direct WASM unknown type `{name}`"))?;
    if visiting.iter().any(|v| v == name) {
        return Ok(I32);
    }
    visiting.push(name.to_string());
    let sub: HashMap<String, Ty> = td
        .params
        .iter()
        .cloned()
        .zip(args.iter().cloned())
        .collect();
    let sizes: HashMap<String, Size> = HashMap::new();
    let fields: Vec<&Ty> = match &td.body {
        TypeDefBody::Record(fields) => fields.iter().map(|(_, t)| t).collect(),
        TypeDefBody::Variants(vs) => vs.iter().flat_map(|(_, ts)| ts).collect(),
    };
    for t in fields {
        wasm_ty_in(&t.subst(&sub, &sizes), types, visiting)?;
    }
    visiting.pop();
    Ok(I32)
}

fn elem_size(ty: &Ty) -> Result<i32, String> {
    match ty {
        Ty::Int | Ty::Nat | Ty::Fin(_) | Ty::F64 => Ok(8),
        Ty::F32 | Ty::Bool | Ty::Tuple(_) | Ty::Named(_, _) | Ty::Vec(..) | Ty::Fn(..) => Ok(4),
        other => Err(format!("direct WASM unsupported vector element `{other}`")),
    }
}

/// The functions the module exports: `main`, those marked `export`, and the ones asked for.
fn root_exports<'a>(
    module: &'a Module,
    by_name: &HashMap<&str, &'a Func>,
    extra_exports: &[&'a str],
) -> Result<Vec<&'a str>, String> {
    let mut root_exports: Vec<&str> = Vec::new();
    let marked = module.fns.iter().filter(|f| f.export && f.name != "main");
    for f in by_name.get("main").copied().into_iter().chain(marked) {
        if !f.effects.is_pure() {
            return Err(format!("{} `{}`", super::REFUSED, f.effects));
        }
        root_exports.push(f.name.as_str());
    }
    for &name in extra_exports {
        if !by_name.contains_key(name) {
            return Err(format!("--export `{name}` is not a function of the module"));
        }
        if !root_exports.contains(&name) {
            root_exports.push(name);
        }
    }
    if root_exports.is_empty() {
        return Err("the program has no `main`".to_string());
    }
    Ok(root_exports)
}

fn reachable<'a>(by_name: &HashMap<&str, &'a Func>, roots: &[&'a str]) -> Set<&'a str> {
    let mut reachable: Set<&str> = Set::new();
    let mut worklist: Vec<&str> = roots.to_vec();
    while let Some(name) = worklist.pop() {
        if !reachable.insert(name) {
            continue;
        }
        if let Some(f) = by_name.get(name) {
            callees(f, &mut worklist);
        }
    }
    reachable
}

/// The functions that `f` names, its contracts included.
fn callees<'a>(f: &'a Func, out: &mut Vec<&'a str>) {
    collect_callees(&f.body, out);
    for c in f.requires.iter().chain(&f.ensures) {
        collect_callees(&c.ops, out);
    }
}

type Sig = (Vec<u8>, u8);

/// The parameters and result of `f` as WASM types.
fn fn_sig(f: &Func, types: &BTreeMap<String, TypeDef>) -> Result<Sig, String> {
    let of = |ty: &Ty| wasm_ty_in(ty, types, &mut Vec::new());
    let ps = f.params.iter().map(|p| of(&f.regs[*p as usize]));
    Ok((ps.collect::<Result<_, _>>()?, of(&f.ret)?))
}

/// The index of `sig` in the type section, where it is written once.
fn intern(type_sigs: &mut Vec<Sig>, sig: Sig) -> u32 {
    let known = type_sigs.iter().position(|s| *s == sig);
    known.unwrap_or_else(|| {
        type_sigs.push(sig);
        type_sigs.len() - 1
    }) as u32
}

fn helper_def(kind: HelperKind) -> (Sig, Vec<u8>) {
    match kind {
        HelperKind::FaultLeave => (
            (vec![I32], I32),
            // fault := code; depth := depth - 1; 0
            vec![
                0, 0x20, 0, 0x24, 0, 0x23, 1, 0x41, 1, 0x6b, 0x24, 1, 0x41, 0, 0x0b,
            ],
        ),
        HelperKind::Cow => ((vec![I32, I32, I32], I32), vec_ops::build_cow_helper_body()),
        HelperKind::Threefry => (
            (vec![I32, I32], I32),
            rand_ops::build_threefry_helper_body(),
        ),
        HelperKind::U64x4ToF64x4 => (
            (vec![I32], I32),
            rand_ops::build_u64x4_to_f64x4_helper_body(),
        ),
        HelperKind::ExpF64 => ((vec![F64], F64), rand_ops::build_exp_f64_helper_body()),
        HelperKind::LnF64 => ((vec![F64], F64), rand_ops::build_ln_f64_helper_body()),
        HelperKind::SinF64 => ((vec![F64], F64), trig_ops::build_trig_helper_body(0)),
        HelperKind::CosF64 => ((vec![F64], F64), trig_ops::build_trig_helper_body(1)),
        HelperKind::Atan2F64 => (
            (vec![F64, F64], F64),
            trig_ops::build_atan2_f64_helper_body(),
        ),
        HelperKind::ErfF64 => ((vec![F64, F64], F64), trig_ops::build_erf_f64_helper_body()),
        HelperKind::FmaF32 => (
            (vec![F32, F32, F32], F32),
            trig_ops::build_fma_f32_helper_body(),
        ),
    }
}

fn append_helpers(
    helpers: &[HelperKind],
    fn_type_idxs: &[u32],
    type_sigs: &mut Vec<(Vec<u8>, u8)>,
    fn_bodies: &mut Vec<Vec<u8>>,
    sec_func: &mut Vec<u8>,
) {
    let mut helper_type_idxs = Vec::with_capacity(helpers.len());
    for &hk in helpers {
        let (sig, body) = helper_def(hk);
        fn_bodies.push(body);
        // Helpers of one signature share its type entry.
        helper_type_idxs.push(intern(type_sigs, sig));
    }
    sec_func.clear();
    uleb(sec_func, (fn_type_idxs.len() + helpers.len()) as u64);
    for &tidx in fn_type_idxs {
        uleb(sec_func, u64::from(tidx));
    }
    for tidx in helper_type_idxs {
        uleb(sec_func, u64::from(tidx));
    }
}

/// Emit a standalone `wasm32-unknown-unknown` binary (0 WASI imports)
/// directly from a verified pure Ruchy IR `Module`.
pub fn emit_direct(module: &Module, extra_exports: &[&str]) -> Result<Vec<u8>, String> {
    module.verify()?;
    // Reachability-based dead-function elimination (tree-shaking) from `main` + `export: true` + `extra_exports`.
    let by_name: HashMap<&str, &Func> = module.fns.iter().map(|f| (f.name.as_str(), f)).collect();
    let root_exports = root_exports(module, &by_name, extra_exports)?;
    let reachable = reachable(&by_name, &root_exports);
    let live_fns: Vec<&Func> = module
        .fns
        .iter()
        .filter(|f| reachable.contains(f.name.as_str()))
        .collect();

    // Deterministic function index table over live reachable functions only.
    let mut fn_index: Map<&str, u32> = Map::new();
    for (i, f) in live_fns.iter().enumerate() {
        if !f.effects.is_pure() {
            return Err(format!(
                "direct WASM refuses non-pure function `{}`",
                f.name
            ));
        }
        fn_index.insert(f.name.as_str(), i as u32);
    }

    // Intern deduplicated function signatures in SEC_TYPE so identical signatures share one type index.
    let mut type_sigs: Vec<(Vec<u8>, u8)> = Vec::new();
    let mut fn_type_idxs: Vec<u32> = Vec::with_capacity(live_fns.len());
    for f in &live_fns {
        fn_type_idxs.push(intern(&mut type_sigs, fn_sig(f, &module.types)?));
    }

    // Section 3: Function section
    let mut sec_func = Vec::new();
    uleb(&mut sec_func, live_fns.len() as u64);
    for &tidx in &fn_type_idxs {
        uleb(&mut sec_func, u64::from(tidx));
    }

    // Section 4: Table section (funcref table with live module functions for call_indirect)
    let mut sec_table = Vec::new();
    uleb(&mut sec_table, 1);
    sec_table.push(0x70); // funcref
    sec_table.push(0x01); // has max
    uleb(&mut sec_table, live_fns.len() as u64);
    uleb(&mut sec_table, live_fns.len() as u64);

    // Section 5: Memory section (1 initial page = 64 KiB, max 64 pages = 4 MiB)
    let mut sec_mem = Vec::new();
    uleb(&mut sec_mem, 1);
    sec_mem.push(0x01); // has max
    uleb(&mut sec_mem, 1);
    uleb(&mut sec_mem, u64::from(MAX_MEM_PAGES));

    // Section 6: Global section (__ruchy_fault, __ruchy_depth, __ruchy_heap, and
    // the registers in use where they can be too many)
    let counted = frames::counted(&live_fns);
    let mut sec_global = Vec::new();
    let inits = &[0i32, 0i32, HEAP_BASE, 0i32][..if counted { 4 } else { 3 }];
    uleb(&mut sec_global, inits.len() as u64);
    for &init in inits {
        sec_global.push(I32);
        sec_global.push(0x01); // mutable
        sec_global.push(0x41); // i32.const
        sleb(&mut sec_global, i64::from(init));
        sec_global.push(0x0b); // end
    }

    // Section 7: Export section (memory, globals, main, plus extra_exports)
    frames::exportable(&root_exports.iter().copied().collect())?;
    let [memory, fault, depth, heap] = frames::OWN.map(String::from);
    let mut exports: Vec<(String, u8, u32)> = vec![
        (memory, 0x02, 0),
        (fault, 0x03, G_FAULT),
        (depth, 0x03, G_DEPTH),
        (heap, 0x03, G_HEAP),
    ];
    let mut exported_fns: Map<&str, u32> = Map::new();
    for &name in &root_exports {
        exported_fns.insert(name, fn_index[name]);
    }
    for (name, idx) in exported_fns {
        exports.push((name.to_string(), 0x00, idx));
    }
    let mut sec_export = Vec::new();
    uleb(&mut sec_export, exports.len() as u64);
    for (name, kind, idx) in &exports {
        push_name(&mut sec_export, name);
        sec_export.push(*kind);
        uleb(&mut sec_export, u64::from(*idx));
    }

    // Section 9: Element section (populate funcref table 0 at offset 0 with 0..live_fns.len())
    let mut sec_elem = Vec::new();
    uleb(&mut sec_elem, 1);
    uleb(&mut sec_elem, 0); // table 0
    sec_elem.extend_from_slice(&[0x41, 0x00, 0x0b]); // i32.const 0; end
    uleb(&mut sec_elem, live_fns.len() as u64);
    for i in 0..live_fns.len() {
        uleb(&mut sec_elem, i as u64);
    }

    // Section 10: Code section (built before serializing SEC_TYPE so call_indirect & on-demand helpers can append)
    let mut used_table = false;
    let mut helpers: Vec<HelperKind> = Vec::new();
    let base_helper_idx = live_fns.len() as u32;
    let mut fn_bodies: Vec<Vec<u8>> = Vec::with_capacity(live_fns.len() + 4);
    let results = shared::results(&live_fns);
    for f in &live_fns {
        let body = emit_func(
            f,
            &fn_index,
            &module.types,
            &mut type_sigs,
            &mut used_table,
            &mut helpers,
            base_helper_idx,
            &results,
            counted,
        )?;
        fn_bodies.push(body);
    }
    if !helpers.is_empty() {
        append_helpers(
            &helpers,
            &fn_type_idxs,
            &mut type_sigs,
            &mut fn_bodies,
            &mut sec_func,
        );
    }
    let mut sec_code = Vec::new();
    uleb(&mut sec_code, fn_bodies.len() as u64);
    for body in &fn_bodies {
        uleb(&mut sec_code, body.len() as u64);
        sec_code.extend_from_slice(body);
    }

    // Section 1: Type section (serialized after codegen with all interned call_indirect sigs)
    let mut sec_type = Vec::new();
    uleb(&mut sec_type, type_sigs.len() as u64);
    for (ps, r) in &type_sigs {
        sec_type.push(0x60); // func type
        uleb(&mut sec_type, ps.len() as u64);
        sec_type.extend_from_slice(ps);
        sec_type.push(1); // 1 result
        sec_type.push(*r);
    }

    let mut out = HEADER.to_vec();
    push_section(&mut out, SEC_TYPE, &sec_type);
    push_section(&mut out, SEC_FUNC, &sec_func);
    if used_table {
        push_section(&mut out, SEC_TABLE, &sec_table);
    }
    push_section(&mut out, SEC_MEM, &sec_mem);
    push_section(&mut out, SEC_GLOBAL, &sec_global);
    push_section(&mut out, SEC_EXPORT, &sec_export);
    if used_table {
        push_section(&mut out, SEC_ELEM, &sec_elem);
    }
    push_section(&mut out, SEC_CODE, &sec_code);
    Ok(out)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HelperKind {
    FaultLeave,
    Cow,
    Threefry,
    U64x4ToF64x4,
    ExpF64,
    LnF64,
    SinF64,
    CosF64,
    Atan2F64,
    ErfF64,
    FmaF32,
}

struct FnEmit<'a> {
    f: &'a Func,
    fn_index: &'a Map<&'a str, u32>,
    types: &'a BTreeMap<String, TypeDef>,
    /// Map IR Reg -> WASM local index
    reg_local: Vec<u32>,
    tmp_i64_a: u32,
    tmp_i64_b: u32,
    tmp_i32_a: u32,
    tmp_i32_b: u32,
    tmp_f64: u32,
    tmp_f32: u32,
    code: Vec<u8>,
    /// Stack of breakable depth offsets (how many WASM blocks each IR breakable occupies)
    block_depths: Vec<u32>,
    block_broken: Vec<bool>,
    fn_refs: Map<Reg, String>,
    /// A `fun` that uses variables around it: its function, and the locals
    /// with their values.
    closures: Map<Reg, (String, Vec<u32>)>,
    /// The local for a variable that a `fun` uses and that is written again
    /// somewhere: it keeps the value of when the `fun` was made.
    kept: Map<(Reg, Reg), u32>,
    prim_refs: Map<Reg, String>,
    /// Registers that more than one operation writes, or an operation and a
    /// call: which function such a one holds is known only at run time.
    rewritten: Set<Reg>,
    type_sigs: &'a mut Vec<(Vec<u8>, u8)>,
    used_table: &'a mut bool,
    helpers: &'a mut Vec<HelperKind>,
    base_helper_idx: u32,
    shared: Shared,
    /// Whether the registers in use are counted: see `frames`.
    counted: bool,
    consts: super::const_fold::ConstEnv,
}

#[allow(clippy::too_many_arguments)]
fn emit_func(
    f: &Func,
    fn_index: &Map<&str, u32>,
    types: &BTreeMap<String, TypeDef>,
    type_sigs: &mut Vec<(Vec<u8>, u8)>,
    used_table: &mut bool,
    helpers: &mut Vec<HelperKind>,
    base_helper_idx: u32,
    results: &shared::Results<'_>,
    counted: bool,
) -> Result<Vec<u8>, String> {
    // Parameters occupy locals 0..f.params.len()
    let mut reg_local = vec![u32::MAX; f.regs.len()];
    let mut next_local = 0u32;
    for &p in &f.params {
        reg_local[p as usize] = next_local;
        next_local += 1;
    }
    let mut extra_locals: Vec<u8> = Vec::new();
    for (r, ty) in f.regs.iter().enumerate() {
        if reg_local[r] == u32::MAX {
            reg_local[r] = next_local;
            extra_locals.push(wasm_ty_in(ty, types, &mut Vec::new())?);
            next_local += 1;
        }
    }
    let tmp_i64_a = next_local;
    extra_locals.push(I64);
    let tmp_i64_b = next_local + 1;
    extra_locals.push(I64);
    let tmp_i32_a = next_local + 2;
    extra_locals.push(I32);
    let tmp_i32_b = next_local + 3;
    extra_locals.push(I32);
    let tmp_f64 = next_local + 4;
    extra_locals.push(F64);
    let tmp_f32 = next_local + 5;
    extra_locals.push(F32);

    let rewritten = rewritten(f);
    let mut kept = Map::new();
    for ops in crate::rust::runs(f) {
        keep(ops, &rewritten, &mut |of, r| {
            extra_locals.push(wasm_ty_in(&f.regs[r as usize], types, &mut Vec::new())?);
            kept.insert((of, r), tmp_f32 + 1 + kept.len() as u32);
            Ok(())
        })?;
    }

    let mut em = FnEmit {
        f,
        fn_index,
        types,
        reg_local,
        tmp_i64_a,
        tmp_i64_b,
        tmp_i32_a,
        tmp_i32_b,
        tmp_f64,
        tmp_f32,
        code: Vec::new(),
        block_depths: Vec::new(),
        block_broken: Vec::new(),
        fn_refs: Map::new(),
        closures: Map::new(),
        kept,
        prim_refs: Map::new(),
        rewritten,
        type_sigs,
        used_table,
        helpers,
        base_helper_idx,
        shared: Shared::of(f, results),
        counted,
        consts: super::const_fold::ConstEnv::default(),
    };

    // Call-depth prologue: if __ruchy_depth >= MAX_CALL_DEPTH { __ruchy_fault = 4; return zero; }
    em.emit_depth_enter()?;
    for cond in &f.requires {
        em.emit_ops(&cond.ops)?;
        em.local_get(em.reg_local[cond.holds as usize]);
        em.code.push(0x45); // i32.eqz
        em.code.extend_from_slice(&[0x04, 0x40]); // if
        em.emit_fault_return(FAULT_CONTRACT)?;
        em.code.push(0x0b); // end if
    }
    em.emit_ops(&f.body)?;
    // Fallback return zero (unreachable for verified IR)
    em.emit_default_ret()?;
    em.code.push(0x0b); // end func

    // Encode locals + body
    let mut out = Vec::new();
    let runs: Vec<&[u8]> = extra_locals.chunk_by(|a, b| a == b).collect();
    uleb(&mut out, runs.len() as u64);
    for run in runs {
        uleb(&mut out, run.len() as u64);
        out.push(run[0]);
    }
    out.extend_from_slice(&em.code);
    Ok(out)
}

impl FnEmit<'_> {
    pub(super) fn intern_type_sig(&mut self, params: Vec<u8>, ret: u8) -> u32 {
        *self.used_table = true;
        intern(self.type_sigs, (params, ret))
    }

    pub(super) fn emit_prim_unary_op(&mut self, pname: &str) -> Result<(), String> {
        match pname {
            "int_to_f64" => self.code.push(0xb9), // f64.convert_i64_s
            "f64_to_f32" => {
                self.code.push(0xb6); // f32.demote_f64
                self.emit_canon_f32();
            }
            "f32_to_f64" => {
                self.code.push(0xbb); // f64.promote_f32
                self.emit_canon_f64();
            }
            "nat" => {} // Fin -> Nat is identity on i64
            other => return prim_value(other),
        }
        Ok(())
    }

    fn emit_prim_unary_inline(&mut self, pname: &str, args: &[Reg]) -> Result<(), String> {
        if args.len() != 1 {
            return Err(format!(
                "direct WASM built-in value `{pname}` expected 1 arg, got {}",
                args.len()
            ));
        }
        self.local_get(self.reg_local[args[0] as usize]);
        self.emit_prim_unary_op(pname)
    }
    fn local_get(&mut self, l: u32) {
        lget(&mut self.code, l);
    }
    fn local_set(&mut self, l: u32) {
        lset(&mut self.code, l);
    }
    fn local_tee(&mut self, l: u32) {
        ltee(&mut self.code, l);
    }
    fn global_get(&mut self, g: u32) {
        numbered(&mut self.code, 0x23, g.into());
    }
    fn global_set(&mut self, g: u32) {
        numbered(&mut self.code, 0x24, g.into());
    }
    fn i32_const(&mut self, v: i32) {
        i32c(&mut self.code, v);
    }
    fn i64_const(&mut self, v: i64) {
        i64c(&mut self.code, v);
    }
    fn f32_const(&mut self, v: f32) {
        self.code.push(0x43);
        self.code.extend_from_slice(&v.to_le_bytes());
    }
    fn f64_const(&mut self, v: f64) {
        f64c(&mut self.code, v);
    }

    fn emit_default_ret(&mut self) -> Result<(), String> {
        match wasm_ty_in(&self.f.ret, self.types, &mut Vec::new())? {
            I64 => self.i64_const(0),
            I32 => self.i32_const(0),
            F64 => self.f64_const(0.0),
            F32 => self.f32_const(0.0),
            _ => unreachable!(),
        }
        Ok(())
    }

    /// Fault path: the shared helper records `code` and leaves the frame, and its `0i32` becomes the zero result.
    fn emit_fault_return(&mut self, code: i32) -> Result<(), String> {
        self.i32_const(code);
        self.emit_call_helper(HelperKind::FaultLeave);
        self.emit_fewer(G_REGS, self.f.regs.len(), self.counted);
        match wasm_ty_in(&self.f.ret, self.types, &mut Vec::new())? {
            I64 => self.code.push(0xad), // i64.extend_i32_u
            F64 => self.code.push(0xb7), // f64.convert_i32_s
            F32 => self.code.push(0xb2), // f32.convert_i32_s
            _ => {}
        }
        self.code.push(0x0f); // return
        Ok(())
    }

    pub(super) fn helper_idx(&mut self, kind: HelperKind) -> u32 {
        if let Some(pos) = self.helpers.iter().position(|&k| k == kind) {
            return self.base_helper_idx + (pos as u32);
        }
        let pos = self.helpers.len() as u32;
        self.helpers.push(kind);
        self.base_helper_idx + pos
    }

    fn emit_depth_enter(&mut self) -> Result<(), String> {
        self.global_get(G_DEPTH);
        self.i32_const(MAX_CALL_DEPTH);
        self.emit_no_room(FAULT_DEPTH)?;
        if self.counted {
            let mine = self.f.regs.len();
            self.global_get(G_REGS);
            // Never below 0: a function with more than all is refused.
            let room = MAX_STACK_REGISTERS.checked_sub(mine);
            self.i32_const(room.ok_or(TOO_WIDE)? as i32 + 1);
            self.emit_no_room(FAULT_REGISTERS)?;
            self.global_get(G_REGS);
            self.i32_const(mine as i32);
            self.code.push(0x6a); // i32.add
            self.global_set(G_REGS);
        }
        self.global_get(G_DEPTH);
        self.i32_const(1);
        self.code.push(0x6a); // i32.add
        self.global_set(G_DEPTH);
        Ok(())
    }

    /// Leaves with this fault if the first of the two numbers on the stack is
    /// not below the second. The call has not been counted yet.
    fn emit_no_room(&mut self, fault: i32) -> Result<(), String> {
        self.code.extend_from_slice(&[0x4e, 0x04, 0x40]); // i32.ge_s; if
        self.i32_const(fault);
        self.global_set(G_FAULT);
        self.emit_default_ret()?;
        self.code.extend_from_slice(&[0x0f, 0x0b]); // return; end
        Ok(())
    }

    /// Takes the call that ends from what is counted.
    pub(super) fn emit_leave(&mut self) {
        self.emit_fewer(G_DEPTH, 1, true);
        self.emit_fewer(G_REGS, self.f.regs.len(), self.counted);
    }

    fn emit_fewer(&mut self, global: u32, by: usize, counted: bool) {
        if counted {
            self.global_get(global);
            self.i32_const(by as i32);
            self.code.push(0x6b); // i32.sub
            self.global_set(global);
        }
    }

    fn emit_canon_f64(&mut self) {
        // Stack: [f64] -> canonical NaN if NaN
        self.local_tee(self.tmp_f64);
        self.local_get(self.tmp_f64);
        self.code.push(0x62); // f64.ne (true iff NaN)
        self.code.push(0x04); // if f64
        self.code.push(F64);
        self.f64_const(f64::from_bits(0x7ff8_0000_0000_0000));
        self.code.push(0x05); // else
        self.local_get(self.tmp_f64);
        self.code.push(0x0b); // end
    }

    fn emit_canon_f32(&mut self) {
        self.local_tee(self.tmp_f32);
        self.local_get(self.tmp_f32);
        self.code.push(0x5c); // f32.ne (true iff NaN)
        self.code.push(0x04); // if f32
        self.code.push(F32);
        self.f32_const(f32::from_bits(0x7fc0_0000));
        self.code.push(0x05); // else
        self.local_get(self.tmp_f32);
        self.code.push(0x0b); // end
    }

    /// Allocate `bytes` in linear memory (grows memory up to MAX_MEM_PAGES; faults on OOM).
    /// Expects byte count in `tmp_i32_b`; leaves base ptr in `tmp_i32_a`.
    fn emit_alloc(&mut self) -> Result<(), String> {
        // Align to 8 bytes: size = (size + 7) & !7
        self.local_get(self.tmp_i32_b);
        self.i32_const(7);
        self.code.push(0x6a); // i32.add
        self.i32_const(-8);
        self.code.push(0x71); // i32.and
        self.local_set(self.tmp_i32_b);

        self.global_get(G_HEAP);
        self.local_set(self.tmp_i32_a);

        // end = heap + size; check end > MAX_MEM_BYTES or overflow (end < heap)
        self.local_get(self.tmp_i32_a);
        self.local_get(self.tmp_i32_b);
        self.code.push(0x6a); // i32.add
        self.local_tee(self.tmp_i32_b);
        self.i32_const(MAX_MEM_BYTES);
        self.code.push(0x4b); // i32.gt_u
        self.local_get(self.tmp_i32_b);
        self.local_get(self.tmp_i32_a);
        self.code.push(0x49); // i32.lt_u
        self.code.push(0x72); // i32.or
        self.code.push(0x04); // if
        self.code.push(0x40);
        self.emit_fault_return(FAULT_MEMORY)?;
        self.code.push(0x0b); // end if

        // Grow memory if end > memory.size * 65536
        self.local_get(self.tmp_i32_b);
        self.code.push(0x3f); // memory.size
        self.code.push(0x00);
        self.i32_const(16);
        self.code.push(0x74); // i32.shl
        self.code.push(0x4b); // i32.gt_u
        self.code.push(0x04); // if
        self.code.push(0x40);
        // pages_needed = ((end + 65535) >> 16) - memory.size
        self.local_get(self.tmp_i32_b);
        self.i32_const(65535);
        self.code.push(0x6a);
        self.i32_const(16);
        self.code.push(0x76); // i32.shr_u
        self.code.push(0x3f);
        self.code.push(0x00);
        self.code.push(0x6b); // i32.sub
        self.code.push(0x40); // memory.grow
        self.code.push(0x00);
        self.i32_const(-1);
        self.code.push(0x46); // i32.eq
        self.code.push(0x04); // if failed
        self.code.push(0x40);
        self.emit_fault_return(FAULT_MEMORY)?;
        self.code.push(0x0b); // end if
        self.code.push(0x0b); // end if

        self.local_get(self.tmp_i32_b);
        self.global_set(G_HEAP);
        Ok(())
    }

    /// Emits `ops` sequentially, stopping after an unconditional `Op::Break` or `Op::Ret`.
    /// Returns `Some(u32::MAX)` on `Ret`, `Some(n)` on `Break(n)`, or `None` if control falls through.
    fn emit_scalar_const(&mut self, d: Reg, sc: super::const_fold::ScalarConst) {
        use super::const_fold::ScalarConst;
        match sc {
            ScalarConst::Bool(v) => self.i32_const(i32::from(v)),
            ScalarConst::Int(v) => self.i64_const(v),
            ScalarConst::F64(v) => self.f64_const(v),
            ScalarConst::F32(v) => self.f32_const(v),
        }
        self.local_set(self.reg_local[d as usize]);
    }

    fn emit_ops(&mut self, ops: &[Op]) -> Result<Option<u32>, String> {
        for op in ops {
            if let Some(ex) = self.emit_op(op)? {
                return Ok(Some(ex));
            }
        }
        Ok(None)
    }

    /// An op that emits nothing: an empty shape, or one whose effect the known constants already show.
    fn is_noop(&self, op: &Op) -> bool {
        match op {
            Op::Block(ops) => ops.is_empty(),
            Op::If(_, t, e) => t.is_empty() && e.is_empty(),
            Op::Move(d, a) => {
                let of = |r: &Reg| self.consts.scalar_of(*r, &self.f.regs[*r as usize]);
                let same = super::const_fold::ConstEnv::scalar_same_bits;
                d == a || of(d).zip(of(a)).is_some_and(|(x, y)| same(x, y))
            }
            Op::Const(d, c) => self.const_is_known(d, c),
            Op::For(var, lo, hi, _) => lo == hi || self.for_is_empty(var, lo, hi),
            _ => false,
        }
    }

    fn const_is_known(&self, d: &Reg, c: &Const) -> bool {
        match c {
            Const::Bool(b) => self.consts.bools.get(d) == Some(b),
            Const::Int(n) => self.consts.ints.get(d) == Some(n),
            Const::Nat(n) => self.consts.ints.get(d) == Some(&(*n as i64)),
            Const::F64(x) => self
                .consts
                .f64s
                .get(d)
                .is_some_and(|v| v.to_bits() == x.to_bits()),
            Const::F32(x) => self
                .consts
                .f32s
                .get(d)
                .is_some_and(|v| v.to_bits() == x.to_bits()),
            _ => false,
        }
    }

    fn for_is_empty(&self, var: &Reg, lo: &Reg, hi: &Reg) -> bool {
        let (Some(&lo), Some(&hi)) = (self.consts.ints.get(lo), self.consts.ints.get(hi)) else {
            return false;
        };
        if matches!(self.f.regs[*var as usize], Ty::Nat | Ty::Fin(_)) {
            (lo as u64) >= (hi as u64)
        } else {
            lo >= hi
        }
    }

    /// Why `op` cannot be written, if it hands on as a value a built-in or a
    /// `fun` that uses variables around it. Only a call, `map` and `fold`
    /// write these in line. They have no place in the table, so any other use
    /// would call the first function there. A register that is written again
    /// may hold another by the time it is called.
    fn handed_on(&self, op: &Op) -> Option<String> {
        let in_line = match op {
            Op::Move(d, _) if !self.rewritten.contains(d) => return None,
            Op::CallReg(_, f, _) => Some(*f),
            Op::Prim(_, name, args) if name == "map" || name == "fold" => args.first().copied(),
            _ => None,
        };
        let (dst, reads) = crate::verify::parts(op);
        let again = dst.is_some_and(|d| self.rewritten.contains(&d));
        match op {
            Op::PrimRef(_, name) if again => return Some(no_value(name)),
            Op::Closure(_, _, used) if again && !used.is_empty() => {
                return Some(NO_CLOSURE.to_string());
            }
            _ => {}
        }
        let mut given = reads.iter().filter(|r| Some(**r) != in_line);
        given.find_map(|r| {
            let closure = self.closures.get(r).map(|_| NO_CLOSURE.to_string());
            self.prim_refs.get(r).map(|n| no_value(n)).or(closure)
        })
    }

    fn emit_op(&mut self, op: &Op) -> Result<Option<u32>, String> {
        if let Some(why) = self.handed_on(op) {
            return Err(why);
        }
        if self.is_noop(op) {
            return Ok(None);
        }
        let pending_const = self.consts.pre_op(op, &self.f.regs);
        let mut exit = None;
        match op {
            Op::If(c, then_ops, else_ops) => {
                let exited = self.emit_if(c, then_ops, else_ops)?;
                if exited.is_some() {
                    return Ok(exited);
                }
            }
            Op::Block(ops) => exit = self.emit_block(ops)?,
            Op::Loop(ops) => self.emit_loop(ops)?,
            Op::For(var, lo, hi, ops) => self.emit_for(var, lo, hi, ops)?,
            Op::Break(n) => {
                self.emit_break(n)?;
                exit = Some(*n);
            }
            Op::Ret(a) => {
                self.emit_ret(a)?;
                exit = Some(u32::MAX);
            }
            _ => self.emit_value_op(op)?,
        }
        self.consts.post_op(op, pending_const);
        Ok(exit)
    }

    /// An op that gives a register its value and falls through.
    fn emit_value_op(&mut self, op: &Op) -> Result<(), String> {
        for r in self.shared.before(op) {
            self.emit_mark_vec_shared(r);
        }
        self.emit_value(op)?;
        if let Some(d) = self.shared.after(op) {
            if self.shared.owns(d) {
                self.emit_copy_fields(d, d)?;
            }
            self.emit_mark_vec_shared(d);
        }
        Ok(())
    }

    fn emit_value(&mut self, op: &Op) -> Result<(), String> {
        match op {
            Op::Const(d, c) => self.emit_const(d, c)?,
            Op::Move(d, a) => self.emit_move(op, d, a)?,
            Op::PrimRef(d, name) => {
                prim_value(name)?;
                self.prim_refs.insert(*d, name.clone());
                self.fn_refs.remove(d);
                self.closures.remove(d);
                self.i32_const(0);
                self.local_set(self.reg_local[*d as usize]);
            }
            Op::FnRef(d, name) => self.emit_fn_ref(d, name)?,
            Op::Closure(d, name, captures) => self.emit_closure(d, name, captures)?,
            Op::CallReg(d, f_reg, args) => self.emit_call_reg(d, f_reg, args)?,
            Op::Un(d, uop, a) => self.emit_un(d, uop, a)?,
            Op::Bin(d, bop, a, b) => self.emit_bin(*d, *bop, *a, *b)?,
            Op::Call(d, name, args) => self.emit_call(d, name, args)?,
            Op::Prim(d, name, args) => self.emit_prim(*d, name, args)?,
            Op::Len(d, a) => self.emit_len(d, a),
            Op::Index(d, a, i) => self.emit_index(d, a, i)?,
            Op::SetIndex(d, a, i, v) => self.emit_set_index(d, a, i, v)?,
            Op::Tuple(d, args) | Op::Record(d, args) => {
                self.emit_tuple_or_record(*d, args)?;
            }
            Op::Get(d, a, idx) => {
                if let Some(sc) = self.consts.get_field(*a, *idx) {
                    self.emit_scalar_const(*d, sc);
                } else {
                    self.emit_get(*d, *a, *idx)?;
                }
            }
            Op::SetField(d, a, idx, val) => self.emit_set_field_or_skip(d, a, idx, val)?,
            Op::Variant(d, v_idx, args) => {
                self.emit_variant(*d, *v_idx, args)?;
            }
            Op::IsVariant(d, a, v_idx) => {
                if let Some(&actual) = self.consts.variants.get(a) {
                    self.i32_const(i32::from(actual == *v_idx));
                    self.local_set(self.reg_local[*d as usize]);
                } else {
                    self.emit_is_variant(*d, *a, *v_idx);
                }
            }
            Op::Payload(d, a, v_idx, f_idx) => {
                if let Some(sc) = self.consts.get_payload(*a, *v_idx, *f_idx) {
                    self.emit_scalar_const(*d, sc);
                } else {
                    self.emit_payload(*d, *a, *f_idx)?;
                }
            }
            Op::List(d, args) => self.emit_list(d, args)?,
            Op::If(..) | Op::Block(_) | Op::Loop(_) | Op::For(..) | Op::Break(_) | Op::Ret(_) => {
                unreachable!("control ops are emitted by emit_op")
            }
        }
        Ok(())
    }

    /// Opens `n` WASM blocks around the targets of the breaks.
    fn nest(&mut self, n: u32) {
        self.block_depths.iter_mut().for_each(|d| *d += n);
    }
    fn unnest(&mut self, n: u32) {
        self.block_depths.iter_mut().for_each(|d| *d -= n);
    }

    fn emit_const(&mut self, d: &Reg, c: &Const) -> Result<(), String> {
        match c {
            Const::Int(v) => self.i64_const(*v),
            Const::Nat(v) => self.i64_const(*v as i64),
            Const::F64(v) => self.f64_const(*v),
            Const::F32(v) => self.f32_const(*v),
            Const::Bool(v) => self.i32_const(i32::from(*v)),
            Const::Str(_) => {
                return Err("direct WASM does not yet support Str constants".into());
            }
        }
        self.local_set(self.reg_local[*d as usize]);
        Ok(())
    }

    fn emit_move(&mut self, op: &Op, d: &Reg, a: &Reg) -> Result<(), String> {
        let once = !self.rewritten.contains(d);
        if let Some(name) = self.fn_refs.get(a).filter(|_| once).cloned() {
            self.fn_refs.insert(*d, name);
            self.closures.remove(d);
            self.prim_refs.remove(d);
        } else if let Some(cl) = self.closures.get(a).cloned() {
            self.closures.insert(*d, cl);
            self.fn_refs.remove(d);
            self.prim_refs.remove(d);
        } else if let Some(pr) = self.prim_refs.get(a).cloned() {
            self.prim_refs.insert(*d, pr);
            self.fn_refs.remove(d);
            self.closures.remove(d);
        } else {
            self.fn_refs.remove(d);
            self.closures.remove(d);
            self.prim_refs.remove(d);
        }
        if d != a && self.shared.copies(op, *d, *a) {
            return self.emit_copy_fields(*d, *a);
        }
        if d != a && self.shared.marks(op, *a) {
            self.emit_mark_vec_shared(*a);
        }
        self.local_get(self.reg_local[*a as usize]);
        self.local_set(self.reg_local[*d as usize]);
        Ok(())
    }

    fn emit_fn_ref(&mut self, d: &Reg, name: &str) -> Result<(), String> {
        let idx = *self
            .fn_index
            .get(name)
            .ok_or_else(|| format!("direct WASM unknown function ref `{name}`"))?;
        if !self.rewritten.contains(d) {
            self.fn_refs.insert(*d, name.to_string());
        }
        self.closures.remove(d);
        self.i32_const(idx as i32);
        self.local_set(self.reg_local[*d as usize]);
        Ok(())
    }

    fn emit_closure(&mut self, d: &Reg, name: &str, captures: &[Reg]) -> Result<(), String> {
        if !self.fn_index.contains_key(name) {
            return Err(format!("direct WASM unknown closure target `{name}`"));
        }
        // One that uses nothing around it is a function like any other.
        if captures.is_empty() {
            return self.emit_fn_ref(d, name);
        }
        let mut values = Vec::with_capacity(captures.len());
        for r in captures {
            let local = self.reg_local[*r as usize];
            let Some(&own) = self.kept.get(&(*d, *r)) else {
                values.push(local);
                continue;
            };
            self.emit_mark_vec_shared(*r);
            self.local_get(local);
            self.local_set(own);
            values.push(own);
        }
        self.closures.insert(*d, (name.to_string(), values));
        self.fn_refs.remove(d);
        self.i32_const(0);
        self.local_set(self.reg_local[*d as usize]);
        Ok(())
    }

    fn emit_call_reg(&mut self, d: &Reg, f_reg: &Reg, args: &[Reg]) -> Result<(), String> {
        if let Some(pname) = self.prim_refs.get(f_reg).cloned() {
            self.emit_prim_unary_inline(&pname, args)?;
        } else if let Some((name, caps)) = self.closures.get(f_reg).cloned() {
            let callee_idx = self.fn_index[name.as_str()];
            for local in caps {
                self.local_get(local);
            }
            for a in args {
                self.local_get(self.reg_local[*a as usize]);
            }
            self.code.push(0x10); // call
            uleb(&mut self.code, u64::from(callee_idx));
        } else if let Some(name) = self.fn_refs.get(f_reg).cloned() {
            let callee_idx = self.fn_index[name.as_str()];
            for a in args {
                self.local_get(self.reg_local[*a as usize]);
            }
            self.code.push(0x10); // call
            uleb(&mut self.code, u64::from(callee_idx));
        } else {
            let mut p_wtys = Vec::with_capacity(args.len());
            for a in args {
                p_wtys.push(wasm_ty_in(
                    &self.f.regs[*a as usize],
                    self.types,
                    &mut Vec::new(),
                )?);
                self.local_get(self.reg_local[*a as usize]);
            }
            let r_wty = wasm_ty_in(&self.f.regs[*d as usize], self.types, &mut Vec::new())?;
            let tidx = self.intern_type_sig(p_wtys, r_wty);
            self.local_get(self.reg_local[*f_reg as usize]);
            self.code.push(0x11); // call_indirect
            uleb(&mut self.code, u64::from(tidx));
            self.code.push(0x00); // table 0
        }
        self.local_set(self.reg_local[*d as usize]);
        self.emit_fault_propagate()?;
        Ok(())
    }

    fn emit_un(&mut self, d: &Reg, uop: &UnOp, a: &Reg) -> Result<(), String> {
        let ta = &self.f.regs[*a as usize];
        match (uop, ta) {
            (UnOp::Not, Ty::Bool) => {
                if let Some(&v) = self.consts.bools.get(a) {
                    self.i32_const(i32::from(!v));
                } else {
                    self.local_get(self.reg_local[*a as usize]);
                    self.code.push(0x45); // i32.eqz
                }
            }
            (UnOp::Neg, Ty::Int) => {
                if let Some(neg) = self.consts.ints.get(a).and_then(|v| v.checked_neg()) {
                    self.i64_const(neg);
                } else {
                    // Check i64::MIN overflow
                    self.local_get(self.reg_local[*a as usize]);
                    self.i64_const(i64::MIN);
                    self.code.push(0x51); // i64.eq
                    self.emit_if_fault(FAULT_OVERFLOW)?;
                    self.i64_const(0);
                    self.local_get(self.reg_local[*a as usize]);
                    self.code.push(0x7d); // i64.sub
                }
            }
            (UnOp::Neg, Ty::F64) => {
                if let Some(&x) = self.consts.f64s.get(a) {
                    self.f64_const(-x);
                } else {
                    self.local_get(self.reg_local[*a as usize]);
                    self.code.push(0x9a); // f64.neg
                    self.emit_canon_f64();
                }
            }
            (UnOp::Neg, Ty::F32) => {
                if let Some(&x) = self.consts.f32s.get(a) {
                    self.f32_const(-x);
                } else {
                    self.local_get(self.reg_local[*a as usize]);
                    self.code.push(0x8c); // f32.neg
                    self.emit_canon_f32();
                }
            }
            (UnOp::Neg, Ty::Vec(elem, _)) => {
                let elem = elem.as_ref().clone();
                return self.emit_vec_neg(*d, *a, &elem);
            }
            _ => return Err(format!("direct WASM unsupported unary op on `{ta}`")),
        }
        self.local_set(self.reg_local[*d as usize]);
        Ok(())
    }

    fn emit_call(&mut self, d: &Reg, name: &str, args: &[Reg]) -> Result<(), String> {
        let idx = *self
            .fn_index
            .get(name)
            .ok_or_else(|| format!("unknown function `{name}`"))?;
        for &arg in args {
            self.local_get(self.reg_local[arg as usize]);
        }
        self.code.push(0x10); // call
        uleb(&mut self.code, u64::from(idx));
        self.local_set(self.reg_local[*d as usize]);
        // Propagate fault immediately if callee faulted
        self.emit_fault_propagate()?;
        Ok(())
    }

    fn emit_len(&mut self, d: &Reg, a: &Reg) {
        if let Some(&n) = self.consts.vec_lens.get(a) {
            self.i64_const(n);
        } else {
            // Vector layout: [len: i32 at offset 0, pad: i32, data...]
            self.local_get(self.reg_local[*a as usize]);
            self.code.push(0x28); // i32.load
            self.code.push(0x02); // align 4
            self.code.push(0x00); // offset 0
            self.code.push(0xad); // i64.extend_i32_u
        }
        self.local_set(self.reg_local[*d as usize]);
    }

    fn emit_index(&mut self, d: &Reg, a: &Reg, i: &Reg) -> Result<(), String> {
        if let Some(sc) = self.consts.get_vec_elem(*a, *i) {
            self.emit_scalar_const(*d, sc);
            return Ok(());
        }
        let Ty::Vec(elem, _) = &self.f.regs[*a as usize] else {
            return Err("direct WASM Index on non-Vec".into());
        };
        let esz = elem_size(elem)?;
        let known_in_bounds = self
            .consts
            .vec_lens
            .get(a)
            .zip(self.consts.ints.get(i))
            .and_then(|(&len, &idx)| {
                (idx >= 0 && idx < len)
                    .then(|| (idx as i32).checked_mul(esz)?.checked_add(8))
                    .flatten()
            });
        if let Some(off) = known_in_bounds {
            self.local_get(self.reg_local[*a as usize]);
            self.i32_const(off);
            self.code.push(0x6a); // i32.add
        } else {
            // Bounds check: idx < 0 || idx >= len
            self.local_get(self.reg_local[*i as usize]);
            self.local_tee(self.tmp_i64_a);
            self.i64_const(0);
            self.code.push(0x53); // i64.lt_s
            self.local_get(self.tmp_i64_a);
            self.local_get(self.reg_local[*a as usize]);
            self.code.push(0x28);
            self.code.push(0x02);
            self.code.push(0x00);
            self.code.push(0xad); // i64.extend_i32_u
            self.code.push(0x59); // i64.ge_u
            self.code.push(0x72); // i32.or
            self.emit_if_fault(FAULT_INDEX)?;
            // addr = ptr + 8 + idx * esz
            self.local_get(self.reg_local[*a as usize]);
            self.i32_const(8);
            self.code.push(0x6a);
            self.local_get(self.tmp_i64_a);
            self.code.push(0xa7); // i32.wrap_i64
            self.i32_const(esz);
            self.code.push(0x6c); // i32.mul
            self.code.push(0x6a); // i32.add
        }
        self.emit_load_ty(elem, 0x00, "Index")?;
        self.local_set(self.reg_local[*d as usize]);
        Ok(())
    }

    fn emit_set_index(&mut self, d: &Reg, a: &Reg, i: &Reg, v: &Reg) -> Result<(), String> {
        let noop = self
            .consts
            .get_vec_elem(*a, *i)
            .zip(self.consts.scalar_of(*v, &self.f.regs[*v as usize]))
            .is_some_and(|(cur, nv)| super::const_fold::ConstEnv::scalar_same_bits(cur, nv));
        if noop && (d == a || !self.shared.written(&[*d, *a])) {
            if d != a {
                self.emit_mark_vec_shared(*a);
                self.local_get(self.reg_local[*a as usize]);
                self.local_set(self.reg_local[*d as usize]);
            }
        } else {
            self.emit_vec_set_index(*d, *a, *i, *v)?;
        }
        Ok(())
    }

    fn emit_set_field_or_skip(
        &mut self,
        d: &Reg,
        a: &Reg,
        idx: &u32,
        val: &Reg,
    ) -> Result<(), String> {
        let noop = self
            .consts
            .get_field(*a, *idx)
            .zip(self.consts.scalar_of(*val, &self.f.regs[*val as usize]))
            .is_some_and(|(cur, nv)| super::const_fold::ConstEnv::scalar_same_bits(cur, nv));
        if noop && (d == a || !self.shared.written(&[*d, *a])) {
            if d != a {
                self.local_get(self.reg_local[*a as usize]);
                self.local_set(self.reg_local[*d as usize]);
            }
        } else {
            self.emit_set_field(*d, *a, *idx, *val)?;
        }
        Ok(())
    }

    fn emit_list(&mut self, d: &Reg, args: &[Reg]) -> Result<(), String> {
        let Ty::Vec(elem, _) = &self.f.regs[*d as usize] else {
            return Err("direct WASM List on non-Vec".into());
        };
        let esz = elem_size(elem)?;
        let n = args.len() as i32;
        self.i32_const(8 + n * esz);
        self.local_set(self.tmp_i32_b);
        self.emit_alloc()?;
        // store len at offset 0
        self.local_get(self.tmp_i32_a);
        self.i32_const(n);
        self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
        for (k, &arg) in args.iter().enumerate() {
            self.local_get(self.tmp_i32_a);
            self.i32_const(8 + (k as i32) * esz);
            self.code.push(0x6a);
            self.local_get(self.reg_local[arg as usize]);
            self.emit_store_ty(elem, 0x00, "List")?;
        }
        self.local_get(self.tmp_i32_a);
        self.local_set(self.reg_local[*d as usize]);
        Ok(())
    }

    /// An `if`; a condition known here leaves one arm, and then how that arm exits.
    fn emit_if(
        &mut self,
        c: &Reg,
        then_ops: &[Op],
        else_ops: &[Op],
    ) -> Result<Option<u32>, String> {
        if let Some(&known) = self.consts.bools.get(c) {
            return self.emit_ops(if known { then_ops } else { else_ops });
        }
        self.consts.clear();
        self.local_get(self.reg_local[*c as usize]);
        let negated = then_ops.is_empty() && !else_ops.is_empty();
        if negated {
            self.code.push(0x45); // i32.eqz
        }
        self.code.extend_from_slice(&[0x04, 0x40]); // if void
        self.nest(1);
        self.emit_ops(if negated { else_ops } else { then_ops })?;
        if !negated && !else_ops.is_empty() {
            self.consts.clear();
            self.code.push(0x05); // else
            self.emit_ops(else_ops)?;
        }
        self.unnest(1);
        self.code.push(0x0b); // end if
        self.consts.clear();
        Ok(None)
    }

    fn emit_block(&mut self, ops: &[Op]) -> Result<Option<u32>, String> {
        self.code.push(0x02); // block void
        self.code.push(0x40);
        self.nest(1);
        self.block_depths.push(0);
        self.block_broken.push(false);
        let exited = self.emit_ops(ops)?;
        self.block_depths.pop();
        let broken_here = self.block_broken.pop().unwrap_or(true);
        self.unnest(1);
        self.code.push(0x0b);
        Ok(if broken_here {
            None
        } else {
            match exited {
                Some(u32::MAX) => Some(u32::MAX),
                Some(n) if n > 0 => Some(n - 1),
                _ => None,
            }
        })
    }

    fn emit_loop(&mut self, ops: &[Op]) -> Result<(), String> {
        self.code.push(0x02); // outer block (break target)
        self.code.push(0x40);
        self.code.push(0x03); // inner loop
        self.code.push(0x40);
        self.nest(2);
        self.block_depths.push(1);
        self.block_broken.push(false);
        let exited = self.emit_ops(ops)?;
        if exited.is_none() {
            self.code.push(0x0c); // br 0 (continue loop)
            uleb(&mut self.code, 0);
        }
        self.block_depths.pop();
        self.block_broken.pop();
        self.unnest(2);
        self.code.push(0x0b); // end loop
        self.code.push(0x0b); // end block
        Ok(())
    }

    fn emit_for(&mut self, var: &Reg, lo: &Reg, hi: &Reg, ops: &[Op]) -> Result<(), String> {
        let is_nat = matches!(self.f.regs[*var as usize], Ty::Nat | Ty::Fin(_));
        self.local_get(self.reg_local[*lo as usize]);
        self.local_set(self.reg_local[*var as usize]);
        self.code.push(0x02); // outer block (break target)
        self.code.push(0x40);
        self.code.push(0x03); // loop
        self.code.push(0x40);
        // if var >= hi { br 1 }
        self.local_get(self.reg_local[*var as usize]);
        self.local_get(self.reg_local[*hi as usize]);
        self.code.push(if is_nat { 0x5a } else { 0x59 }); // ge_u / ge_s
        self.code.push(0x0d); // br_if 1
        uleb(&mut self.code, 1);

        self.nest(2);
        self.block_depths.push(1);
        self.block_broken.push(false);
        let exited = self.emit_ops(ops)?;
        self.block_depths.pop();
        self.block_broken.pop();
        self.unnest(2);

        if exited.is_none() {
            // var = var + 1; br 0
            self.local_get(self.reg_local[*var as usize]);
            self.i64_const(1);
            self.code.push(0x7c); // i64.add
            self.local_set(self.reg_local[*var as usize]);
            self.code.push(0x0c);
            uleb(&mut self.code, 0);
        }
        self.code.push(0x0b); // end loop
        self.code.push(0x0b); // end block
        Ok(())
    }

    fn emit_break(&mut self, n: &u32) -> Result<(), String> {
        let idx = self
            .block_depths
            .len()
            .checked_sub(*n as usize + 1)
            .ok_or_else(|| format!("invalid break {n}"))?;
        self.block_broken[idx] = true;
        let depth = self.block_depths[idx];
        self.code.push(0x0c); // br
        uleb(&mut self.code, u64::from(depth));
        Ok(())
    }

    fn emit_ret(&mut self, a: &Reg) -> Result<(), String> {
        if self.shared.returned(*a) {
            self.emit_mark_vec_shared(*a);
        }
        if !self.f.ensures.is_empty() {
            if let Some(res_reg) = self.f.result {
                if res_reg != *a {
                    self.local_get(self.reg_local[*a as usize]);
                    self.local_set(self.reg_local[res_reg as usize]);
                }
            }
            let saved_consts = self.consts.clone();
            for cond in &self.f.ensures {
                self.emit_ops(&cond.ops)?;
                self.local_get(self.reg_local[cond.holds as usize]);
                self.code.push(0x45); // i32.eqz
                self.emit_if_fault(FAULT_CONTRACT)?;
            }
            self.consts = saved_consts;
        }
        self.emit_leave();
        self.local_get(self.reg_local[*a as usize]);
        self.code.push(0x0f); // return
        Ok(())
    }
}

#[path = "adt_ops.rs"]
mod adt_ops;
#[path = "arith_ops.rs"]
mod arith_ops;
#[path = "frames.rs"]
mod frames;
#[path = "prim_ops.rs"]
mod prim_ops;
#[path = "rand_ops.rs"]
mod rand_ops;
#[path = "shared.rs"]
mod shared;
#[path = "steps.rs"]
mod steps;
#[path = "trig_ops.rs"]
mod trig_ops;
#[path = "vec_ops.rs"]
mod vec_ops;

/// Refuses a built-in as a value, but for those `emit_prim_unary_op` writes in
/// line where the value is called: see `handed_on`.
fn prim_value(name: &str) -> Result<(), String> {
    match name {
        "int_to_f64" | "f64_to_f32" | "f32_to_f64" | "nat" => Ok(()),
        other => Err(no_value(other)),
    }
}

const NO_CLOSURE: &str = "direct WASM does not yet support a `fun` that uses variables around it \
                          as a value, only a call of it, `map` and `fold`";

/// The registers of `f` that are written in more than one place, its contracts
/// included.
fn rewritten(f: &Func) -> Set<Reg> {
    fn writes(ops: &[Op], once: &mut Set<Reg>, again: &mut Set<Reg>) {
        for op in ops {
            let var = match op {
                Op::For(var, ..) => Some(*var),
                _ => None,
            };
            for d in crate::verify::parts(op).0.into_iter().chain(var) {
                if !once.insert(d) {
                    again.insert(d);
                }
            }
            for list in crate::rust::inner(op) {
                writes(list, once, again);
            }
        }
    }
    let mut once: Set<Reg> = f.params.iter().copied().collect();
    let mut again = Set::new();
    for ops in crate::rust::runs(f) {
        writes(ops, &mut once, &mut again);
    }
    again
}

/// Calls `each` for a `fun` and a variable that it uses, of those in `again`.
fn keep(
    ops: &[Op],
    again: &Set<Reg>,
    each: &mut dyn FnMut(Reg, Reg) -> Result<(), String>,
) -> Result<(), String> {
    for op in ops {
        if let Op::Closure(d, _, used) = op {
            let used: Set<Reg> = used.iter().copied().collect();
            for r in used.intersection(again) {
                each(*d, *r)?;
            }
        }
        for list in crate::rust::inner(op) {
            keep(list, again, each)?;
        }
    }
    Ok(())
}

fn no_value(name: &str) -> String {
    format!("direct WASM does not yet support built-in value `{name}`")
}

fn collect_callees<'a>(ops: &'a [Op], out: &mut Vec<&'a str>) {
    for op in ops {
        match op {
            Op::Call(_, name, _) | Op::FnRef(_, name) | Op::Closure(_, name, _) => {
                out.push(name.as_str());
            }
            Op::If(_, then, other) => {
                collect_callees(then, out);
                collect_callees(other, out);
            }
            Op::Block(body) | Op::Loop(body) | Op::For(_, _, _, body) => {
                collect_callees(body, out);
            }
            _ => {}
        }
    }
}
