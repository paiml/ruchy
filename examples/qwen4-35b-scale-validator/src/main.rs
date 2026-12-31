//! CLI driver for the standalone Qwen4-35B-A3B pre-registration and
//! resource-budget validator (Refs #773, #767).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::process::ExitCode;

use qwen4_35b_scale_validator::verify_all;

enum Mode {
    VerifyAll,
    PrintDigests,
    Help,
}

const USAGE: &str = "usage: qwen4-35b-scale-validator [--verify-all | --print-digests | --help]";

fn parse_args<I>(mut args: I) -> Result<Mode, String>
where
    I: Iterator<Item = OsString>,
{
    let _program = args.next();
    let Some(first) = args.next() else {
        return Ok(Mode::VerifyAll);
    };
    if args.next().is_some() {
        return Err("expected at most one flag (--verify-all | --print-digests | --help)".into());
    }
    if first == OsStr::new("--verify-all") {
        Ok(Mode::VerifyAll)
    } else if first == OsStr::new("--print-digests") {
        Ok(Mode::PrintDigests)
    } else if first == OsStr::new("--help") || first == OsStr::new("-h") {
        Ok(Mode::Help)
    } else {
        Err(format!("unknown flag: {first:?}"))
    }
}

fn main() -> ExitCode {
    match parse_args(env::args_os()) {
        Ok(Mode::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(Mode::VerifyAll) => match verify_all() {
            Ok(receipts) => {
                let max_bytes = receipts
                    .iter()
                    .map(|r| r.memory().total_bytes)
                    .max()
                    .unwrap_or(0);
                println!(
                    "qwen4-35b-scale-validator: PASS (scenarios={} max_accounted_bytes={})",
                    receipts.len(),
                    max_bytes
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("qwen4-35b-scale-validator: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Ok(Mode::PrintDigests) => match verify_all() {
            Ok(receipts) => {
                for r in receipts {
                    println!(
                        "{} total_bytes={} headroom_bytes={} active_bps={} sha256={}",
                        r.plan_id(),
                        r.memory().total_bytes,
                        r.memory_headroom_bytes(),
                        r.active_param_bps(),
                        r.sha256_hex()
                    );
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("qwen4-35b-scale-validator: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Err(err) => {
            eprintln!("qwen4-35b-scale-validator: {err}");
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(s: &str) -> OsString {
        OsString::from(s)
    }

    #[test]
    fn parses_default_and_known_flags() {
        assert!(matches!(
            parse_args([os("bin")].into_iter()),
            Ok(Mode::VerifyAll)
        ));
        assert!(matches!(
            parse_args([os("bin"), os("--verify-all")].into_iter()),
            Ok(Mode::VerifyAll)
        ));
        assert!(matches!(
            parse_args([os("bin"), os("--print-digests")].into_iter()),
            Ok(Mode::PrintDigests)
        ));
        assert!(matches!(
            parse_args([os("bin"), os("--help")].into_iter()),
            Ok(Mode::Help)
        ));
        assert!(matches!(
            parse_args([os("bin"), os("-h")].into_iter()),
            Ok(Mode::Help)
        ));
    }

    #[test]
    fn rejects_unknown_and_extra_flags() {
        assert!(parse_args([os("bin"), os("--bogus")].into_iter()).is_err());
        assert!(
            parse_args([os("bin"), os("--verify-all"), os("--print-digests")].into_iter()).is_err()
        );
    }
}
