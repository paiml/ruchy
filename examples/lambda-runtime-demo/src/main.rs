//! CLI driver for the standalone AWS Lambda custom runtime demo (`#133`).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::process::ExitCode;

use lambda_runtime_demo::{run_demo_cycle, verify_all};

enum Mode {
    VerifyAll,
    Trace,
    Help,
}

fn parse_args<I>(mut args: I) -> Result<Mode, String>
where
    I: Iterator<Item = OsString>,
{
    let _program = args.next();
    let Some(first) = args.next() else {
        return Ok(Mode::VerifyAll);
    };
    if args.next().is_some() {
        return Err("expected at most one flag (--verify-all | --trace | --help)".into());
    }
    if first == OsStr::new("--verify-all") {
        Ok(Mode::VerifyAll)
    } else if first == OsStr::new("--trace") {
        Ok(Mode::Trace)
    } else if first == OsStr::new("--help") || first == OsStr::new("-h") {
        Ok(Mode::Help)
    } else {
        Err(format!("unknown flag: {}", first.to_string_lossy()))
    }
}

fn main() -> ExitCode {
    match parse_args(env::args_os()) {
        Ok(Mode::Help) => {
            println!("usage: lambda-runtime-demo [--verify-all | --trace | --help]");
            ExitCode::SUCCESS
        }
        Ok(Mode::VerifyAll) => match verify_all() {
            Ok(summary) => {
                println!(
                    "lambda-runtime-demo: PASS (checks={} requests={})",
                    summary.checks_passed, summary.requests_exchanged
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("lambda-runtime-demo: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Ok(Mode::Trace) => match run_demo_cycle() {
            Ok(report) => {
                println!(
                    "lambda-runtime-demo: TRACE (requests={})",
                    report.requests_exchanged
                );
                for line in &report.trace {
                    println!("{line}");
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("lambda-runtime-demo: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Err(err) => {
            eprintln!("lambda-runtime-demo: {err}");
            eprintln!("usage: lambda-runtime-demo [--verify-all | --trace | --help]");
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
            parse_args([os("bin"), os("--trace")].into_iter()),
            Ok(Mode::Trace)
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
        assert!(parse_args([os("bin"), os("--verify-all"), os("--trace")].into_iter()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_non_utf8_flag_without_panicking() {
        use std::os::unix::ffi::OsStringExt;
        let invalid = OsString::from_vec(vec![0xff, 0xfe]);
        assert!(parse_args([os("bin"), invalid].into_iter()).is_err());
    }
}
