//! CLI driver for the deterministic R1-R13 diet-specification compliance ledger.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::process::ExitCode;

use diet_spec_ledger::{evaluate_golden_scenarios, verify_all};

enum Mode {
    VerifyAll,
    PrintDigests,
    Help,
}

const USAGE: &str = "usage: diet-spec-ledger [--verify-all | --print-digests | --help]";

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
            Ok(reports) => {
                for report in &reports {
                    let counts = report.ledger.counts();
                    println!(
                        "diet-spec-ledger: PASS scenario={} release={} verdict={} pass={} waived={} fail={} not_measured={} sha256={}",
                        report.name,
                        report.ledger.release_version(),
                        report.ledger.release_verdict(),
                        counts.pass,
                        counts.waived,
                        counts.fail,
                        counts.not_measured,
                        report.ledger.receipt_sha256()
                    );
                }
                println!(
                    "diet-spec-ledger: PASS ({} frozen scenarios verified)",
                    reports.len()
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("diet-spec-ledger: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Ok(Mode::PrintDigests) => match evaluate_golden_scenarios() {
            Ok(reports) => {
                for report in &reports {
                    println!(
                        "{} {} {}",
                        report.name,
                        report.ledger.release_verdict(),
                        report.ledger.receipt_sha256()
                    );
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("diet-spec-ledger: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Err(err) => {
            eprintln!("diet-spec-ledger: {err}");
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
        assert!(parse_args([os("bin"), os("--verify-all"), os("extra")].into_iter()).is_err());
    }
}
