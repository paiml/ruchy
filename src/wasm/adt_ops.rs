//! Direct WASM tuple, user-defined record, and tagged-enum (ADT) emission.
//!
//! Memory layout (all slots 8-byte aligned in exported linear `memory`):
//! - Empty tuple `()` / empty record: pointer `0` (no allocation).
//! - Non-empty `Tuple` or `Record`: `[slot_0 (8B), slot_1 (8B), ...]`.
//! - `Variant(tag, fields)`: `[tag: i64 (8B), payload_0 (8B), payload_1 (8B), ...]`.

use super::{uleb, wasm_ty_in, FnEmit, F32, F64, I32, I64};
use crate::ir::Reg;
use crate::types::{Size, Ty, TypeDef, TypeDefBody};
use std::collections::{BTreeMap, HashMap};

pub(super) fn resolve_record_fields(
    ty: &Ty,
    types: &BTreeMap<String, TypeDef>,
) -> Result<Vec<Ty>, String> {
    match ty {
        Ty::Tuple(ts) => Ok(ts.clone()),
        Ty::Named(name, args) => {
            let td = types
                .get(name)
                .ok_or_else(|| format!("direct WASM unknown type `{name}`"))?;
            let sub: HashMap<String, Ty> = td
                .params
                .iter()
                .cloned()
                .zip(args.iter().cloned())
                .collect();
            let sizes: HashMap<String, Size> = HashMap::new();
            match &td.body {
                TypeDefBody::Record(fields) => Ok(fields
                    .iter()
                    .map(|(_, fty)| fty.subst(&sub, &sizes))
                    .collect()),
                TypeDefBody::Variants(_) => Err(format!(
                    "direct WASM expected record type, got enum `{name}`"
                )),
            }
        }
        other => Err(format!("direct WASM expected tuple/record, got `{other}`")),
    }
}

pub(super) fn resolve_variant_fields(
    ty: &Ty,
    types: &BTreeMap<String, TypeDef>,
) -> Result<Vec<Vec<Ty>>, String> {
    let Ty::Named(name, args) = ty else {
        return Err(format!("direct WASM expected enum type, got `{ty}`"));
    };
    let td = types
        .get(name)
        .ok_or_else(|| format!("direct WASM unknown enum `{name}`"))?;
    let sub: HashMap<String, Ty> = td
        .params
        .iter()
        .cloned()
        .zip(args.iter().cloned())
        .collect();
    let sizes: HashMap<String, Size> = HashMap::new();
    match &td.body {
        TypeDefBody::Variants(variants) => Ok(variants
            .iter()
            .map(|(_, fs)| fs.iter().map(|t| t.subst(&sub, &sizes)).collect())
            .collect()),
        TypeDefBody::Record(_) => Err(format!("direct WASM expected enum, got record `{name}`")),
    }
}

impl<'a> FnEmit<'a> {
    fn emit_store_slot(&mut self, wty: u8, off: u64) {
        match wty {
            I64 => {
                self.code.extend_from_slice(&[0x37, 0x03]);
                uleb(&mut self.code, off);
            }
            F64 => {
                self.code.extend_from_slice(&[0x39, 0x03]);
                uleb(&mut self.code, off);
            }
            F32 => {
                self.code.extend_from_slice(&[0x38, 0x02]);
                uleb(&mut self.code, off);
            }
            I32 => {
                self.code.extend_from_slice(&[0x36, 0x02]);
                uleb(&mut self.code, off);
            }
            _ => unreachable!(),
        }
    }

    fn emit_load_slot(&mut self, wty: u8, off: u64) {
        match wty {
            I64 => {
                self.code.extend_from_slice(&[0x29, 0x03]);
                uleb(&mut self.code, off);
            }
            F64 => {
                self.code.extend_from_slice(&[0x2b, 0x03]);
                uleb(&mut self.code, off);
            }
            F32 => {
                self.code.extend_from_slice(&[0x2a, 0x02]);
                uleb(&mut self.code, off);
            }
            I32 => {
                self.code.extend_from_slice(&[0x28, 0x02]);
                uleb(&mut self.code, off);
            }
            _ => unreachable!(),
        }
    }

    /// Emit `Op::Tuple(d, args)` or `Op::Record(d, args)`.
    pub(super) fn emit_tuple_or_record(&mut self, d: Reg, args: &[Reg]) -> Result<(), String> {
        if args.is_empty() {
            self.i32_const(0);
            self.local_set(self.reg_local[d as usize]);
            return Ok(());
        }
        let bytes = (args.len() as i32) * 8;
        self.i32_const(bytes);
        self.local_set(self.tmp_i32_b);
        self.emit_alloc()?;
        let dst_loc = self.reg_local[d as usize];
        self.local_get(self.tmp_i32_a);
        self.local_set(dst_loc);
        for (i, &arg) in args.iter().enumerate() {
            let off = (i as u64) * 8;
            let wty = wasm_ty_in(&self.f.regs[arg as usize], self.types, &mut Vec::new())?;
            self.local_get(dst_loc);
            self.local_get(self.reg_local[arg as usize]);
            self.emit_store_slot(wty, off);
        }
        Ok(())
    }

    /// Emit `Op::Get(d, a, idx)` on a tuple or record.
    pub(super) fn emit_get(&mut self, d: Reg, a: Reg, idx: u32) -> Result<(), String> {
        let off = u64::from(idx) * 8;
        let wty = wasm_ty_in(&self.f.regs[d as usize], self.types, &mut Vec::new())?;
        self.local_get(self.reg_local[a as usize]);
        self.emit_load_slot(wty, off);
        self.local_set(self.reg_local[d as usize]);
        Ok(())
    }

    /// A copy of the tuple or record in `a` for `d` alone.
    pub(super) fn emit_copy_fields(&mut self, d: Reg, a: Reg) -> Result<(), String> {
        self.emit_copy_with(d, a, None)
    }

    /// Emit `Op::SetField(d, a, idx, val)` — functional copy-and-update on tuple or record.
    pub(super) fn emit_set_field(
        &mut self,
        d: Reg,
        a: Reg,
        idx: u32,
        val: Reg,
    ) -> Result<(), String> {
        let fields = resolve_record_fields(&self.f.regs[a as usize], self.types)?;
        if fields.is_empty() {
            self.i32_const(0);
            self.local_set(self.reg_local[d as usize]);
            return Ok(());
        }
        // Fast path: uniquely-owned local tuple/record mutates slot `idx` in place (0 bytes allocated).
        if d == a && !self.shared.held.contains(&a) {
            let off = u64::from(idx) * 8;
            let wty = wasm_ty_in(&fields[idx as usize], self.types, &mut Vec::new())?;
            self.local_get(self.reg_local[a as usize]);
            self.local_get(self.reg_local[val as usize]);
            self.emit_store_slot(wty, off);
            return Ok(());
        }
        self.emit_copy_with(d, a, Some((idx, val)))
    }

    /// A copy of the tuple or record in `a`, with one field replaced.
    fn emit_copy_with(&mut self, d: Reg, a: Reg, new: Option<(u32, Reg)>) -> Result<(), String> {
        let fields = resolve_record_fields(&self.f.regs[a as usize], self.types)?;
        let bytes = (fields.len() as i32) * 8;
        self.i32_const(bytes);
        self.local_set(self.tmp_i32_b);
        self.emit_alloc()?;
        // Copy via tmp_i32_a first in case `d` aliases `a`.
        let src_loc = self.reg_local[a as usize];
        for (j, fty) in fields.iter().enumerate() {
            let off = (j as u64) * 8;
            let wty = wasm_ty_in(fty, self.types, &mut Vec::new())?;
            self.local_get(self.tmp_i32_a);
            match new {
                Some((idx, val)) if idx == j as u32 => {
                    self.local_get(self.reg_local[val as usize]);
                }
                _ => {
                    self.local_get(src_loc);
                    self.emit_load_slot(wty, off);
                }
            }
            self.emit_store_slot(wty, off);
        }
        self.local_get(self.tmp_i32_a);
        self.local_set(self.reg_local[d as usize]);
        Ok(())
    }

    /// Emit `Op::Variant(d, variant_idx, args)`.
    pub(super) fn emit_variant(
        &mut self,
        d: Reg,
        variant_idx: u32,
        args: &[Reg],
    ) -> Result<(), String> {
        let bytes = ((1 + args.len()) as i32) * 8;
        self.i32_const(bytes);
        self.local_set(self.tmp_i32_b);
        self.emit_alloc()?;
        let dst_loc = self.reg_local[d as usize];
        self.local_get(self.tmp_i32_a);
        self.local_set(dst_loc);
        // Tag at offset 0
        self.local_get(dst_loc);
        self.i64_const(i64::from(variant_idx));
        self.emit_store_slot(I64, 0);
        // Payload fields at offsets 8, 16, ...
        for (i, &arg) in args.iter().enumerate() {
            let off = ((1 + i) as u64) * 8;
            let wty = wasm_ty_in(&self.f.regs[arg as usize], self.types, &mut Vec::new())?;
            self.local_get(dst_loc);
            self.local_get(self.reg_local[arg as usize]);
            self.emit_store_slot(wty, off);
        }
        Ok(())
    }

    /// Emit `Op::IsVariant(d, a, variant_idx)`.
    pub(super) fn emit_is_variant(&mut self, d: Reg, a: Reg, variant_idx: u32) {
        self.local_get(self.reg_local[a as usize]);
        self.emit_load_slot(I64, 0);
        self.i64_const(i64::from(variant_idx));
        self.code.push(0x51); // i64.eq
        self.local_set(self.reg_local[d as usize]);
    }

    /// Emit `Op::Payload(d, a, _variant_idx, field_idx)`.
    pub(super) fn emit_payload(&mut self, d: Reg, a: Reg, field_idx: u32) -> Result<(), String> {
        let off = (1 + u64::from(field_idx)) * 8;
        let wty = wasm_ty_in(&self.f.regs[d as usize], self.types, &mut Vec::new())?;
        self.local_get(self.reg_local[a as usize]);
        self.emit_load_slot(wty, off);
        self.local_set(self.reg_local[d as usize]);
        Ok(())
    }

    fn emit_scalar_slot_eq(&mut self, la: u32, lb: u32, fty: &Ty, off: u64) -> Result<(), String> {
        match fty {
            Ty::Int | Ty::Nat | Ty::Fin(_) => {
                self.local_get(la);
                self.emit_load_slot(I64, off);
                self.local_get(lb);
                self.emit_load_slot(I64, off);
                self.code.push(0x51); // i64.eq
                Ok(())
            }
            Ty::F64 => {
                self.local_get(la);
                self.emit_load_slot(F64, off);
                self.local_get(lb);
                self.emit_load_slot(F64, off);
                self.code.push(0x61); // f64.eq
                Ok(())
            }
            Ty::F32 => {
                self.local_get(la);
                self.emit_load_slot(F32, off);
                self.local_get(lb);
                self.emit_load_slot(F32, off);
                self.code.push(0x5b); // f32.eq
                Ok(())
            }
            Ty::Bool => {
                self.local_get(la);
                self.emit_load_slot(I32, off);
                self.local_get(lb);
                self.emit_load_slot(I32, off);
                self.code.push(0x46); // i32.eq
                Ok(())
            }
            Ty::Tuple(_) | Ty::Named(_, _) if la != self.tmp_i32_a && lb != self.tmp_i32_b => {
                // Load nested tuple/record/enum pointers into tmp_i32_a & tmp_i32_b and compare fields
                self.local_get(la);
                self.emit_load_slot(I32, off);
                self.local_set(self.tmp_i32_a);
                self.local_get(lb);
                self.emit_load_slot(I32, off);
                self.local_set(self.tmp_i32_b);
                self.emit_nested_adt_eq_push(self.tmp_i32_a, self.tmp_i32_b, fty)
            }
            other => Err(format!(
                "direct WASM structural equality does not yet support nested `{other}` fields"
            )),
        }
    }

    /// Push an i32 (0/1) comparing two nested tuple/record/enum pointers onto the WASM stack.
    fn emit_nested_adt_eq_push(&mut self, la: u32, lb: u32, ty: &Ty) -> Result<(), String> {
        match ty {
            Ty::Tuple(ts) if ts.is_empty() => {
                self.i32_const(1);
                Ok(())
            }
            Ty::Tuple(ts) => {
                self.i32_const(1);
                for (i, fty) in ts.iter().enumerate() {
                    self.emit_scalar_slot_eq(la, lb, fty, (i as u64) * 8)?;
                    self.code.push(0x71); // i32.and
                }
                Ok(())
            }
            Ty::Named(name, _) => {
                let is_record = matches!(
                    self.types.get(name).map(|td| &td.body),
                    Some(TypeDefBody::Record(_))
                );
                if is_record {
                    let fields = resolve_record_fields(ty, self.types)?;
                    self.i32_const(1);
                    for (i, fty) in fields.iter().enumerate() {
                        self.emit_scalar_slot_eq(la, lb, fty, (i as u64) * 8)?;
                        self.code.push(0x71); // i32.and
                    }
                    Ok(())
                } else {
                    let variants = resolve_variant_fields(ty, self.types)?;
                    self.local_get(la);
                    self.emit_load_slot(I64, 0);
                    self.local_get(lb);
                    self.emit_load_slot(I64, 0);
                    self.code.push(0x51); // i64.eq (tags equal)
                                          // Only then do both have the same fields to read.
                    self.code.extend_from_slice(&[0x04, I32]); // if (result i32)
                    self.i32_const(1);
                    for (v_idx, fs) in variants.iter().enumerate() {
                        if fs.is_empty() {
                            continue;
                        }
                        // If tag == v_idx, AND all payload fields
                        self.local_get(la);
                        self.emit_load_slot(I64, 0);
                        self.i64_const(v_idx as i64);
                        self.code.push(0x51);
                        self.code.extend_from_slice(&[0x04, I32]); // if (result i32)
                        self.i32_const(1);
                        for (k, fty) in fs.iter().enumerate() {
                            self.emit_scalar_slot_eq(la, lb, fty, ((1 + k) as u64) * 8)?;
                            self.code.push(0x71);
                        }
                        self.code.push(0x05); // else
                        self.i32_const(1);
                        self.code.push(0x0b); // end
                        self.code.push(0x71); // i32.and
                    }
                    self.code.push(0x05); // else
                    self.i32_const(0);
                    self.code.push(0x0b); // end
                    Ok(())
                }
            }
            other => Err(format!(
                "direct WASM unsupported nested equality on `{other}`"
            )),
        }
    }

    /// Emit structural `==` / `!=` on tuples, records, and enums with scalar fields.
    pub(super) fn emit_adt_eq(
        &mut self,
        d: Reg,
        la: u32,
        lb: u32,
        ty: &Ty,
        neg: bool,
    ) -> Result<(), String> {
        let dst = self.reg_local[d as usize];
        match ty {
            Ty::Tuple(ts) if ts.is_empty() => {
                self.i32_const(if neg { 0 } else { 1 });
                self.local_set(dst);
                return Ok(());
            }
            Ty::Tuple(ts) => {
                self.i32_const(1);
                self.local_set(dst);
                for (i, fty) in ts.iter().enumerate() {
                    self.local_get(dst);
                    self.emit_scalar_slot_eq(la, lb, fty, (i as u64) * 8)?;
                    self.code.push(0x71); // i32.and
                    self.local_set(dst);
                }
            }
            Ty::Named(name, _) => {
                let is_record = matches!(
                    self.types.get(name).map(|td| &td.body),
                    Some(TypeDefBody::Record(_))
                );
                if is_record {
                    let fields = resolve_record_fields(ty, self.types)?;
                    self.i32_const(1);
                    self.local_set(dst);
                    for (i, fty) in fields.iter().enumerate() {
                        self.local_get(dst);
                        self.emit_scalar_slot_eq(la, lb, fty, (i as u64) * 8)?;
                        self.code.push(0x71); // i32.and
                        self.local_set(dst);
                    }
                } else {
                    let variants = resolve_variant_fields(ty, self.types)?;
                    // Compare tags at offset 0
                    self.local_get(la);
                    self.emit_load_slot(I64, 0);
                    self.local_get(lb);
                    self.emit_load_slot(I64, 0);
                    self.code.push(0x51); // i64.eq
                    self.local_set(dst);
                    // If tags match, compare payload fields of the active variant
                    let has_payloads = variants.iter().any(|fs| !fs.is_empty());
                    if has_payloads {
                        self.local_get(dst);
                        self.code.extend_from_slice(&[0x04, 0x40]); // if (void)
                        for (v_idx, fs) in variants.iter().enumerate() {
                            if fs.is_empty() {
                                continue;
                            }
                            self.local_get(la);
                            self.emit_load_slot(I64, 0);
                            self.i64_const(v_idx as i64);
                            self.code.push(0x51); // i64.eq
                            self.code.extend_from_slice(&[0x04, 0x40]); // if (void)
                            for (k, fty) in fs.iter().enumerate() {
                                self.local_get(dst);
                                self.emit_scalar_slot_eq(la, lb, fty, ((1 + k) as u64) * 8)?;
                                self.code.push(0x71); // i32.and
                                self.local_set(dst);
                            }
                            self.code.push(0x0b); // end if variant
                        }
                        self.code.push(0x0b); // end if tags match
                    }
                }
            }
            other => return Err(format!("direct WASM unsupported equality on `{other}`")),
        }
        if neg {
            self.local_get(dst);
            self.code.push(0x45); // i32.eqz
            self.local_set(dst);
        }
        Ok(())
    }
}
