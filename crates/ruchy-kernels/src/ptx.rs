//! Deterministic `aprender-gpu` (`trueno_gpu::ptx`) PTX builder Rust emitter.
//!
//! Emits Rust source code as strings without adding any crate dependency to
//! `ruchy-kernels` or `ruchy`. Uses the exact `trueno_gpu::ptx` trait API
//! (`PtxArithmetic`, `PtxComparison`, `PtxControl`, `PtxKernel`, `PtxReg`,
//! `PtxType`) with:
//! - zero nested `&mut k` borrows,
//! - explicit loop-carried `mov_f32_reg` / `mov_u32_reg` register updates,
//! - non-contracting IEEE-754 `fma_f32` encodings for `FmaPolicy::Separate`
//!   (`fma(a, b, -0.0)` and `fma(acc, 1.0, prod)` so `ptxas` cannot fuse),
//! - overflow-safe `sub_u32_reg` loop bounds,
//! - full `lanes * unroll` -> `lanes` -> scalar tail schedule parity with
//!   [`crate::eval`] and [`crate::cpu`], and
//! - bounds checks writing `flag = 1` on fault.

use crate::spec::{FmaPolicy, KernelKind, KernelSpec, SpecError, SumOrder};
use std::fmt::Write as _;

/// Non-contracting IEEE-754 `f32` addition: `fma.rn.f32(lhs, 1.0, rhs)`.
fn emit_add_f32(out: &mut String, dst: &str, lhs: &str, rhs: &str) {
    let _ = writeln!(out, "        let {dst}_one = k.mov_f32_imm(1.0);");
    let _ = writeln!(
        out,
        "        let {dst} = k.fma_f32({lhs}, {dst}_one, {rhs});"
    );
}

/// Update loop-carried `acc` in place (`acc = step(acc, a, b, fma)`).
fn emit_step_into(out: &mut String, acc: &str, a: &str, b: &str, fma: FmaPolicy, tag: &str) {
    match fma {
        FmaPolicy::Fused => {
            let _ = writeln!(out, "        let {tag}_next = k.fma_f32({a}, {b}, {acc});");
            let _ = writeln!(out, "        k.mov_f32_reg({acc}, {tag}_next);");
        }
        FmaPolicy::Separate => {
            let _ = writeln!(out, "        let {tag}_nz = k.mov_f32_imm(-0.0);");
            let _ = writeln!(
                out,
                "        let {tag}_prod = k.fma_f32({a}, {b}, {tag}_nz);"
            );
            let _ = writeln!(out, "        let {tag}_one = k.mov_f32_imm(1.0);");
            let _ = writeln!(
                out,
                "        let {tag}_next = k.fma_f32({acc}, {tag}_one, {tag}_prod);"
            );
            let _ = writeln!(out, "        k.mov_f32_reg({acc}, {tag}_next);");
        }
    }
}

/// Compute one pairwise chunk element: `step(0.0, a, b, fma)`.
fn emit_chunk_elem(out: &mut String, dst: &str, a: &str, b: &str, fma: FmaPolicy) {
    match fma {
        FmaPolicy::Fused => {
            let _ = writeln!(out, "        let {dst}_z = k.mov_f32_imm(0.0);");
            let _ = writeln!(out, "        let {dst} = k.fma_f32({a}, {b}, {dst}_z);");
        }
        FmaPolicy::Separate => {
            let _ = writeln!(out, "        let {dst}_nz = k.mov_f32_imm(-0.0);");
            let _ = writeln!(out, "        let {dst}_p = k.fma_f32({a}, {b}, {dst}_nz);");
            let _ = writeln!(out, "        let {dst}_z = k.mov_f32_imm(0.0);");
            let _ = writeln!(out, "        let {dst}_one = k.mov_f32_imm(1.0);");
            let _ = writeln!(
                out,
                "        let {dst} = k.fma_f32({dst}_z, {dst}_one, {dst}_p);"
            );
        }
    }
}

fn emit_reduce(out: &mut String, prefix: &str, lanes: u32, order: SumOrder, tag: &str) -> String {
    match order {
        SumOrder::LaneBlocked => {
            let mut cur = format!("{prefix}_0");
            for lane in 1..lanes {
                let next = format!("{tag}_s{lane}");
                emit_add_f32(out, &next, &cur, &format!("{prefix}_{lane}"));
                cur = next;
            }
            cur
        }
        SumOrder::Tree | SumOrder::Pairwise => {
            let mut level: Vec<String> = (0..lanes).map(|l| format!("{prefix}_{l}")).collect();
            let mut round = 0u32;
            while level.len() > 1 {
                let mut next = Vec::with_capacity(level.len() / 2);
                for (pair_idx, pair) in level.as_chunks::<2>().0.iter().enumerate() {
                    let name = format!("{tag}_t{round}_{pair_idx}");
                    emit_add_f32(out, &name, &pair[0], &pair[1]);
                    next.push(name);
                }
                level = next;
                round += 1;
            }
            level.into_iter().next().expect("lanes >= 1")
        }
    }
}

fn emit_fault_epilogue(out: &mut String) {
    let _ = writeln!(out, "        k.label(\"done\");");
    let _ = writeln!(out, "        k.ret();");
    let _ = writeln!(out, "        k.label(\"fault\");");
    let _ = writeln!(out, "        let flag = k.load_param_u64(\"flag\");");
    let _ = writeln!(out, "        let one = k.mov_u32_imm(1);");
    let _ = writeln!(out, "        k.st_global_u32(flag, one);");
    let _ = writeln!(out, "        k.ret();");
    let _ = writeln!(out, "        }})");
}

fn emit_1d_load_pair(
    out: &mut String,
    a_ptr: &str,
    b_ptr: &str,
    idx: &str,
    elem: u32,
    tag: &str,
) -> (String, String) {
    let off = format!("{tag}_off");
    let elem_imm = format!("{tag}_imm");
    let byte = format!("{tag}_byte");
    let pa = format!("{tag}_pa");
    let pb = format!("{tag}_pb");
    let va = format!("{tag}_va");
    let vb = format!("{tag}_vb");
    if elem == 0 {
        let _ = writeln!(out, "        let {byte} = k.mul_wide_u32({idx}, 4);");
    } else {
        let _ = writeln!(out, "        let {elem_imm} = k.mov_u32_imm({elem});");
        let _ = writeln!(out, "        let {off} = k.add_u32_reg({idx}, {elem_imm});");
        let _ = writeln!(out, "        let {byte} = k.mul_wide_u32({off}, 4);");
    }
    let _ = writeln!(out, "        let {pa} = k.add_u64({a_ptr}, {byte});");
    let _ = writeln!(out, "        let {pb} = k.add_u64({b_ptr}, {byte});");
    let _ = writeln!(out, "        let {va} = k.ld_global_f32({pa});");
    let _ = writeln!(out, "        let {vb} = k.ld_global_f32({pb});");
    (va, vb)
}

fn emit_1d_chunk(
    out: &mut String,
    spec: &KernelSpec,
    a_ptr: &str,
    b_ptr: &str,
    idx: &str,
    base_elem: u32,
    tag: &str,
) {
    match spec.sum_order {
        SumOrder::LaneBlocked | SumOrder::Tree => {
            for lane in 0..spec.lanes {
                let step_tag = format!("{tag}_l{lane}");
                let (va, vb) =
                    emit_1d_load_pair(out, a_ptr, b_ptr, idx, base_elem + lane, &step_tag);
                emit_step_into(out, &format!("acc_{lane}"), &va, &vb, spec.fma, &step_tag);
            }
        }
        SumOrder::Pairwise => {
            for lane in 0..spec.lanes {
                let step_tag = format!("{tag}_l{lane}");
                let (va, vb) =
                    emit_1d_load_pair(out, a_ptr, b_ptr, idx, base_elem + lane, &step_tag);
                emit_chunk_elem(out, &format!("{tag}_c_{lane}"), &va, &vb, spec.fma);
            }
            let chunk_sum = emit_reduce(
                out,
                &format!("{tag}_c"),
                spec.lanes,
                SumOrder::Pairwise,
                &format!("{tag}_red"),
            );
            let sum_next = format!("{tag}_snext");
            emit_add_f32(out, &sum_next, "sum", &chunk_sum);
            let _ = writeln!(out, "        k.mov_f32_reg(sum, {sum_next});");
        }
    }
}

/// Emit the full `stride` -> `lanes` -> scalar tail reduction for 1D dot/row loops.
fn emit_1d_loops(out: &mut String, spec: &KernelSpec, a_ptr: &str, b_ptr: &str, len: &str) {
    let lanes = spec.lanes;
    let unroll = spec.unroll;
    let stride = lanes * unroll;

    match spec.sum_order {
        SumOrder::LaneBlocked | SumOrder::Tree => {
            for lane in 0..lanes {
                let _ = writeln!(out, "        let acc_{lane} = k.mov_f32_imm(0.0);");
            }
        }
        SumOrder::Pairwise => {
            let _ = writeln!(out, "        let sum = k.mov_f32_imm(0.0);");
        }
    }

    let _ = writeln!(out, "        let idx = k.mov_u32_imm(0);");
    let _ = writeln!(out, "        let stride_reg = k.mov_u32_imm({stride});");
    let _ = writeln!(out, "        let lanes_reg = k.mov_u32_imm({lanes});");
    let _ = writeln!(out, "        let one_u32 = k.mov_u32_imm(1);");

    // 1. Unrolled stride loop: while len - idx >= stride
    let _ = writeln!(out, "        k.label(\"main_loop\");");
    let _ = writeln!(out, "        let rem_main = k.sub_u32_reg({len}, idx);");
    let _ = writeln!(
        out,
        "        let done_main = k.setp_lt_u32(rem_main, stride_reg);"
    );
    let _ = writeln!(out, "        k.branch_if(done_main, \"lanes_loop\");");
    for u in 0..unroll {
        emit_1d_chunk(
            out,
            spec,
            a_ptr,
            b_ptr,
            "idx",
            u * lanes,
            &format!("m_u{u}"),
        );
    }
    let _ = writeln!(
        out,
        "        let idx_main = k.add_u32_reg(idx, stride_reg);"
    );
    let _ = writeln!(out, "        k.mov_u32_reg(idx, idx_main);");
    let _ = writeln!(out, "        k.branch(\"main_loop\");");

    // 2. Single-lanes remainder loop: while len - idx >= lanes
    let _ = writeln!(out, "        k.label(\"lanes_loop\");");
    let _ = writeln!(out, "        let rem_lanes = k.sub_u32_reg({len}, idx);");
    let _ = writeln!(
        out,
        "        let done_lanes = k.setp_lt_u32(rem_lanes, lanes_reg);"
    );
    let _ = writeln!(out, "        k.branch_if(done_lanes, \"reduce\");");
    emit_1d_chunk(out, spec, a_ptr, b_ptr, "idx", 0, "r_l");
    let _ = writeln!(
        out,
        "        let idx_lanes = k.add_u32_reg(idx, lanes_reg);"
    );
    let _ = writeln!(out, "        k.mov_u32_reg(idx, idx_lanes);");
    let _ = writeln!(out, "        k.branch(\"lanes_loop\");");

    // 3. Lane reduction (for LaneBlocked / Tree) into `sum`
    let _ = writeln!(out, "        k.label(\"reduce\");");
    if !matches!(spec.sum_order, SumOrder::Pairwise) {
        let reduced = emit_reduce(out, "acc", lanes, spec.sum_order, "red");
        let _ = writeln!(out, "        let sum = k.mov_f32_imm(0.0);");
        let _ = writeln!(out, "        k.mov_f32_reg(sum, {reduced});");
    }

    // 4. Scalar tail loop: while idx < len
    let _ = writeln!(out, "        k.label(\"scalar_tail\");");
    let _ = writeln!(out, "        let done_tail = k.setp_ge_u32(idx, {len});");
    let _ = writeln!(out, "        k.branch_if(done_tail, \"store\");");
    let (va_t, vb_t) = emit_1d_load_pair(out, a_ptr, b_ptr, "idx", 0, "tail");
    emit_step_into(out, "sum", &va_t, &vb_t, spec.fma, "tail");
    let _ = writeln!(out, "        let idx_t = k.add_u32_reg(idx, one_u32);");
    let _ = writeln!(out, "        k.mov_u32_reg(idx, idx_t);");
    let _ = writeln!(out, "        k.branch(\"scalar_tail\");");
}

/// Overflow-checked 32-bit unsigned multiplication matching `src/replace/ptx.rs`.
fn emit_checked_mul_u32(out: &mut String, lhs: &str, rhs: &str, tag: &str) -> String {
    let zero = format!("{tag}_z");
    let one = format!("{tag}_o");
    let none = format!("{tag}_none");
    let by = format!("{tag}_by");
    let all = format!("{tag}_all");
    let most = format!("{tag}_most");
    let ovf = format!("{tag}_ovf");
    let prod = format!("{tag}_prod");
    let _ = writeln!(out, "        let {zero} = k.mov_u32_imm(0);");
    let _ = writeln!(out, "        let {one} = k.mov_u32_imm(1);");
    let _ = writeln!(out, "        let {none} = k.setp_eq_u32({rhs}, {zero});");
    let _ = writeln!(out, "        let {by} = k.selp_u32({none}, {one}, {rhs});");
    let _ = writeln!(out, "        let {all} = k.mov_u32_imm({});", u32::MAX);
    let _ = writeln!(out, "        let {most} = k.div_u32_reg({all}, {by});");
    let _ = writeln!(out, "        let {ovf} = k.setp_gt_u32({lhs}, {most});");
    let _ = writeln!(out, "        k.branch_if({ovf}, \"fault\");");
    let _ = writeln!(out, "        let {prod} = k.mul_u32_reg({lhs}, {rhs});");
    prod
}

fn emit_dot_ptx(out: &mut String, spec: &KernelSpec) {
    let _ = writeln!(out, "        .param(PtxType::U64, \"a\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"a_len\")");
    let _ = writeln!(out, "        .param(PtxType::U64, \"b\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"b_len\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"n\")");
    let _ = writeln!(out, "        .param(PtxType::U64, \"out\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"out_len\")");
    let _ = writeln!(out, "        .param(PtxType::U64, \"flag\")");
    let _ = writeln!(out, "        .build(|k| {{");
    let _ = writeln!(out, "        let a_len = k.load_param_u32(\"a_len\");");
    let _ = writeln!(out, "        let b_len = k.load_param_u32(\"b_len\");");
    let _ = writeln!(out, "        let n = k.load_param_u32(\"n\");");
    let _ = writeln!(out, "        let bad_a = k.setp_gt_u32(n, a_len);");
    let _ = writeln!(out, "        k.branch_if(bad_a, \"fault\");");
    let _ = writeln!(out, "        let bad_b = k.setp_gt_u32(n, b_len);");
    let _ = writeln!(out, "        k.branch_if(bad_b, \"fault\");");
    let _ = writeln!(out, "        let tid = k.special_reg(PtxReg::TidX);");
    let _ = writeln!(out, "        let cta = k.special_reg(PtxReg::CtaIdX);");
    let _ = writeln!(out, "        let ntid = k.special_reg(PtxReg::NtidX);");
    let _ = writeln!(out, "        let gid = k.mad_lo_u32(cta, ntid, tid);");
    let _ = writeln!(out, "        let out_len = k.load_param_u32(\"out_len\");");
    let _ = writeln!(out, "        let oob = k.setp_ge_u32(gid, out_len);");
    let _ = writeln!(out, "        k.branch_if(oob, \"done\");");
    let _ = writeln!(out, "        let a_ptr = k.load_param_u64(\"a\");");
    let _ = writeln!(out, "        let b_ptr = k.load_param_u64(\"b\");");
    let _ = writeln!(out, "        let out_ptr = k.load_param_u64(\"out\");");
    emit_1d_loops(out, spec, "a_ptr", "b_ptr", "n");
    let _ = writeln!(out, "        k.label(\"store\");");
    let _ = writeln!(out, "        let out_byte = k.mul_wide_u32(gid, 4);");
    let _ = writeln!(out, "        let dst = k.add_u64(out_ptr, out_byte);");
    let _ = writeln!(out, "        k.st_global_f32(dst, sum);");
    emit_fault_epilogue(out);
}

fn emit_matvec_ptx(out: &mut String, spec: &KernelSpec) {
    let _ = writeln!(out, "        .param(PtxType::U64, \"a\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"a_len\")");
    let _ = writeln!(out, "        .param(PtxType::U64, \"x\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"x_len\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"rows\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"cols\")");
    let _ = writeln!(out, "        .param(PtxType::U64, \"out\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"out_len\")");
    let _ = writeln!(out, "        .param(PtxType::U64, \"flag\")");
    let _ = writeln!(out, "        .build(|k| {{");
    let _ = writeln!(out, "        let rows = k.load_param_u32(\"rows\");");
    let _ = writeln!(out, "        let cols = k.load_param_u32(\"cols\");");
    let _ = writeln!(out, "        let a_len = k.load_param_u32(\"a_len\");");
    let _ = writeln!(out, "        let x_len = k.load_param_u32(\"x_len\");");
    let _ = writeln!(out, "        let out_len = k.load_param_u32(\"out_len\");");
    let _ = writeln!(out, "        let bad_x = k.setp_gt_u32(cols, x_len);");
    let _ = writeln!(out, "        k.branch_if(bad_x, \"fault\");");
    let _ = writeln!(out, "        let bad_out = k.setp_gt_u32(rows, out_len);");
    let _ = writeln!(out, "        k.branch_if(bad_out, \"fault\");");
    let rc = emit_checked_mul_u32(out, "rows", "cols", "rc");
    let _ = writeln!(out, "        let bad_a = k.setp_gt_u32({rc}, a_len);");
    let _ = writeln!(out, "        k.branch_if(bad_a, \"fault\");");
    let _ = writeln!(out, "        let tid = k.special_reg(PtxReg::TidX);");
    let _ = writeln!(out, "        let cta = k.special_reg(PtxReg::CtaIdX);");
    let _ = writeln!(out, "        let ntid = k.special_reg(PtxReg::NtidX);");
    let _ = writeln!(out, "        let row = k.mad_lo_u32(cta, ntid, tid);");
    let _ = writeln!(out, "        let oob = k.setp_ge_u32(row, rows);");
    let _ = writeln!(out, "        k.branch_if(oob, \"done\");");
    let _ = writeln!(out, "        let row_start = k.mul_u32_reg(row, cols);");
    let _ = writeln!(out, "        let a_ptr = k.load_param_u64(\"a\");");
    let _ = writeln!(out, "        let x_ptr = k.load_param_u64(\"x\");");
    let _ = writeln!(out, "        let out_ptr = k.load_param_u64(\"out\");");
    let _ = writeln!(out, "        let row_bytes = k.mul_wide_u32(row_start, 4);");
    let _ = writeln!(out, "        let row_ptr = k.add_u64(a_ptr, row_bytes);");
    emit_1d_loops(out, spec, "row_ptr", "x_ptr", "cols");
    let _ = writeln!(out, "        k.label(\"store\");");
    let _ = writeln!(out, "        let out_byte = k.mul_wide_u32(row, 4);");
    let _ = writeln!(out, "        let dst = k.add_u64(out_ptr, out_byte);");
    let _ = writeln!(out, "        k.st_global_f32(dst, sum);");
    emit_fault_epilogue(out);
}

fn emit_mm_load_pair(out: &mut String, elem: u32, tag: &str) -> (String, String) {
    let ki = format!("{tag}_ki");
    let imm = format!("{tag}_imm");
    let a_idx = format!("{tag}_aidx");
    let b_idx = format!("{tag}_bidx");
    let ab = format!("{tag}_ab");
    let bb = format!("{tag}_bb");
    let pa = format!("{tag}_pa");
    let pb = format!("{tag}_pb");
    let va = format!("{tag}_va");
    let vb = format!("{tag}_vb");
    if elem == 0 {
        let _ = writeln!(out, "        let {a_idx} = k.mad_lo_u32(row, k_dim, p);");
        let _ = writeln!(out, "        let {b_idx} = k.mad_lo_u32(p, n, col);");
    } else {
        let _ = writeln!(out, "        let {imm} = k.mov_u32_imm({elem});");
        let _ = writeln!(out, "        let {ki} = k.add_u32_reg(p, {imm});");
        let _ = writeln!(out, "        let {a_idx} = k.mad_lo_u32(row, k_dim, {ki});");
        let _ = writeln!(out, "        let {b_idx} = k.mad_lo_u32({ki}, n, col);");
    }
    let _ = writeln!(out, "        let {ab} = k.mul_wide_u32({a_idx}, 4);");
    let _ = writeln!(out, "        let {bb} = k.mul_wide_u32({b_idx}, 4);");
    let _ = writeln!(out, "        let {pa} = k.add_u64(a_ptr, {ab});");
    let _ = writeln!(out, "        let {pb} = k.add_u64(b_ptr, {bb});");
    let _ = writeln!(out, "        let {va} = k.ld_global_f32({pa});");
    let _ = writeln!(out, "        let {vb} = k.ld_global_f32({pb});");
    (va, vb)
}

fn emit_mm_chunk(out: &mut String, spec: &KernelSpec, base_elem: u32, tag: &str) {
    match spec.sum_order {
        SumOrder::LaneBlocked | SumOrder::Tree => {
            for lane in 0..spec.lanes {
                let step_tag = format!("{tag}_l{lane}");
                let (va, vb) = emit_mm_load_pair(out, base_elem + lane, &step_tag);
                emit_step_into(out, &format!("acc_{lane}"), &va, &vb, spec.fma, &step_tag);
            }
        }
        SumOrder::Pairwise => {
            for lane in 0..spec.lanes {
                let step_tag = format!("{tag}_l{lane}");
                let (va, vb) = emit_mm_load_pair(out, base_elem + lane, &step_tag);
                emit_chunk_elem(out, &format!("{tag}_c_{lane}"), &va, &vb, spec.fma);
            }
            let chunk_sum = emit_reduce(
                out,
                &format!("{tag}_c"),
                spec.lanes,
                SumOrder::Pairwise,
                &format!("{tag}_red"),
            );
            let next = format!("{tag}_tnext");
            emit_add_f32(out, &next, "tile_sum", &chunk_sum);
            let _ = writeln!(out, "        k.mov_f32_reg(tile_sum, {next});");
        }
    }
}

fn emit_matmul_guards(out: &mut String, tile_m: u32, tile_n: u32) {
    let _ = writeln!(out, "        let ntid_y = k.special_reg(PtxReg::NtidY);");
    let _ = writeln!(out, "        let tm_reg = k.mov_u32_imm({tile_m});");
    let _ = writeln!(out, "        let bad_ny = k.setp_ne_u32(ntid_y, tm_reg);");
    let _ = writeln!(out, "        k.branch_if(bad_ny, \"fault\");");
    let _ = writeln!(out, "        let ntid_x = k.special_reg(PtxReg::NtidX);");
    let _ = writeln!(out, "        let tn_reg = k.mov_u32_imm({tile_n});");
    let _ = writeln!(out, "        let bad_nx = k.setp_ne_u32(ntid_x, tn_reg);");
    let _ = writeln!(out, "        k.branch_if(bad_nx, \"fault\");");
    let _ = writeln!(out, "        let m = k.load_param_u32(\"m\");");
    let _ = writeln!(out, "        let n = k.load_param_u32(\"n\");");
    let _ = writeln!(out, "        let k_dim = k.load_param_u32(\"k_dim\");");
    let _ = writeln!(out, "        let a_len = k.load_param_u32(\"a_len\");");
    let _ = writeln!(out, "        let b_len = k.load_param_u32(\"b_len\");");
    let _ = writeln!(out, "        let c_len = k.load_param_u32(\"c_len\");");
    let mk = emit_checked_mul_u32(out, "m", "k_dim", "mk");
    let _ = writeln!(out, "        let bad_a = k.setp_gt_u32({mk}, a_len);");
    let _ = writeln!(out, "        k.branch_if(bad_a, \"fault\");");
    let kn = emit_checked_mul_u32(out, "k_dim", "n", "kn");
    let _ = writeln!(out, "        let bad_b = k.setp_gt_u32({kn}, b_len);");
    let _ = writeln!(out, "        k.branch_if(bad_b, \"fault\");");
    let mn = emit_checked_mul_u32(out, "m", "n", "mn");
    let _ = writeln!(out, "        let bad_c = k.setp_gt_u32({mn}, c_len);");
    let _ = writeln!(out, "        k.branch_if(bad_c, \"fault\");");
    let _ = writeln!(out, "        let cta_y = k.special_reg(PtxReg::CtaIdY);");
    let _ = writeln!(out, "        let tid_y = k.special_reg(PtxReg::TidY);");
    let _ = writeln!(out, "        let row = k.mad_lo_u32(cta_y, tm_reg, tid_y);");
    let _ = writeln!(out, "        let cta_x = k.special_reg(PtxReg::CtaIdX);");
    let _ = writeln!(out, "        let tid_x = k.special_reg(PtxReg::TidX);");
    let _ = writeln!(out, "        let col = k.mad_lo_u32(cta_x, tn_reg, tid_x);");
    let _ = writeln!(out, "        let oob_r = k.setp_ge_u32(row, m);");
    let _ = writeln!(out, "        k.branch_if(oob_r, \"done\");");
    let _ = writeln!(out, "        let oob_c = k.setp_ge_u32(col, n);");
    let _ = writeln!(out, "        k.branch_if(oob_c, \"done\");");
}

fn emit_matmul_ptx(out: &mut String, spec: &KernelSpec, tile_m: u32, tile_n: u32, tile_k: u32) {
    let lanes = spec.lanes;
    let unroll = spec.unroll;
    let stride = lanes * unroll;

    let _ = writeln!(out, "        // tile: {tile_m}x{tile_n}x{tile_k}");
    let _ = writeln!(out, "        .param(PtxType::U64, \"a\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"a_len\")");
    let _ = writeln!(out, "        .param(PtxType::U64, \"b\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"b_len\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"m\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"n\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"k_dim\")");
    let _ = writeln!(out, "        .param(PtxType::U64, \"c\")");
    let _ = writeln!(out, "        .param(PtxType::U32, \"c_len\")");
    let _ = writeln!(out, "        .param(PtxType::U64, \"flag\")");
    let _ = writeln!(out, "        .build(|k| {{");
    emit_matmul_guards(out, tile_m, tile_n);
    let _ = writeln!(out, "        let a_ptr = k.load_param_u64(\"a\");");
    let _ = writeln!(out, "        let b_ptr = k.load_param_u64(\"b\");");
    let _ = writeln!(out, "        let c_ptr = k.load_param_u64(\"c\");");
    let _ = writeln!(out, "        let total = k.mov_f32_imm(0.0);");
    let _ = writeln!(out, "        let k0 = k.mov_u32_imm(0);");
    let _ = writeln!(out, "        let tk = k.mov_u32_imm({tile_k});");
    let _ = writeln!(out, "        let stride_reg = k.mov_u32_imm({stride});");
    let _ = writeln!(out, "        let lanes_reg = k.mov_u32_imm({lanes});");
    let _ = writeln!(out, "        let one_u32 = k.mov_u32_imm(1);");

    let _ = writeln!(out, "        k.label(\"k_tile_loop\");");
    let _ = writeln!(out, "        let done_k = k.setp_ge_u32(k0, k_dim);");
    let _ = writeln!(out, "        k.branch_if(done_k, \"store\");");
    // Overflow-safe k_end = min(k0 + tk, k_dim)
    let _ = writeln!(out, "        let rem_k = k.sub_u32_reg(k_dim, k0);");
    let _ = writeln!(out, "        let short_tile = k.setp_lt_u32(rem_k, tk);");
    let _ = writeln!(out, "        let k_end = k.mov_u32_imm(0);");
    let _ = writeln!(out, "        k.mov_u32_reg(k_end, k_dim);");
    let _ = writeln!(out, "        k.branch_if(short_tile, \"tile_ready\");");
    let _ = writeln!(out, "        let k0_plus_tk = k.add_u32_reg(k0, tk);");
    let _ = writeln!(out, "        k.mov_u32_reg(k_end, k0_plus_tk);");
    let _ = writeln!(out, "        k.label(\"tile_ready\");");

    match spec.sum_order {
        SumOrder::LaneBlocked | SumOrder::Tree => {
            for lane in 0..lanes {
                let _ = writeln!(out, "        let acc_{lane} = k.mov_f32_imm(0.0);");
            }
        }
        SumOrder::Pairwise => {
            let _ = writeln!(out, "        let tile_sum = k.mov_f32_imm(0.0);");
        }
    }

    let _ = writeln!(out, "        let p = k.mov_u32_imm(0);");
    let _ = writeln!(out, "        k.mov_u32_reg(p, k0);");

    // 1. Unrolled stride loop within tile
    let _ = writeln!(out, "        k.label(\"inner_stride\");");
    let _ = writeln!(out, "        let rem_s = k.sub_u32_reg(k_end, p);");
    let _ = writeln!(
        out,
        "        let done_s = k.setp_lt_u32(rem_s, stride_reg);"
    );
    let _ = writeln!(out, "        k.branch_if(done_s, \"inner_lanes\");");
    for u in 0..unroll {
        emit_mm_chunk(out, spec, u * lanes, &format!("ms_u{u}"));
    }
    let _ = writeln!(out, "        let p_s = k.add_u32_reg(p, stride_reg);");
    let _ = writeln!(out, "        k.mov_u32_reg(p, p_s);");
    let _ = writeln!(out, "        k.branch(\"inner_stride\");");

    // 2. Single-lanes remainder loop within tile
    let _ = writeln!(out, "        k.label(\"inner_lanes\");");
    let _ = writeln!(out, "        let rem_l = k.sub_u32_reg(k_end, p);");
    let _ = writeln!(out, "        let done_l = k.setp_lt_u32(rem_l, lanes_reg);");
    let _ = writeln!(out, "        k.branch_if(done_l, \"tile_reduce\");");
    emit_mm_chunk(out, spec, 0, "ml");
    let _ = writeln!(out, "        let p_l = k.add_u32_reg(p, lanes_reg);");
    let _ = writeln!(out, "        k.mov_u32_reg(p, p_l);");
    let _ = writeln!(out, "        k.branch(\"inner_lanes\");");

    // 3. Tile lane reduction
    let _ = writeln!(out, "        k.label(\"tile_reduce\");");
    if !matches!(spec.sum_order, SumOrder::Pairwise) {
        let reduced = emit_reduce(out, "acc", lanes, spec.sum_order, "tred");
        let _ = writeln!(out, "        let tile_sum = k.mov_f32_imm(0.0);");
        let _ = writeln!(out, "        k.mov_f32_reg(tile_sum, {reduced});");
    }

    // 4. Scalar tail loop within tile (handles k_dim % lanes != 0)
    let _ = writeln!(out, "        k.label(\"tile_tail\");");
    let _ = writeln!(out, "        let done_t = k.setp_ge_u32(p, k_end);");
    let _ = writeln!(out, "        k.branch_if(done_t, \"tile_accum\");");
    let (va_t, vb_t) = emit_mm_load_pair(out, 0, "mt");
    emit_step_into(out, "tile_sum", &va_t, &vb_t, spec.fma, "mt");
    let _ = writeln!(out, "        let p_t = k.add_u32_reg(p, one_u32);");
    let _ = writeln!(out, "        k.mov_u32_reg(p, p_t);");
    let _ = writeln!(out, "        k.branch(\"tile_tail\");");

    // 5. Accumulate tile_sum into total and advance k0 = k_end
    let _ = writeln!(out, "        k.label(\"tile_accum\");");
    emit_add_f32(out, "total_next", "total", "tile_sum");
    let _ = writeln!(out, "        k.mov_f32_reg(total, total_next);");
    let _ = writeln!(out, "        k.mov_u32_reg(k0, k_end);");
    let _ = writeln!(out, "        k.branch(\"k_tile_loop\");");

    let _ = writeln!(out, "        k.label(\"store\");");
    let _ = writeln!(out, "        let c_idx = k.mad_lo_u32(row, n, col);");
    let _ = writeln!(out, "        let c_byte = k.mul_wide_u32(c_idx, 4);");
    let _ = writeln!(out, "        let dst = k.add_u64(c_ptr, c_byte);");
    let _ = writeln!(out, "        k.st_global_f32(dst, total);");
    emit_fault_epilogue(out);
}

/// Emit deterministic Rust source targeting `trueno_gpu::ptx::PtxKernel`
/// (the PTX builder of `aprender-gpu`) for `spec`.
pub fn emit_ptx_builder_rust(spec: &KernelSpec) -> Result<String, SpecError> {
    spec.validate()?;
    let mut out = String::with_capacity(4096);
    let sig = spec.schedule_signature();

    let _ = writeln!(
        out,
        "// Generated by ruchy-kernels (target=ptx, schedule={sig})"
    );
    let _ = writeln!(
        out,
        "use trueno_gpu::ptx::{{PtxArithmetic, PtxComparison, PtxControl, PtxKernel, PtxReg, PtxType}};\n"
    );
    let _ = writeln!(out, "pub fn {}() -> PtxKernel {{", spec.name);
    let _ = writeln!(out, "    PtxKernel::new({:?})", spec.name);

    match spec.kind {
        KernelKind::DotF32 => emit_dot_ptx(&mut out, spec),
        KernelKind::MatVecF32 => emit_matvec_ptx(&mut out, spec),
        KernelKind::MatMulTileF32 {
            tile_m,
            tile_n,
            tile_k,
        } => emit_matmul_ptx(&mut out, spec, tile_m, tile_n, tile_k),
    }

    let _ = writeln!(out, "}}");
    Ok(out)
}
