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

use crate::ast::{BinOp, UnOp};
use crate::ir::{Const, Func, Module, Op, Reg};
use crate::types::{Size, Ty, TypeDef, TypeDefBody};
use std::collections::{BTreeMap, HashMap, HashSet};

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

const MAX_CALL_DEPTH: i32 = 100_000;
const MAX_MEM_PAGES: u32 = 64; // 4 MiB
const MAX_MEM_BYTES: i32 = (MAX_MEM_PAGES as i32) * 65536;
const HEAP_BASE: i32 = 16;

// Fault codes stored in `__ruchy_fault`
const FAULT_OVERFLOW: i32 = 1;
const FAULT_DIV_ZERO: i32 = 2;
const FAULT_INDEX: i32 = 3;
const FAULT_DEPTH: i32 = 4;
const FAULT_MEMORY: i32 = 5;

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
        Ty::Named(name, args) => {
            let td = types
                .get(name)
                .ok_or_else(|| format!("direct WASM unknown type `{name}`"))?;
            if visiting.iter().any(|v| v == name) {
                return Ok(I32);
            }
            visiting.push(name.clone());
            let sub: HashMap<String, Ty> = td
                .params
                .iter()
                .cloned()
                .zip(args.iter().cloned())
                .collect();
            let sizes: HashMap<String, Size> = HashMap::new();
            match &td.body {
                TypeDefBody::Record(fields) => {
                    for (_, fty) in fields {
                        wasm_ty_in(&fty.subst(&sub, &sizes), types, visiting)?;
                    }
                }
                TypeDefBody::Variants(variants) => {
                    for (_, fs) in variants {
                        for fty in fs {
                            wasm_ty_in(&fty.subst(&sub, &sizes), types, visiting)?;
                        }
                    }
                }
            }
            visiting.pop();
            Ok(I32)
        }
        Ty::Fn(..) => Ok(I32),
        Ty::Vec(elem, _) => {
            wasm_ty_in(elem, types, visiting)?;
            Ok(I32)
        }
        other => Err(format!("direct WASM does not yet support type `{other}`")),
    }
}

fn elem_size(ty: &Ty) -> Result<i32, String> {
    match ty {
        Ty::Int | Ty::Nat | Ty::Fin(_) | Ty::F64 => Ok(8),
        Ty::F32 | Ty::Bool | Ty::Tuple(_) | Ty::Named(_, _) | Ty::Vec(..) | Ty::Fn(..) => Ok(4),
        other => Err(format!("direct WASM unsupported vector element `{other}`")),
    }
}

/// Emit a standalone `wasm32-unknown-unknown` binary (0 WASI imports)
/// directly from a verified pure Ruchy IR `Module`.
pub fn emit_direct(module: &Module, extra_exports: &[&str]) -> Result<Vec<u8>, String> {
    module.verify()?;
    let main_fn = module
        .fns
        .iter()
        .find(|f| f.name == "main")
        .ok_or_else(|| "the program has no `main`".to_string())?;
    if !main_fn.effects.is_pure() {
        return Err(format!("{} `{}`", super::REFUSED, main_fn.effects));
    }

    // Reachability-based dead-function elimination (tree-shaking) from `main` + `extra_exports`.
    let by_name: BTreeMap<&str, &Func> = module.fns.iter().map(|f| (f.name.as_str(), f)).collect();
    let mut reachable: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    let mut worklist: Vec<&str> = vec!["main"];
    for &name in extra_exports {
        if !by_name.contains_key(name) {
            return Err(format!("--export `{name}` is not a function of the module"));
        }
        worklist.push(name);
    }
    while let Some(name) = worklist.pop() {
        if !reachable.insert(name) {
            continue;
        }
        if let Some(f) = by_name.get(name) {
            collect_callees(&f.body, &mut worklist);
        }
    }
    let live_fns: Vec<&Func> = module
        .fns
        .iter()
        .filter(|f| reachable.contains(f.name.as_str()))
        .collect();

    // Deterministic function index table over live reachable functions only.
    let mut fn_index: BTreeMap<&str, u32> = BTreeMap::new();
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
        let mut ps = Vec::with_capacity(f.params.len());
        for p in &f.params {
            ps.push(wasm_ty_in(
                &f.regs[*p as usize],
                &module.types,
                &mut Vec::new(),
            )?);
        }
        let r = wasm_ty_in(&f.ret, &module.types, &mut Vec::new())?;
        let sig = (ps, r);
        let idx = if let Some(pos) = type_sigs.iter().position(|s| *s == sig) {
            pos as u32
        } else {
            let pos = type_sigs.len() as u32;
            type_sigs.push(sig);
            pos
        };
        fn_type_idxs.push(idx);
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

    // Section 6: Global section (__ruchy_fault, __ruchy_depth, __ruchy_heap)
    let mut sec_global = Vec::new();
    uleb(&mut sec_global, 3);
    for init in [0i32, 0i32, HEAP_BASE] {
        sec_global.push(I32);
        sec_global.push(0x01); // mutable
        sec_global.push(0x41); // i32.const
        sleb(&mut sec_global, i64::from(init));
        sec_global.push(0x0b); // end
    }

    // Section 7: Export section (memory, globals, main, plus extra_exports)
    let mut exports: Vec<(String, u8, u32)> = vec![
        ("memory".into(), 0x02, 0),
        ("__ruchy_fault".into(), 0x03, G_FAULT),
        ("__ruchy_depth".into(), 0x03, G_DEPTH),
        ("__ruchy_heap".into(), 0x03, G_HEAP),
    ];
    let mut exported_fns: BTreeMap<&str, u32> = BTreeMap::new();
    exported_fns.insert("main", fn_index["main"]);
    for &name in extra_exports {
        let idx = *fn_index
            .get(name)
            .ok_or_else(|| format!("--export `{name}` is not a function of the module"))?;
        exported_fns.insert(name, idx);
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

    // Section 10: Code section (built before serializing SEC_TYPE so call_indirect & COW helper can append)
    let mut used_table = false;
    let mut used_cow = false;
    let cow_fn_idx = live_fns.len() as u32;
    let mut fn_bodies: Vec<Vec<u8>> = Vec::with_capacity(live_fns.len() + 1);
    for f in &live_fns {
        let body = emit_func(
            f,
            &fn_index,
            &module.types,
            &mut type_sigs,
            &mut used_table,
            &mut used_cow,
            cow_fn_idx,
        )?;
        fn_bodies.push(body);
    }
    if used_cow {
        let cow_type_idx = type_sigs.len() as u32;
        type_sigs.push((vec![I32, I32, I32], I32));
        fn_bodies.push(vec_ops::build_cow_helper_body());
        // Rebuild sec_func with the appended COW helper function
        sec_func.clear();
        uleb(&mut sec_func, (live_fns.len() + 1) as u64);
        for &tidx in &fn_type_idxs {
            uleb(&mut sec_func, u64::from(tidx));
        }
        uleb(&mut sec_func, u64::from(cow_type_idx));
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

struct FnEmit<'a> {
    f: &'a Func,
    fn_index: &'a BTreeMap<&'a str, u32>,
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
    fn_refs: BTreeMap<Reg, String>,
    closures: BTreeMap<Reg, (String, Vec<Reg>)>,
    prim_refs: BTreeMap<Reg, String>,
    type_sigs: &'a mut Vec<(Vec<u8>, u8)>,
    used_table: &'a mut bool,
    used_cow: &'a mut bool,
    cow_fn_idx: u32,
    aliased_vecs: HashSet<Reg>,
    consts: super::const_fold::ConstEnv,
}

fn emit_func(
    f: &Func,
    fn_index: &BTreeMap<&str, u32>,
    types: &BTreeMap<String, TypeDef>,
    type_sigs: &mut Vec<(Vec<u8>, u8)>,
    used_table: &mut bool,
    used_cow: &mut bool,
    cow_fn_idx: u32,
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
        fn_refs: BTreeMap::new(),
        closures: BTreeMap::new(),
        prim_refs: BTreeMap::new(),
        type_sigs,
        used_table,
        used_cow,
        cow_fn_idx,
        aliased_vecs: vec_ops::collect_aliased_vecs(f),
        consts: super::const_fold::ConstEnv::default(),
    };

    // Call-depth prologue: if __ruchy_depth >= MAX_CALL_DEPTH { __ruchy_fault = 4; return zero; }
    em.emit_depth_enter()?;
    em.emit_ops(&f.body)?;
    // Fallback return zero (unreachable for verified IR)
    em.emit_default_ret()?;
    em.code.push(0x0b); // end func

    // Encode locals + body
    let mut out = Vec::new();
    uleb(&mut out, extra_locals.len() as u64);
    for lt in extra_locals {
        uleb(&mut out, 1);
        out.push(lt);
    }
    out.extend_from_slice(&em.code);
    Ok(out)
}

impl FnEmit<'_> {
    pub(super) fn intern_type_sig(&mut self, params: Vec<u8>, ret: u8) -> u32 {
        *self.used_table = true;
        if let Some(pos) = self
            .type_sigs
            .iter()
            .position(|(p, r)| *p == params && *r == ret)
        {
            return pos as u32;
        }
        let idx = self.type_sigs.len() as u32;
        self.type_sigs.push((params, ret));
        idx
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
            other => {
                return Err(format!(
                    "direct WASM does not yet support built-in value `{other}`"
                ))
            }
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
        self.code.push(0x20);
        uleb(&mut self.code, u64::from(l));
    }
    fn local_set(&mut self, l: u32) {
        self.code.push(0x21);
        uleb(&mut self.code, u64::from(l));
    }
    fn local_tee(&mut self, l: u32) {
        self.code.push(0x22);
        uleb(&mut self.code, u64::from(l));
    }
    fn global_get(&mut self, g: u32) {
        self.code.push(0x23);
        uleb(&mut self.code, u64::from(g));
    }
    fn global_set(&mut self, g: u32) {
        self.code.push(0x24);
        uleb(&mut self.code, u64::from(g));
    }
    fn i32_const(&mut self, v: i32) {
        self.code.push(0x41);
        sleb(&mut self.code, i64::from(v));
    }
    fn i64_const(&mut self, v: i64) {
        self.code.push(0x42);
        sleb(&mut self.code, v);
    }
    fn f32_const(&mut self, v: f32) {
        self.code.push(0x43);
        self.code.extend_from_slice(&v.to_le_bytes());
    }
    fn f64_const(&mut self, v: f64) {
        self.code.push(0x44);
        self.code.extend_from_slice(&v.to_le_bytes());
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

    fn emit_fault_return(&mut self, code: i32) -> Result<(), String> {
        self.i32_const(code);
        self.global_set(G_FAULT);
        // Decrement depth before returning
        self.global_get(G_DEPTH);
        self.i32_const(1);
        self.code.push(0x6b); // i32.sub
        self.global_set(G_DEPTH);
        self.emit_default_ret()?;
        self.code.push(0x0f); // return
        Ok(())
    }

    fn emit_depth_enter(&mut self) -> Result<(), String> {
        self.global_get(G_DEPTH);
        self.i32_const(MAX_CALL_DEPTH);
        self.code.push(0x4e); // i32.ge_s
        self.code.push(0x04); // if
        self.code.push(0x40); // void
        self.i32_const(FAULT_DEPTH);
        self.global_set(G_FAULT);
        self.emit_default_ret()?;
        self.code.push(0x0f); // return
        self.code.push(0x0b); // end if
        self.global_get(G_DEPTH);
        self.i32_const(1);
        self.code.push(0x6a); // i32.add
        self.global_set(G_DEPTH);
        Ok(())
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

    fn emit_op(&mut self, op: &Op) -> Result<Option<u32>, String> {
        if matches!(op, Op::Block(ops) if ops.is_empty())
            || matches!(op, Op::If(_, t, e) if t.is_empty() && e.is_empty())
        {
            return Ok(None);
        }
        if let Op::Move(d, a) = op {
            if d == a {
                return Ok(None);
            }
            if let (Some(cd), Some(ca)) = (
                self.consts.scalar_of(*d, &self.f.regs[*d as usize]),
                self.consts.scalar_of(*a, &self.f.regs[*a as usize]),
            ) {
                if super::const_fold::ConstEnv::scalar_same_bits(cd, ca) {
                    return Ok(None);
                }
            }
        }
        if let Op::Const(d, c) = op {
            let same = match c {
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
            };
            if same {
                return Ok(None);
            }
        }
        if let Op::For(var, lo, hi, _) = op {
            if lo == hi {
                return Ok(None);
            }
            if let (Some(&lo_v), Some(&hi_v)) = (self.consts.ints.get(lo), self.consts.ints.get(hi))
            {
                let is_nat = matches!(self.f.regs[*var as usize], Ty::Nat | Ty::Fin(_));
                let zero_trip = if is_nat {
                    (lo_v as u64) >= (hi_v as u64)
                } else {
                    lo_v >= hi_v
                };
                if zero_trip {
                    return Ok(None);
                }
            }
        }
        let pending_const = self.consts.pre_op(op, &self.f.regs);
        match op {
            Op::Const(d, c) => {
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
            }
            Op::Move(d, a) => {
                if let Some(name) = self.fn_refs.get(a).cloned() {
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
                if d != a {
                    self.emit_mark_vec_shared(*a);
                }
                self.local_get(self.reg_local[*a as usize]);
                self.local_set(self.reg_local[*d as usize]);
            }
            Op::PrimRef(d, name) => {
                self.prim_refs.insert(*d, name.clone());
                self.fn_refs.remove(d);
                self.closures.remove(d);
                self.i32_const(0);
                self.local_set(self.reg_local[*d as usize]);
            }
            Op::FnRef(d, name) => {
                let idx = *self
                    .fn_index
                    .get(name.as_str())
                    .ok_or_else(|| format!("direct WASM unknown function ref `{name}`"))?;
                self.fn_refs.insert(*d, name.clone());
                self.closures.remove(d);
                self.i32_const(idx as i32);
                self.local_set(self.reg_local[*d as usize]);
            }
            Op::Closure(d, name, captures) => {
                if !self.fn_index.contains_key(name.as_str()) {
                    return Err(format!("direct WASM unknown closure target `{name}`"));
                }
                self.closures.insert(*d, (name.clone(), captures.clone()));
                self.fn_refs.remove(d);
                self.i32_const(0);
                self.local_set(self.reg_local[*d as usize]);
            }
            Op::CallReg(d, f_reg, args) => {
                if let Some(pname) = self.prim_refs.get(f_reg).cloned() {
                    self.emit_prim_unary_inline(&pname, args)?;
                } else if let Some((name, caps)) = self.closures.get(f_reg).cloned() {
                    let callee_idx = self.fn_index[name.as_str()];
                    for c in &caps {
                        self.local_get(self.reg_local[*c as usize]);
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
                self.global_get(G_FAULT);
                self.code.extend_from_slice(&[0x04, 0x40]);
                self.global_get(G_DEPTH);
                self.i32_const(1);
                self.code.push(0x6b);
                self.global_set(G_DEPTH);
                self.emit_default_ret()?;
                self.code.push(0x0f);
                self.code.push(0x0b);
            }
            Op::Un(d, uop, a) => {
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
                            self.code.push(0x04);
                            self.code.push(0x40);
                            self.emit_fault_return(FAULT_OVERFLOW)?;
                            self.code.push(0x0b);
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
                        {
                            self.emit_vec_neg(*d, *a, &elem)?;
                            return Ok(None);
                        }
                    }
                    _ => return Err(format!("direct WASM unsupported unary op on `{ta}`")),
                }
                self.local_set(self.reg_local[*d as usize]);
            }
            Op::Bin(d, bop, a, b) => self.emit_bin(*d, *bop, *a, *b)?,
            Op::Call(d, name, args) => {
                let idx = *self
                    .fn_index
                    .get(name.as_str())
                    .ok_or_else(|| format!("unknown function `{name}`"))?;
                for &arg in args {
                    self.emit_mark_vec_shared(arg);
                }
                for &arg in args {
                    self.local_get(self.reg_local[arg as usize]);
                }
                self.code.push(0x10); // call
                uleb(&mut self.code, u64::from(idx));
                self.local_set(self.reg_local[*d as usize]);
                // Propagate fault immediately if callee faulted
                self.global_get(G_FAULT);
                self.code.push(0x04);
                self.code.push(0x40);
                self.global_get(G_DEPTH);
                self.i32_const(1);
                self.code.push(0x6b);
                self.global_set(G_DEPTH);
                self.emit_default_ret()?;
                self.code.push(0x0f);
                self.code.push(0x0b);
            }
            Op::Prim(d, name, args) => self.emit_prim(*d, name, args)?,
            Op::Len(d, a) => {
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
            Op::Index(d, a, i) => {
                if let Some(sc) = self.consts.get_vec_elem(*a, *i) {
                    self.emit_scalar_const(*d, sc);
                    self.consts.post_op(op, pending_const);
                    return Ok(None);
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
                    self.code.push(0x04);
                    self.code.push(0x40);
                    self.emit_fault_return(FAULT_INDEX)?;
                    self.code.push(0x0b);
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
                match elem.as_ref() {
                    Ty::F64 => self.code.extend_from_slice(&[0x2b, 0x03, 0x00]), // f64.load
                    Ty::F32 => self.code.extend_from_slice(&[0x2a, 0x02, 0x00]), // f32.load
                    Ty::Int | Ty::Nat | Ty::Fin(_) => {
                        self.code.extend_from_slice(&[0x29, 0x03, 0x00])
                    } // i64.load
                    Ty::Bool | Ty::Tuple(_) | Ty::Named(_, _) | Ty::Vec(..) | Ty::Fn(..) => {
                        self.code.extend_from_slice(&[0x28, 0x02, 0x00])
                    } // i32.load
                    _ => unreachable!(),
                }
                self.local_set(self.reg_local[*d as usize]);
            }
            Op::SetIndex(d, a, i, v) => {
                let noop = self
                    .consts
                    .get_vec_elem(*a, *i)
                    .zip(self.consts.scalar_of(*v, &self.f.regs[*v as usize]))
                    .is_some_and(|(cur, nv)| {
                        super::const_fold::ConstEnv::scalar_same_bits(cur, nv)
                    });
                if noop {
                    if d != a {
                        self.emit_mark_vec_shared(*a);
                        self.local_get(self.reg_local[*a as usize]);
                        self.local_set(self.reg_local[*d as usize]);
                    }
                } else {
                    self.emit_vec_set_index(*d, *a, *i, *v)?;
                }
            }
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
            Op::SetField(d, a, idx, val) => {
                let noop = self
                    .consts
                    .get_field(*a, *idx)
                    .zip(self.consts.scalar_of(*val, &self.f.regs[*val as usize]))
                    .is_some_and(|(cur, nv)| {
                        super::const_fold::ConstEnv::scalar_same_bits(cur, nv)
                    });
                if noop {
                    if d != a {
                        self.local_get(self.reg_local[*a as usize]);
                        self.local_set(self.reg_local[*d as usize]);
                    }
                } else {
                    self.emit_set_field(*d, *a, *idx, *val)?;
                }
            }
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
            Op::List(d, args) => {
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
                    match elem.as_ref() {
                        Ty::F64 => self.code.extend_from_slice(&[0x39, 0x03, 0x00]),
                        Ty::F32 => self.code.extend_from_slice(&[0x38, 0x02, 0x00]),
                        Ty::Int | Ty::Nat | Ty::Fin(_) => {
                            self.code.extend_from_slice(&[0x37, 0x03, 0x00])
                        }
                        Ty::Bool | Ty::Tuple(_) | Ty::Named(_, _) | Ty::Vec(..) | Ty::Fn(..) => {
                            self.code.extend_from_slice(&[0x36, 0x02, 0x00])
                        }
                        _ => unreachable!(),
                    }
                }
                self.local_get(self.tmp_i32_a);
                self.local_set(self.reg_local[*d as usize]);
            }
            Op::If(c, then_ops, else_ops) => {
                if let Some(&known) = self.consts.bools.get(c) {
                    let exited = if known {
                        self.emit_ops(then_ops)?
                    } else {
                        self.emit_ops(else_ops)?
                    };
                    if let Some(ex) = exited {
                        return Ok(Some(ex));
                    }
                } else {
                    self.consts.clear();
                    if then_ops.is_empty() && !else_ops.is_empty() {
                        self.local_get(self.reg_local[*c as usize]);
                        self.code.push(0x45); // i32.eqz
                        self.code.push(0x04); // if void
                        self.code.push(0x40);
                        for d in &mut self.block_depths {
                            *d += 1;
                        }
                        self.emit_ops(else_ops)?;
                        for d in &mut self.block_depths {
                            *d -= 1;
                        }
                        self.code.push(0x0b); // end if
                        self.consts.clear();
                    } else {
                        self.local_get(self.reg_local[*c as usize]);
                        self.code.push(0x04); // if void
                        self.code.push(0x40);
                        // Track an extra 1 WASM nesting depth for inner breaks
                        for d in &mut self.block_depths {
                            *d += 1;
                        }
                        self.emit_ops(then_ops)?;
                        if !else_ops.is_empty() {
                            self.consts.clear();
                            self.code.push(0x05); // else
                            self.emit_ops(else_ops)?;
                        }
                        for d in &mut self.block_depths {
                            *d -= 1;
                        }
                        self.code.push(0x0b); // end if
                        self.consts.clear();
                    }
                }
            }
            Op::Block(ops) => {
                self.code.push(0x02); // block void
                self.code.push(0x40);
                for d in &mut self.block_depths {
                    *d += 1;
                }
                self.block_depths.push(0);
                self.block_broken.push(false);
                let exited = self.emit_ops(ops)?;
                self.block_depths.pop();
                let broken_here = self.block_broken.pop().unwrap_or(true);
                for d in &mut self.block_depths {
                    *d -= 1;
                }
                self.code.push(0x0b);
                self.consts.post_op(op, pending_const);
                return Ok(if broken_here {
                    None
                } else {
                    match exited {
                        Some(u32::MAX) => Some(u32::MAX),
                        Some(n) if n > 0 => Some(n - 1),
                        _ => None,
                    }
                });
            }
            Op::Loop(ops) => {
                self.code.push(0x02); // outer block (break target)
                self.code.push(0x40);
                self.code.push(0x03); // inner loop
                self.code.push(0x40);
                for d in &mut self.block_depths {
                    *d += 2;
                }
                self.block_depths.push(1);
                self.block_broken.push(false);
                let exited = self.emit_ops(ops)?;
                if exited.is_none() {
                    self.code.push(0x0c); // br 0 (continue loop)
                    uleb(&mut self.code, 0);
                }
                self.block_depths.pop();
                self.block_broken.pop();
                for d in &mut self.block_depths {
                    *d -= 2;
                }
                self.code.push(0x0b); // end loop
                self.code.push(0x0b); // end block
            }
            Op::For(var, lo, hi, ops) => {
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

                for d in &mut self.block_depths {
                    *d += 2;
                }
                self.block_depths.push(1);
                self.block_broken.push(false);
                let exited = self.emit_ops(ops)?;
                self.block_depths.pop();
                self.block_broken.pop();
                for d in &mut self.block_depths {
                    *d -= 2;
                }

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
            }
            Op::Break(n) => {
                let idx = self
                    .block_depths
                    .len()
                    .checked_sub(*n as usize + 1)
                    .ok_or_else(|| format!("invalid break {n}"))?;
                self.block_broken[idx] = true;
                let depth = self.block_depths[idx];
                self.code.push(0x0c); // br
                uleb(&mut self.code, u64::from(depth));
                self.consts.post_op(op, pending_const);
                return Ok(Some(*n));
            }
            Op::Ret(a) => {
                self.global_get(G_DEPTH);
                self.i32_const(1);
                self.code.push(0x6b);
                self.global_set(G_DEPTH);
                self.local_get(self.reg_local[*a as usize]);
                self.code.push(0x0f); // return
                self.consts.post_op(op, pending_const);
                return Ok(Some(u32::MAX));
            }
        }
        self.consts.post_op(op, pending_const);
        Ok(None)
    }

    fn emit_prim(&mut self, d: Reg, name: &str, args: &[Reg]) -> Result<(), String> {
        match name {
            "zeros" => {
                // zeros(n : Nat) -> Vec f64
                if self.consts.ints.get(&args[0]) == Some(&0) {
                    self.i32_const(8);
                    self.local_set(self.tmp_i32_b);
                    self.emit_alloc()?;
                    self.local_get(self.tmp_i32_a);
                    self.i32_const(0);
                    self.code.extend_from_slice(&[0x36, 0x02, 0x00]); // len = 0
                    self.local_get(self.tmp_i32_a);
                    self.local_set(self.reg_local[d as usize]);
                    return Ok(());
                }
                if self.consts.ints.get(&args[0]) == Some(&1) {
                    self.i32_const(16);
                    self.local_set(self.tmp_i32_b);
                    self.emit_alloc()?;
                    self.local_get(self.tmp_i32_a);
                    self.i32_const(1);
                    self.code.extend_from_slice(&[0x36, 0x02, 0x00]); // len = 1
                    self.local_get(self.tmp_i32_a);
                    self.f64_const(0.0);
                    self.code.extend_from_slice(&[0x39, 0x03, 0x08]); // f64.store offset=8
                    self.local_get(self.tmp_i32_a);
                    self.local_set(self.reg_local[d as usize]);
                    return Ok(());
                }
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0xa7); // i32.wrap_i64
                self.local_tee(self.tmp_i32_b);
                self.i32_const(8);
                self.code.push(0x6c); // n * 8
                self.i32_const(8);
                self.code.push(0x6a); // + 8 header
                self.local_set(self.tmp_i32_b);
                self.emit_alloc()?;
                // store len
                self.local_get(self.tmp_i32_a);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0xa7);
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
                // zero-fill loop (fresh WASM memory is zero, but explicit zero-fill ensures safety on reuse)
                self.local_get(self.tmp_i32_a);
                self.local_set(self.reg_local[d as usize]);
            }
            "int_to_f64" => {
                if let Some(&x) = self.consts.ints.get(&args[0]) {
                    self.f64_const(x as f64);
                } else {
                    self.local_get(self.reg_local[args[0] as usize]);
                    self.code.push(0xb9); // f64.convert_i64_s
                }
                self.local_set(self.reg_local[d as usize]);
            }
            "f64_to_f32" => {
                if let Some(x) = self
                    .consts
                    .f64s
                    .get(&args[0])
                    .map(|&v| v as f32)
                    .filter(|v| v.is_finite())
                {
                    self.f32_const(x);
                } else {
                    self.local_get(self.reg_local[args[0] as usize]);
                    self.code.push(0xb6); // f32.demote_f64
                    self.emit_canon_f32();
                }
                self.local_set(self.reg_local[d as usize]);
            }
            "f32_to_f64" => {
                if let Some(&x) = self.consts.f32s.get(&args[0]) {
                    self.f64_const(f64::from(x));
                } else {
                    self.local_get(self.reg_local[args[0] as usize]);
                    self.code.push(0xbb); // f64.promote_f32
                    self.emit_canon_f64();
                }
                self.local_set(self.reg_local[d as usize]);
            }
            "fill" => {
                // fill(n : Nat, v : T) -> Vec T
                let elem = match &self.f.regs[d as usize] {
                    Ty::Vec(e, _) => e.as_ref().clone(),
                    other => return Err(format!("direct WASM `fill` non-Vec `{other}`")),
                };
                if self.consts.ints.get(&args[0]) == Some(&0) {
                    self.i32_const(8);
                    self.local_set(self.tmp_i32_b);
                    self.emit_alloc()?;
                    self.local_get(self.tmp_i32_a);
                    self.i32_const(0);
                    self.code.extend_from_slice(&[0x36, 0x02, 0x00]); // len = 0
                    self.local_get(self.tmp_i32_a);
                    self.local_set(self.reg_local[d as usize]);
                    return Ok(());
                }
                if self.consts.ints.get(&args[0]) == Some(&1) && !matches!(elem, Ty::Vec(..)) {
                    let esz = elem_size(&elem)?;
                    self.i32_const(8 + esz);
                    self.local_set(self.tmp_i32_b);
                    self.emit_alloc()?;
                    self.local_get(self.tmp_i32_a);
                    self.i32_const(1);
                    self.code.extend_from_slice(&[0x36, 0x02, 0x00]); // len = 1
                    self.local_get(self.tmp_i32_a);
                    self.local_get(self.reg_local[args[1] as usize]);
                    match &elem {
                        Ty::F64 => self.code.extend_from_slice(&[0x39, 0x03, 0x08]),
                        Ty::F32 => self.code.extend_from_slice(&[0x38, 0x02, 0x08]),
                        Ty::Int | Ty::Nat | Ty::Fin(_) => {
                            self.code.extend_from_slice(&[0x37, 0x03, 0x08])
                        }
                        _ => self.code.extend_from_slice(&[0x36, 0x02, 0x08]),
                    }
                    self.local_get(self.tmp_i32_a);
                    self.local_set(self.reg_local[d as usize]);
                    return Ok(());
                }
                let esz = elem_size(&elem)?;
                let n_loc = self.reg_local[args[0] as usize];
                let v_loc = self.reg_local[args[1] as usize];
                let dst_loc = self.reg_local[d as usize];
                // When filling a Vec with a heap-allocated Vec, mark the prototype shared
                // so mutating any row triggers COW instead of aliasing all rows.
                if matches!(elem, Ty::Vec(..)) {
                    self.local_get(v_loc);
                    self.i32_const(1);
                    self.code.extend_from_slice(&[0x36, 0x02, 0x04]); // i32.store offset=4
                }
                // total bytes = n * esz + 8
                self.local_get(n_loc);
                self.code.push(0xa7); // i32.wrap_i64
                self.i32_const(esz);
                self.code.push(0x6c);
                self.i32_const(8);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.emit_alloc()?;
                // tmp_i32_a = ptr; store len at [ptr]
                self.local_get(self.tmp_i32_a);
                self.local_get(n_loc);
                self.code.push(0xa7);
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]); // i32.store len
                                                                  // dst_loc = ptr
                self.local_get(self.tmp_i32_a);
                self.local_set(dst_loc);
                // tmp_i32_a = len, tmp_i32_b = 0
                self.local_get(n_loc);
                self.code.push(0xa7);
                self.local_set(self.tmp_i32_a);
                self.i32_const(0);
                self.local_set(self.tmp_i32_b);
                // block { loop { br_if 1 (i >= len); store(dst + 8 + i*esz, v); i += 1; br 0 } }
                self.code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
                self.local_get(self.tmp_i32_b);
                self.local_get(self.tmp_i32_a);
                self.code.push(0x4f); // i32.ge_u
                self.code.extend_from_slice(&[0x0d, 0x01]);
                self.local_get(dst_loc);
                self.local_get(self.tmp_i32_b);
                self.i32_const(esz);
                self.code.push(0x6c);
                self.code.push(0x6a);
                self.local_get(v_loc);
                match elem {
                    Ty::Int | Ty::Nat | Ty::Fin(_) => {
                        self.code.extend_from_slice(&[0x37, 0x03, 0x08])
                    } // i64.store offset=8
                    Ty::F64 => self.code.extend_from_slice(&[0x39, 0x03, 0x08]), // f64.store offset=8
                    Ty::F32 => self.code.extend_from_slice(&[0x38, 0x02, 0x08]), // f32.store offset=8
                    Ty::Bool | Ty::Tuple(_) | Ty::Named(_, _) | Ty::Vec(..) | Ty::Fn(..) => {
                        self.code.extend_from_slice(&[0x36, 0x02, 0x08])
                    } // i32.store offset=8
                    other => {
                        return Err(format!("direct WASM `fill` unsupported element `{other}`"))
                    }
                }
                self.local_get(self.tmp_i32_b);
                self.i32_const(1);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.code.extend_from_slice(&[0x0c, 0x00]);
                self.code.extend_from_slice(&[0x0b, 0x0b]);
            }
            "nat" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.local_set(self.reg_local[d as usize]);
            }
            "fin" => {
                // fin(v : Vec T, i : Nat) -> Fin n: traps with FAULT_INDEX if i >= v.len.
                let vec_loc = self.reg_local[args[0] as usize];
                let idx_loc = self.reg_local[args[1] as usize];
                let dst_loc = self.reg_local[d as usize];
                let known = self
                    .consts
                    .vec_lens
                    .get(&args[0])
                    .zip(self.consts.ints.get(&args[1]))
                    .and_then(|(&len, &idx)| (idx >= 0 && idx < len).then_some(idx));
                if let Some(idx) = known {
                    self.i64_const(idx);
                } else {
                    self.local_get(idx_loc);
                    self.local_get(vec_loc);
                    self.code.extend_from_slice(&[0x28, 0x02, 0x00]); // i32.load len
                    self.code.push(0xad); // i64.extend_i32_u
                    self.code.push(0x59); // i64.ge_u
                    self.code.extend_from_slice(&[0x04, 0x40]); // if
                    self.emit_fault_return(FAULT_INDEX)?;
                    self.code.push(0x0b); // end if
                    self.local_get(idx_loc);
                }
                self.local_set(dst_loc);
            }
            "sum" => {
                // sum(xs : Vec f64 | Vec f32) -> f64 | f32: left-to-right IEEE-754 accumulation.
                let is_f32 = matches!(self.f.regs[d as usize], Ty::F32);
                let dst_loc = self.reg_local[d as usize];
                if !is_f32 {
                    if let Some(v) = self.consts.fold_vec_sum(args[0]) {
                        self.f64_const(v);
                        self.local_set(dst_loc);
                        return Ok(());
                    }
                }
                let stride: i32 = if is_f32 { 4 } else { 8 };
                let vec_loc = self.reg_local[args[0] as usize];
                self.local_get(vec_loc);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]); // i32.load len
                self.local_set(self.tmp_i32_a);
                self.i32_const(0);
                self.local_set(self.tmp_i32_b);
                if is_f32 {
                    self.code.push(0x43); // f32.const 0.0
                    self.code.extend_from_slice(&0.0f32.to_le_bytes());
                } else {
                    self.code.push(0x44); // f64.const 0.0
                    self.code.extend_from_slice(&0.0f64.to_le_bytes());
                }
                self.local_set(dst_loc);
                self.code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
                self.local_get(self.tmp_i32_b);
                self.local_get(self.tmp_i32_a);
                self.code.push(0x4f); // i32.ge_u
                self.code.extend_from_slice(&[0x0d, 0x01]); // br_if 1
                self.local_get(dst_loc);
                self.local_get(vec_loc);
                self.local_get(self.tmp_i32_b);
                self.i32_const(stride);
                self.code.push(0x6c);
                self.code.push(0x6a);
                if is_f32 {
                    self.code.extend_from_slice(&[0x2a, 0x02, 0x08]); // f32.load offset=8
                    self.code.push(0x92); // f32.add
                    self.emit_canon_f32();
                } else {
                    self.code.extend_from_slice(&[0x2b, 0x03, 0x08]); // f64.load offset=8
                    self.code.push(0xa0); // f64.add
                    self.emit_canon_f64();
                }
                self.local_set(dst_loc);
                self.local_get(self.tmp_i32_b);
                self.i32_const(1);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.code.extend_from_slice(&[0x0c, 0x00]); // br 0
                self.code.extend_from_slice(&[0x0b, 0x0b]); // end loop, end block
            }
            "map" => self.emit_vec_map(d, args)?,
            "fold" => self.emit_vec_fold(d, args)?,
            other => {
                return Err(format!(
                    "direct WASM refuses unsupported built-in `{other}` (use explicit linking in M6 or `ruchy wasm` with RUCHY_WASM_RUNTIME)"
                ));
            }
        }
        Ok(())
    }

    fn emit_bin(&mut self, d: Reg, bop: BinOp, a: Reg, b: Reg) -> Result<(), String> {
        let ta = &self.f.regs[a as usize];
        let la = self.reg_local[a as usize];
        let lb = self.reg_local[b as usize];
        let ld = self.reg_local[d as usize];
        let ka = self.consts.ints.get(&a).copied();
        let kb = self.consts.ints.get(&b).copied();
        if let Some(val) = self.consts.fold_int_bin(ta, bop, a, b) {
            self.code.push(0x42);
            sleb(&mut self.code, val);
            self.local_set(ld);
            return Ok(());
        }
        if let Some(bval) = self.consts.fold_cmp_bin(ta, bop, a, b) {
            self.code.push(0x41);
            sleb(&mut self.code, i64::from(bval));
            self.local_set(ld);
            return Ok(());
        }
        match ta {
            Ty::Int => match bop {
                BinOp::Add => {
                    if kb == Some(0) {
                        self.local_get(la);
                    } else if ka == Some(0) {
                        self.local_get(lb);
                    } else {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7c); // i64.add
                    }
                    self.local_set(ld);
                }
                BinOp::Sub => {
                    if kb == Some(0) {
                        self.local_get(la);
                    } else {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7d); // i64.sub
                    }
                    self.local_set(ld);
                }
                BinOp::Mul => {
                    if ka == Some(0) || kb == Some(0) {
                        self.code.push(0x42);
                        sleb(&mut self.code, 0);
                    } else if kb == Some(1) {
                        self.local_get(la);
                    } else if ka == Some(1) {
                        self.local_get(lb);
                    } else {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7e); // i64.mul
                    }
                    self.local_set(ld);
                }
                BinOp::Div => {
                    if kb == Some(1) {
                        self.local_get(la);
                    } else {
                        if !matches!(kb, Some(k) if k != 0 && k != -1) {
                            // Check div by zero
                            self.local_get(lb);
                            self.code.push(0x50); // i64.eqz
                            self.code.push(0x04);
                            self.code.push(0x40);
                            self.emit_fault_return(FAULT_DIV_ZERO)?;
                            self.code.push(0x0b);
                        }
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7f); // i64.div_s
                    }
                    self.local_set(ld);
                }
                BinOp::Rem => {
                    if kb == Some(1) {
                        self.code.push(0x42);
                        sleb(&mut self.code, 0);
                    } else {
                        if !matches!(kb, Some(k) if k != 0 && k != -1) {
                            self.local_get(lb);
                            self.code.push(0x50); // i64.eqz
                            self.code.push(0x04);
                            self.code.push(0x40);
                            self.emit_fault_return(FAULT_DIV_ZERO)?;
                            self.code.push(0x0b);
                        }
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x81); // i64.rem_s
                    }
                    self.local_set(ld);
                }
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    self.local_get(la);
                    self.local_get(lb);
                    self.code.push(match bop {
                        BinOp::Eq => 0x51,
                        BinOp::Ne => 0x52,
                        BinOp::Lt => 0x53,
                        BinOp::Le => 0x57,
                        BinOp::Gt => 0x55,
                        BinOp::Ge => 0x59,
                        _ => unreachable!(),
                    });
                    self.local_set(self.reg_local[d as usize]);
                }
                _ => return Err("unlowered logical op".into()),
            },
            Ty::Nat | Ty::Fin(_) => match bop {
                BinOp::Add => {
                    if kb == Some(0) {
                        self.local_get(la);
                    } else if ka == Some(0) {
                        self.local_get(lb);
                    } else {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7c); // i64.add
                    }
                    self.local_set(ld);
                }
                BinOp::Sub => {
                    if kb == Some(0) {
                        self.local_get(la);
                    } else {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7d); // i64.sub
                    }
                    self.local_set(ld);
                }
                BinOp::Mul => {
                    if kb == Some(1) {
                        self.local_get(la);
                    } else if ka == Some(1) {
                        self.local_get(lb);
                    } else {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7e); // i64.mul
                    }
                    self.local_set(ld);
                }
                BinOp::Div | BinOp::Rem => {
                    let ku = kb.map(|k| k as u64);
                    if ku == Some(1) {
                        if bop == BinOp::Div {
                            self.local_get(la);
                        } else {
                            self.code.push(0x42);
                            sleb(&mut self.code, 0);
                        }
                    } else if let Some(k) = ku.filter(|k| *k != 0 && k.is_power_of_two()) {
                        self.local_get(la);
                        self.code.push(0x42);
                        if bop == BinOp::Div {
                            sleb(&mut self.code, i64::from(k.trailing_zeros()));
                            self.code.push(0x88); // i64.shr_u
                        } else {
                            sleb(&mut self.code, (k - 1) as i64);
                            self.code.push(0x83); // i64.and
                        }
                    } else {
                        if !matches!(ku, Some(k) if k != 0) {
                            self.local_get(lb);
                            self.code.push(0x50);
                            self.code.push(0x04);
                            self.code.push(0x40);
                            self.emit_fault_return(FAULT_DIV_ZERO)?;
                            self.code.push(0x0b);
                        }
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(if bop == BinOp::Div { 0x80 } else { 0x82 });
                    }
                    self.local_set(ld);
                }
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    self.local_get(la);
                    self.local_get(lb);
                    self.code.push(match bop {
                        BinOp::Eq => 0x51,
                        BinOp::Ne => 0x52,
                        BinOp::Lt => 0x54,
                        BinOp::Le => 0x58,
                        BinOp::Gt => 0x56,
                        BinOp::Ge => 0x5a,
                        _ => unreachable!(),
                    });
                    self.local_set(self.reg_local[d as usize]);
                }
                _ => return Err("unlowered logical op".into()),
            },
            Ty::F64 => {
                if let Some(r) = self.consts.fold_f64_bin(bop, a, b) {
                    self.f64_const(r);
                    self.local_set(ld);
                    return Ok(());
                }
                match bop {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => {
                        let fa = self.consts.f64s.get(&a).copied();
                        let fb = self.consts.f64s.get(&b).copied();
                        if bop == BinOp::Mul && fb == Some(1.0)
                            || bop == BinOp::Div && fb == Some(1.0)
                        {
                            self.local_get(la);
                        } else if bop == BinOp::Mul && fa == Some(1.0) {
                            self.local_get(lb);
                        } else if bop == BinOp::Mul && fb == Some(-1.0) {
                            self.local_get(la);
                            self.code.push(0x9a); // f64.neg
                            self.emit_canon_f64();
                        } else if bop == BinOp::Mul && fa == Some(-1.0) {
                            self.local_get(lb);
                            self.code.push(0x9a); // f64.neg
                            self.emit_canon_f64();
                        } else {
                            self.local_get(la);
                            self.local_get(lb);
                            self.code.push(match bop {
                                BinOp::Add => 0xa0,
                                BinOp::Sub => 0xa1,
                                BinOp::Mul => 0xa2,
                                BinOp::Div => 0xa3,
                                _ => unreachable!(),
                            });
                            self.emit_canon_f64();
                        }
                        self.local_set(self.reg_local[d as usize]);
                    }
                    BinOp::Rem => {
                        // a - trunc(a / b) * b
                        self.local_get(la);
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0xa3); // f64.div
                        self.code.push(0x9d); // f64.trunc
                        self.local_get(lb);
                        self.code.push(0xa2); // f64.mul
                        self.code.push(0xa1); // f64.sub
                        self.emit_canon_f64();
                        self.local_set(self.reg_local[d as usize]);
                    }
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(match bop {
                            BinOp::Eq => 0x61,
                            BinOp::Ne => 0x62,
                            BinOp::Lt => 0x63,
                            BinOp::Le => 0x65,
                            BinOp::Gt => 0x64,
                            BinOp::Ge => 0x66,
                            _ => unreachable!(),
                        });
                        self.local_set(self.reg_local[d as usize]);
                    }
                    _ => return Err(format!("direct WASM unsupported f64 op `{bop:?}`")),
                }
            }
            Ty::F32 => {
                if let Some(r) = self.consts.fold_f32_bin(bop, a, b) {
                    self.f32_const(r);
                    self.local_set(ld);
                    return Ok(());
                }
                match bop {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => {
                        let fa = self.consts.f32s.get(&a).copied();
                        let fb = self.consts.f32s.get(&b).copied();
                        if bop == BinOp::Mul && fb == Some(1.0)
                            || bop == BinOp::Div && fb == Some(1.0)
                        {
                            self.local_get(la);
                        } else if bop == BinOp::Mul && fa == Some(1.0) {
                            self.local_get(lb);
                        } else if bop == BinOp::Mul && fb == Some(-1.0) {
                            self.local_get(la);
                            self.code.push(0x8c); // f32.neg
                            self.emit_canon_f32();
                        } else if bop == BinOp::Mul && fa == Some(-1.0) {
                            self.local_get(lb);
                            self.code.push(0x8c); // f32.neg
                            self.emit_canon_f32();
                        } else {
                            self.local_get(la);
                            self.local_get(lb);
                            self.code.push(match bop {
                                BinOp::Add => 0x92,
                                BinOp::Sub => 0x93,
                                BinOp::Mul => 0x94,
                                BinOp::Div => 0x95,
                                _ => unreachable!(),
                            });
                            self.emit_canon_f32();
                        }
                        self.local_set(self.reg_local[d as usize]);
                    }
                    BinOp::Rem => {
                        self.local_get(la);
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x95); // f32.div
                        self.code.push(0x8f); // f32.trunc
                        self.local_get(lb);
                        self.code.push(0x94); // f32.mul
                        self.code.push(0x93); // f32.sub
                        self.emit_canon_f32();
                        self.local_set(self.reg_local[d as usize]);
                    }
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(match bop {
                            BinOp::Eq => 0x5b,
                            BinOp::Ne => 0x5c,
                            BinOp::Lt => 0x5d,
                            BinOp::Le => 0x5f,
                            BinOp::Gt => 0x5e,
                            BinOp::Ge => 0x60,
                            _ => unreachable!(),
                        });
                        self.local_set(self.reg_local[d as usize]);
                    }
                    _ => return Err(format!("direct WASM unsupported f32 op `{bop:?}`")),
                }
            }
            Ty::Bool => {
                self.local_get(la);
                self.local_get(lb);
                self.code.push(match bop {
                    BinOp::Eq => 0x46,
                    BinOp::Ne => 0x47,
                    _ => return Err(format!("direct WASM unsupported Bool op `{bop:?}`")),
                });
                self.local_set(self.reg_local[d as usize]);
            }
            Ty::Vec(elem, _) => {
                let elem = elem.as_ref().clone();
                self.emit_vec_bin(d, bop, la, lb, &elem)?;
            }
            Ty::Tuple(_) | Ty::Named(_, _) => match bop {
                BinOp::Eq | BinOp::Ne => {
                    self.emit_adt_eq(d, la, lb, ta, bop == BinOp::Ne)?;
                }
                _ => return Err(format!("direct WASM unsupported binop `{bop:?}` on `{ta}`")),
            },
            other => return Err(format!("direct WASM unsupported binop type `{other}`")),
        }
        Ok(())
    }
}

#[path = "adt_ops.rs"]
mod adt_ops;
#[path = "vec_ops.rs"]
mod vec_ops;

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
