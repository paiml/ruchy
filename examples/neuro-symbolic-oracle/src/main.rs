//! Command-line runner for the deterministic neuro-symbolic oracle reward bridge.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::env;
use std::process::ExitCode;

use neuro_symbolic_oracle::{golden_digests, verify_all};

fn print_usage() {
    println!("Usage: neuro-symbolic-oracle [--verify-all | --print-digests | --help]");
    println!("  --verify-all     Verify all frozen golden fixtures and SHA-256 receipts");
    println!("  --print-digests  Print golden fixture verdicts, basis-point rewards, and digests");
    println!("  --help, -h       Show this help message");
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.len() > 1 {
        eprintln!("neuro-symbolic-oracle: expected exactly one flag (--verify-all, --print-digests, or --help)");
        print_usage();
        return ExitCode::from(2);
    }

    match args[0].as_str() {
        "--help" | "-h" => {
            print_usage();
            ExitCode::SUCCESS
        }
        "--verify-all" => match verify_all() {
            Ok(digests) => {
                println!(
                    "neuro-symbolic-oracle: verified {} golden fixtures (all digests match)",
                    digests.len()
                );
                for item in digests {
                    println!(
                        "  {} verdict={} reward_bps={} sha256={}",
                        item.name,
                        item.verdict.as_str(),
                        item.final_reward_bps,
                        item.receipt_sha256
                    );
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("neuro-symbolic-oracle: verification failed: {err}");
                ExitCode::FAILURE
            }
        },
        "--print-digests" => match golden_digests() {
            Ok(digests) => {
                for item in digests {
                    println!(
                        "{} {} {} {}",
                        item.name,
                        item.verdict.as_str(),
                        item.final_reward_bps,
                        item.receipt_sha256
                    );
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("neuro-symbolic-oracle: digest computation failed: {err}");
                ExitCode::FAILURE
            }
        },
        other => {
            eprintln!("neuro-symbolic-oracle: unknown argument: {other}");
            print_usage();
            ExitCode::from(2)
        }
    }
}
