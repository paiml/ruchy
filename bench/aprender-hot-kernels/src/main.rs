//! CLI entrypoint for `aprender-hot-kernels`:
//! - `--verify-only` (default): runs whole-slice parity & error-immutability checks.
//! - `--bench`: verifies parity first, then runs counterbalanced AB/BA timing.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::env;
use std::ffi::OsString;
use std::hint::black_box;
use std::process::ExitCode;
use std::time::Instant;

use aprender_hot_kernels::reference::{Q4K_BLOCK_SIZE, Q4K_BYTES_PER_BLOCK};
use aprender_hot_kernels::{candidate, reference, verify_all_kernels, DeterministicRng};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    VerifyOnly,
    Bench,
    Help,
}

fn parse_args<I: IntoIterator<Item = OsString>>(args: I) -> Result<Mode, String> {
    let mut iter = args.into_iter();
    let _program = iter.next();
    match iter.next() {
        None => Ok(Mode::VerifyOnly),
        Some(raw_flag) => {
            if let Some(extra) = iter.next() {
                return Err(format!(
                    "unexpected extra argument: {}",
                    extra.to_string_lossy()
                ));
            }
            let flag = raw_flag
                .into_string()
                .map_err(|_| "argument is not valid UTF-8".to_owned())?;
            match flag.as_str() {
                "--verify-only" => Ok(Mode::VerifyOnly),
                "--bench" => Ok(Mode::Bench),
                "--help" | "-h" => Ok(Mode::Help),
                other => Err(format!("unknown argument: {other}")),
            }
        }
    }
}

fn print_usage() {
    println!("Usage: aprender-hot-kernels [--verify-only | --bench | --help]");
    println!("  --verify-only  Run whole-slice parity and error-immutability checks (default)");
    println!("  --bench        Verify parity, then run counterbalanced AB/BA timing");
    println!("  --help, -h     Show this message");
}

fn median_ns(samples: &mut [u128]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.sort_unstable();
    let mid = samples.len() / 2;
    if samples.len() % 2 == 1 {
        samples[mid] as f64
    } else {
        (samples[mid - 1] as f64 + samples[mid] as f64) * 0.5
    }
}

/// Counterbalanced AB/BA timing harness.
///
/// Runs warmup iterations, then alternates `(A then B)` and `(B then A)` pairs
/// across `pairs` rounds so thermal or scheduling drift cancels symmetrically.
fn bench_ab_ba<FA, FB>(
    name: &str,
    len_label: &str,
    iters: usize,
    pairs: usize,
    mut run_ref: FA,
    mut run_cand: FB,
) where
    FA: FnMut(),
    FB: FnMut(),
{
    for _ in 0..3 {
        run_ref();
        run_cand();
    }

    let mut ref_samples = Vec::with_capacity(pairs * 2);
    let mut cand_samples = Vec::with_capacity(pairs * 2);

    for _ in 0..pairs {
        // AB order
        let t0 = Instant::now();
        for _ in 0..iters {
            run_ref();
        }
        ref_samples.push(t0.elapsed().as_nanos());

        let t1 = Instant::now();
        for _ in 0..iters {
            run_cand();
        }
        cand_samples.push(t1.elapsed().as_nanos());

        // BA order
        let t2 = Instant::now();
        for _ in 0..iters {
            run_cand();
        }
        cand_samples.push(t2.elapsed().as_nanos());

        let t3 = Instant::now();
        for _ in 0..iters {
            run_ref();
        }
        ref_samples.push(t3.elapsed().as_nanos());
    }

    let ref_med = median_ns(&mut ref_samples) / (iters as f64);
    let cand_med = median_ns(&mut cand_samples) / (iters as f64);
    let speedup = if cand_med > 0.0 {
        ref_med / cand_med
    } else {
        1.0
    };
    println!(
        "{name:<10} {len_label:<8} ref={ref_med:>10.1} ns  cand={cand_med:>10.1} ns  speedup={speedup:>5.2}x"
    );
}

fn run_benchmarks() {
    let mut rng = DeterministicRng::new(0xBEEF_0774);
    println!("Counterbalanced AB/BA timing (median ns/call, speedup = ref/cand):");

    for &(len, iters) in &[(16usize, 2_000usize), (4096usize, 200usize)] {
        let label = format!("n={len}");
        let a = rng.vec_f32(len);
        let b = rng.vec_f32(len);
        let w = rng.vec_f32(len);
        let y_init = rng.vec_f32(len);
        let mut y_ref_buf = y_init.clone();
        let mut y_cand_buf = y_init.clone();
        let mut out_ref_buf = vec![0.0_f32; len];
        let mut out_cand_buf = vec![0.0_f32; len];

        bench_ab_ba(
            "dot",
            &label,
            iters,
            10,
            || {
                let _ = black_box(reference::dot(black_box(&a), black_box(&b)));
            },
            || {
                let _ = black_box(candidate::dot(black_box(&a), black_box(&b)));
            },
        );

        bench_ab_ba(
            "argmax",
            &label,
            iters,
            10,
            || {
                let _ = black_box(reference::argmax(black_box(&a)));
            },
            || {
                let _ = black_box(candidate::argmax(black_box(&a)));
            },
        );

        bench_ab_ba(
            "cosine",
            &label,
            iters,
            10,
            || {
                let _ = black_box(reference::cosine(black_box(&a), black_box(&b)));
            },
            || {
                let _ = black_box(candidate::cosine(black_box(&a), black_box(&b)));
            },
        );

        bench_ab_ba(
            "axpy",
            &label,
            iters,
            10,
            || {
                y_ref_buf.copy_from_slice(&y_init);
                let _ = black_box(reference::axpy(
                    black_box(1.5_f32),
                    black_box(&a),
                    black_box(&mut y_ref_buf),
                ));
            },
            || {
                y_cand_buf.copy_from_slice(&y_init);
                let _ = black_box(candidate::axpy(
                    black_box(1.5_f32),
                    black_box(&a),
                    black_box(&mut y_cand_buf),
                ));
            },
        );

        bench_ab_ba(
            "softmax",
            &label,
            iters.max(50),
            10,
            || {
                y_ref_buf.copy_from_slice(&a);
                let _ = black_box(reference::softmax(black_box(&mut y_ref_buf)));
            },
            || {
                y_cand_buf.copy_from_slice(&a);
                let _ = black_box(candidate::softmax(black_box(&mut y_cand_buf)));
            },
        );

        bench_ab_ba(
            "rmsnorm",
            &label,
            iters,
            10,
            || {
                let _ = black_box(reference::rmsnorm(
                    black_box(&a),
                    black_box(&w),
                    black_box(1e-5_f32),
                    black_box(&mut out_ref_buf),
                ));
            },
            || {
                let _ = black_box(candidate::rmsnorm(
                    black_box(&a),
                    black_box(&w),
                    black_box(1e-5_f32),
                    black_box(&mut out_cand_buf),
                ));
            },
        );
    }

    // q4k_dot uses 32-element blocks (1 block = 32, 128 blocks = 4096).
    for &(blocks, iters) in &[(1usize, 2_000usize), (128usize, 200usize)] {
        let len = blocks * Q4K_BLOCK_SIZE;
        let label = format!("n={len}");
        let x = rng.vec_f32(len);
        let scales = rng.vec_f32(blocks);
        let q4 = rng.vec_u8(blocks * Q4K_BYTES_PER_BLOCK);
        bench_ab_ba(
            "q4k_dot",
            &label,
            iters,
            10,
            || {
                let _ = black_box(reference::q4k_dot(
                    black_box(&q4),
                    black_box(&scales),
                    black_box(&x),
                ));
            },
            || {
                let _ = black_box(candidate::q4k_dot(
                    black_box(&q4),
                    black_box(&scales),
                    black_box(&x),
                ));
            },
        );
    }
}

fn main() -> ExitCode {
    let mode = match parse_args(env::args_os()) {
        Ok(m) => m,
        Err(msg) => {
            eprintln!("error: {msg}");
            eprintln!("run with --help for usage");
            return ExitCode::from(2);
        }
    };

    if mode == Mode::Help {
        print_usage();
        return ExitCode::SUCCESS;
    }

    match verify_all_kernels() {
        Ok(report) => {
            println!(
                "PASS: verified {} kernels ({} total cases)",
                report.results.len(),
                report.total_cases()
            );
            for r in &report.results {
                println!("  - {:<10} {} cases", r.kernel, r.cases_checked);
            }
        }
        Err(err) => {
            eprintln!("FAIL: {err}");
            return ExitCode::FAILURE;
        }
    }

    if mode == Mode::Bench {
        run_benchmarks();
    }

    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_arg_parser_is_strict() {
        assert_eq!(parse_args([OsString::from("bin")]), Ok(Mode::VerifyOnly));
        assert_eq!(
            parse_args([OsString::from("bin"), OsString::from("--verify-only")]),
            Ok(Mode::VerifyOnly)
        );
        assert_eq!(
            parse_args([OsString::from("bin"), OsString::from("--bench")]),
            Ok(Mode::Bench)
        );
        assert_eq!(
            parse_args([OsString::from("bin"), OsString::from("--help")]),
            Ok(Mode::Help)
        );
        assert!(parse_args([OsString::from("bin"), OsString::from("--bogus")]).is_err());
        assert!(parse_args([
            OsString::from("bin"),
            OsString::from("--verify-only"),
            OsString::from("--bench"),
        ])
        .is_err());
        assert_eq!(median_ns(&mut []), 0.0);
    }
}
