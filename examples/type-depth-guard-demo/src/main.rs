//! CLI driver for the standalone bounded type-expression parser and structural guard demo.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::process::ExitCode;

use type_depth_guard_demo::verify_all;

enum Mode {
    VerifyAll,
    PrintDigests,
    Help,
}

const USAGE: &str = "usage: type-depth-guard-demo [--verify-all | --print-digests | --help]";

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
            Ok(digests) => {
                let total_bytes: usize = digests.iter().map(|d| d.receipt_bytes).sum();
                println!(
                    "type-depth-guard-demo: PASS (scenarios={} total_receipt_bytes={})",
                    digests.len(),
                    total_bytes
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("type-depth-guard-demo: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Ok(Mode::PrintDigests) => match verify_all() {
            Ok(digests) => {
                for d in digests {
                    println!(
                        "{} status={} receipt_bytes={} sha256={}",
                        d.scenario, d.status, d.receipt_bytes, d.sha256_hex
                    );
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("type-depth-guard-demo: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Err(err) => {
            eprintln!("type-depth-guard-demo: {err}");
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
        assert!(parse_args([os("bin"), os("")].into_iter()).is_err());
        assert!(
            parse_args([os("bin"), os("--verify-all"), os("--print-digests")].into_iter()).is_err()
        );
        assert!(parse_args([os("bin"), os("--help"), os("--extra")].into_iter()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_non_utf8_flag_without_panicking() {
        use std::os::unix::ffi::OsStringExt;
        let bad = OsString::from_vec(vec![b'-', b'-', 0xFF, 0xFE]);
        assert!(parse_args([os("bin"), bad].into_iter()).is_err());
    }
}
