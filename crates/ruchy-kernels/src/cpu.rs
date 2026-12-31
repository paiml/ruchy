//! Deterministic std-only `#![forbid(unsafe_code)]` CPU Rust kernel emitter.
//!
//! Generates explicit lane-blocked / tree / pairwise reduction loops for
//! Scalar (1), NEON (4), AVX2 (8), and AVX-512 (16) that match [`crate::eval`]
//! bit-for-bit.

use crate::spec::{CpuTarget, FmaPolicy, KernelKind, KernelSpec, SpecError, SumOrder};
use std::fmt::Write as _;

fn step_expr(acc: &str, a: &str, b: &str, fma: FmaPolicy) -> String {
    match fma {
        FmaPolicy::Fused => format!("{a}.mul_add({b}, {acc})"),
        FmaPolicy::Separate => format!("{acc} + ({a} * {b})"),
    }
}

fn tree_expr(arr: &str, lanes: u32) -> String {
    match lanes {
        1 => format!("{arr}[0]"),
        4 => format!("({arr}[0] + {arr}[1]) + ({arr}[2] + {arr}[3])"),
        8 => format!(
            "(({arr}[0] + {arr}[1]) + ({arr}[2] + {arr}[3])) + (({arr}[4] + {arr}[5]) + ({arr}[6] + {arr}[7]))"
        ),
        16 => format!(
            "((({arr}[0] + {arr}[1]) + ({arr}[2] + {arr}[3])) + (({arr}[4] + {arr}[5]) + ({arr}[6] + {arr}[7]))) + ((({arr}[8] + {arr}[9]) + ({arr}[10] + {arr}[11])) + (({arr}[12] + {arr}[13]) + ({arr}[14] + {arr}[15])))"
        ),
        _ => unreachable!("validated lanes"),
    }
}

fn emit_dot_blocked(out: &mut String, spec: &KernelSpec, a_expr: &str, b_expr: &str, indent: &str) {
    let lanes = spec.lanes;
    let unroll = spec.unroll;
    let stride = lanes * unroll;
    let _ = writeln!(out, "{indent}let mut acc = [0.0f32; {lanes}];");
    let _ = writeln!(out, "{indent}while i + {stride} <= n {{");
    for u in 0..unroll {
        let off = u * lanes;
        for lane in 0..lanes {
            let idx = off + lane;
            let rhs = step_expr(
                &format!("acc[{lane}]"),
                &format!("{a_expr}[i + {idx}]"),
                &format!("{b_expr}[i + {idx}]"),
                spec.fma,
            );
            let _ = writeln!(out, "{indent}    acc[{lane}] = {rhs};");
        }
    }
    let _ = writeln!(out, "{indent}    i += {stride};");
    let _ = writeln!(out, "{indent}}}");
    let _ = writeln!(out, "{indent}while i + {lanes} <= n {{");
    for lane in 0..lanes {
        let rhs = step_expr(
            &format!("acc[{lane}]"),
            &format!("{a_expr}[i + {lane}]"),
            &format!("{b_expr}[i + {lane}]"),
            spec.fma,
        );
        let _ = writeln!(out, "{indent}    acc[{lane}] = {rhs};");
    }
    let _ = writeln!(out, "{indent}    i += {lanes};");
    let _ = writeln!(out, "{indent}}}");
    match spec.sum_order {
        SumOrder::LaneBlocked => {
            let _ = writeln!(out, "{indent}let mut sum = acc[0];");
            for lane in 1..lanes {
                let _ = writeln!(out, "{indent}sum += acc[{lane}];");
            }
        }
        SumOrder::Tree => {
            let _ = writeln!(out, "{indent}let mut sum = {};", tree_expr("acc", lanes));
        }
        SumOrder::Pairwise => unreachable!(),
    }
}

fn emit_dot_pairwise(
    out: &mut String,
    spec: &KernelSpec,
    a_expr: &str,
    b_expr: &str,
    indent: &str,
) {
    let lanes = spec.lanes;
    let unroll = spec.unroll;
    let stride = lanes * unroll;
    let _ = writeln!(out, "{indent}let mut sum = 0.0f32;");
    let _ = writeln!(out, "{indent}while i + {stride} <= n {{");
    for u in 0..unroll {
        let off = u * lanes;
        let _ = writeln!(out, "{indent}    let mut chunk = [0.0f32; {lanes}];");
        for lane in 0..lanes {
            let idx = off + lane;
            let rhs = step_expr(
                "0.0f32",
                &format!("{a_expr}[i + {idx}]"),
                &format!("{b_expr}[i + {idx}]"),
                spec.fma,
            );
            let _ = writeln!(out, "{indent}    chunk[{lane}] = {rhs};");
        }
        let _ = writeln!(out, "{indent}    sum += {};", tree_expr("chunk", lanes));
    }
    let _ = writeln!(out, "{indent}    i += {stride};");
    let _ = writeln!(out, "{indent}}}");
    let _ = writeln!(out, "{indent}while i + {lanes} <= n {{");
    let _ = writeln!(out, "{indent}    let mut chunk = [0.0f32; {lanes}];");
    for lane in 0..lanes {
        let rhs = step_expr(
            "0.0f32",
            &format!("{a_expr}[i + {lane}]"),
            &format!("{b_expr}[i + {lane}]"),
            spec.fma,
        );
        let _ = writeln!(out, "{indent}    chunk[{lane}] = {rhs};");
    }
    let _ = writeln!(out, "{indent}    sum += {};", tree_expr("chunk", lanes));
    let _ = writeln!(out, "{indent}    i += {lanes};");
    let _ = writeln!(out, "{indent}}}");
}

fn emit_dot_body(out: &mut String, spec: &KernelSpec, a_expr: &str, b_expr: &str, indent: &str) {
    let _ = writeln!(out, "{indent}let n = {a_expr}.len();");
    let _ = writeln!(out, "{indent}let mut i = 0usize;");
    match spec.sum_order {
        SumOrder::LaneBlocked | SumOrder::Tree => {
            emit_dot_blocked(out, spec, a_expr, b_expr, indent);
        }
        SumOrder::Pairwise => emit_dot_pairwise(out, spec, a_expr, b_expr, indent),
    }
    let tail_rhs = step_expr(
        "sum",
        &format!("{a_expr}[i]"),
        &format!("{b_expr}[i]"),
        spec.fma,
    );
    let _ = writeln!(out, "{indent}while i < n {{");
    let _ = writeln!(out, "{indent}    sum = {tail_rhs};");
    let _ = writeln!(out, "{indent}    i += 1;");
    let _ = writeln!(out, "{indent}}}");
    let _ = writeln!(out, "{indent}sum");
}

fn emit_matmul_k_blocked(out: &mut String, spec: &KernelSpec) {
    let lanes = spec.lanes;
    let unroll = spec.unroll;
    let stride = lanes * unroll;
    let _ = writeln!(
        out,
        "                        let mut acc = [0.0f32; {lanes}];"
    );
    let _ = writeln!(
        out,
        "                        while k_end - p >= {stride} {{"
    );
    for u in 0..unroll {
        let off = u * lanes;
        for lane in 0..lanes {
            let idx = off + lane;
            let rhs = step_expr(
                &format!("acc[{lane}]"),
                &format!("a_row[p + {idx}]"),
                &format!("b[(p + {idx}) * n + col]"),
                spec.fma,
            );
            let _ = writeln!(out, "                            acc[{lane}] = {rhs};");
        }
    }
    let _ = writeln!(out, "                            p += {stride};");
    let _ = writeln!(out, "                        }}");
    let _ = writeln!(out, "                        while k_end - p >= {lanes} {{");
    for lane in 0..lanes {
        let rhs = step_expr(
            &format!("acc[{lane}]"),
            &format!("a_row[p + {lane}]"),
            &format!("b[(p + {lane}) * n + col]"),
            spec.fma,
        );
        let _ = writeln!(out, "                            acc[{lane}] = {rhs};");
    }
    let _ = writeln!(out, "                            p += {lanes};");
    let _ = writeln!(out, "                        }}");
    match spec.sum_order {
        SumOrder::LaneBlocked => {
            let _ = writeln!(out, "                        let mut tile_sum = acc[0];");
            for lane in 1..lanes {
                let _ = writeln!(out, "                        tile_sum += acc[{lane}];");
            }
        }
        SumOrder::Tree => {
            let _ = writeln!(
                out,
                "                        let mut tile_sum = {};",
                tree_expr("acc", lanes)
            );
        }
        SumOrder::Pairwise => unreachable!(),
    }
}

fn emit_matmul_k_pairwise(out: &mut String, spec: &KernelSpec) {
    let lanes = spec.lanes;
    let unroll = spec.unroll;
    let stride = lanes * unroll;
    let _ = writeln!(out, "                        let mut tile_sum = 0.0f32;");
    let _ = writeln!(
        out,
        "                        while k_end - p >= {stride} {{"
    );
    for u in 0..unroll {
        let off = u * lanes;
        let _ = writeln!(
            out,
            "                            let mut chunk = [0.0f32; {lanes}];"
        );
        for lane in 0..lanes {
            let idx = off + lane;
            let rhs = step_expr(
                "0.0f32",
                &format!("a_row[p + {idx}]"),
                &format!("b[(p + {idx}) * n + col]"),
                spec.fma,
            );
            let _ = writeln!(out, "                            chunk[{lane}] = {rhs};");
        }
        let _ = writeln!(
            out,
            "                            tile_sum += {};",
            tree_expr("chunk", lanes)
        );
    }
    let _ = writeln!(out, "                            p += {stride};");
    let _ = writeln!(out, "                        }}");
    let _ = writeln!(out, "                        while k_end - p >= {lanes} {{");
    let _ = writeln!(
        out,
        "                            let mut chunk = [0.0f32; {lanes}];"
    );
    for lane in 0..lanes {
        let rhs = step_expr(
            "0.0f32",
            &format!("a_row[p + {lane}]"),
            &format!("b[(p + {lane}) * n + col]"),
            spec.fma,
        );
        let _ = writeln!(out, "                            chunk[{lane}] = {rhs};");
    }
    let _ = writeln!(
        out,
        "                            tile_sum += {};",
        tree_expr("chunk", lanes)
    );
    let _ = writeln!(out, "                            p += {lanes};");
    let _ = writeln!(out, "                        }}");
}

fn emit_matmul_cpu(out: &mut String, spec: &KernelSpec, tile_m: u32, tile_n: u32, tile_k: u32) {
    let _ = writeln!(
        out,
        "pub fn {}(a: &[f32], b: &[f32], m: usize, n: usize, k: usize) -> Vec<f32> {{",
        spec.name
    );
    let _ = writeln!(
        out,
        "    assert_eq!(m.checked_mul(k), Some(a.len()), \"matmul A length mismatch\");"
    );
    let _ = writeln!(
        out,
        "    assert_eq!(k.checked_mul(n), Some(b.len()), \"matmul B length mismatch\");"
    );
    let _ = writeln!(
        out,
        "    let c_len = m.checked_mul(n).expect(\"matmul C length overflow\");"
    );
    let _ = writeln!(out, "    if m == 0 || n == 0 {{ return Vec::new(); }}");
    let _ = writeln!(out, "    let mut c = vec![0.0f32; c_len];");
    let _ = writeln!(out, "    let mut r0 = 0usize;");
    let _ = writeln!(out, "    while r0 < m {{");
    let _ = writeln!(
        out,
        "        let r_end = r0.saturating_add({tile_m}).min(m);"
    );
    let _ = writeln!(out, "        let mut c0 = 0usize;");
    let _ = writeln!(out, "        while c0 < n {{");
    let _ = writeln!(
        out,
        "            let c_end = c0.saturating_add({tile_n}).min(n);"
    );
    let _ = writeln!(out, "            for row in r0..r_end {{");
    let _ = writeln!(
        out,
        "                let a_row = &a[row * k..(row + 1) * k];"
    );
    let _ = writeln!(out, "                for col in c0..c_end {{");
    let _ = writeln!(out, "                    let mut total = 0.0f32;");
    let _ = writeln!(out, "                    let mut k0 = 0usize;");
    let _ = writeln!(out, "                    while k0 < k {{");
    let _ = writeln!(
        out,
        "                        let k_end = k0.saturating_add({tile_k}).min(k);"
    );
    let _ = writeln!(out, "                        let mut p = k0;");
    match spec.sum_order {
        SumOrder::LaneBlocked | SumOrder::Tree => emit_matmul_k_blocked(out, spec),
        SumOrder::Pairwise => emit_matmul_k_pairwise(out, spec),
    }
    let tail_rhs = step_expr("tile_sum", "a_row[p]", "b[p * n + col]", spec.fma);
    let _ = writeln!(out, "                        while p < k_end {{");
    let _ = writeln!(out, "                            tile_sum = {tail_rhs};");
    let _ = writeln!(out, "                            p += 1;");
    let _ = writeln!(out, "                        }}");
    let _ = writeln!(out, "                        total += tile_sum;");
    let _ = writeln!(out, "                        k0 = k_end;");
    let _ = writeln!(out, "                    }}");
    let _ = writeln!(out, "                    c[row * n + col] = total;");
    let _ = writeln!(out, "                }}");
    let _ = writeln!(out, "            }}");
    let _ = writeln!(out, "            c0 = c_end;");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        r0 = r_end;");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    c");
    let _ = writeln!(out, "}}");
}

/// Emit deterministic, std-only `#![forbid(unsafe_code)]` Rust source for `spec`
/// targeting `target`.
pub fn emit_cpu_rust(spec: &KernelSpec, target: CpuTarget) -> Result<String, SpecError> {
    spec.validate_for_cpu(target)?;
    let mut out = String::with_capacity(2048);
    let sig = spec.schedule_signature();
    let _ = writeln!(
        out,
        "// Generated by ruchy-kernels (target={}, schedule={sig})",
        target.name()
    );
    let _ = writeln!(out, "#![forbid(unsafe_code)]\n");

    match spec.kind {
        KernelKind::DotF32 => {
            let _ = writeln!(out, "pub fn {}(a: &[f32], b: &[f32]) -> f32 {{", spec.name);
            let _ = writeln!(
                out,
                "    assert_eq!(a.len(), b.len(), \"dot length mismatch\");"
            );
            emit_dot_body(&mut out, spec, "a", "b", "    ");
            let _ = writeln!(out, "}}");
        }
        KernelKind::MatVecF32 => {
            let _ = writeln!(
                out,
                "pub fn {}(a: &[f32], x: &[f32], rows: usize, cols: usize) -> Vec<f32> {{",
                spec.name
            );
            let _ = writeln!(
                out,
                "    assert_eq!(rows.checked_mul(cols), Some(a.len()), \"matvec A length mismatch\");"
            );
            let _ = writeln!(
                out,
                "    assert_eq!(x.len(), cols, \"matvec x length mismatch\");"
            );
            let _ = writeln!(out, "    let mut out = Vec::with_capacity(rows);");
            let _ = writeln!(out, "    for r in 0..rows {{");
            let _ = writeln!(out, "        let row = &a[r * cols..(r + 1) * cols];");
            let _ = writeln!(out, "        let val = {{");
            emit_dot_body(&mut out, spec, "row", "x", "            ");
            let _ = writeln!(out, "        }};");
            let _ = writeln!(out, "        out.push(val);");
            let _ = writeln!(out, "    }}");
            let _ = writeln!(out, "    out");
            let _ = writeln!(out, "}}");
        }
        KernelKind::MatMulTileF32 {
            tile_m,
            tile_n,
            tile_k,
        } => emit_matmul_cpu(&mut out, spec, tile_m, tile_n, tile_k),
    }

    Ok(out)
}
