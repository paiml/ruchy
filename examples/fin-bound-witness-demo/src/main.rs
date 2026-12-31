//! CLI entrypoint for the deterministic `Fin n` bound witness checker demo (`#738`).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use fin_bound_witness_demo::{compute_golden_receipts, verify_all};
use std::env;
use std::ffi::OsStr;
use std::process::ExitCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    VerifyAll,
    PrintDigests,
    Help,
}

fn parse_args_from<I, S>(args: I) -> Result<Mode, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut args = args.into_iter();
    let _program = args.next();
    let Some(first) = args.next() else {
        return Ok(Mode::VerifyAll);
    };
    if args.next().is_some() {
        return Err("expected at most one flag (--verify-all | --print-digests | --help)".into());
    }
    let Some(flag) = first.as_ref().to_str() else {
        return Err("non-UTF-8 command-line argument".to_owned());
    };
    match flag {
        "--verify-all" => Ok(Mode::VerifyAll),
        "--print-digests" => Ok(Mode::PrintDigests),
        "--help" | "-h" => Ok(Mode::Help),
        other => Err(format!("unknown flag: {other:?}")),
    }
}

fn main() -> ExitCode {
    let mode = match parse_args_from(env::args_os()) {
        Ok(mode) => mode,
        Err(err) => {
            eprintln!("fin-bound-witness-demo: {err}");
            eprintln!("usage: fin-bound-witness-demo [--verify-all | --print-digests | --help]");
            return ExitCode::from(2);
        }
    };

    match mode {
        Mode::Help => {
            println!("usage: fin-bound-witness-demo [--verify-all | --print-digests | --help]");
            ExitCode::SUCCESS
        }
        Mode::VerifyAll => match verify_all() {
            Ok(summary) => {
                println!(
                    "fin-bound-witness-demo: PASS (scenarios={} refusals={})",
                    summary.receipts.len(),
                    summary.refusals_verified
                );
                for receipt in &summary.receipts {
                    println!("  {} sha256={}", receipt.fn_name, receipt.sha256);
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("fin-bound-witness-demo: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Mode::PrintDigests => match compute_golden_receipts() {
            Ok(items) => {
                for (id, receipt) in items {
                    println!("{id} {} {}", receipt.sha256, receipt.canonical_json);
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("fin-bound-witness-demo: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_and_known_flags() {
        assert_eq!(parse_args_from(["bin"]), Ok(Mode::VerifyAll));
        assert_eq!(
            parse_args_from(["bin", "--verify-all"]),
            Ok(Mode::VerifyAll)
        );
        assert_eq!(
            parse_args_from(["bin", "--print-digests"]),
            Ok(Mode::PrintDigests)
        );
        assert_eq!(parse_args_from(["bin", "--help"]), Ok(Mode::Help));
        assert_eq!(parse_args_from(["bin", "-h"]), Ok(Mode::Help));
    }

    #[test]
    fn rejects_unknown_and_extra_flags() {
        assert!(parse_args_from(["bin", "--bogus"]).is_err());
        assert!(parse_args_from(["bin", "--verify-all", "--print-digests"]).is_err());
        let err = parse_args_from(["bin", "--bad\x1b[31m"]).unwrap_err();
        assert!(!err.contains('\x1b'));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_non_utf8_flag_without_panicking() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let bad = OsString::from_vec(vec![0xff, 0xfe]);
        assert!(parse_args_from([OsString::from("bin"), bad]).is_err());
    }
}
