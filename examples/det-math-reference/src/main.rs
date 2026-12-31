//! CLI driver for the frozen deterministic math reference suite.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::env;
use std::ffi::OsStr;
use std::process::ExitCode;

use det_math_reference::{compute_digests, verify_all, DigestReport};

enum Mode {
    VerifyAll,
    PrintDigests,
    Help,
}

fn parse_args<I>(mut args: I) -> Result<Mode, String>
where
    I: Iterator<Item = std::ffi::OsString>,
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
        Err(format!("unknown flag: {}", first.to_string_lossy()))
    }
}

fn print_digests(d: &DigestReport) {
    println!("exp=0x{:016x}", d.exp);
    println!("ln=0x{:016x}", d.ln);
    println!("sigmoid=0x{:016x}", d.sigmoid);
    println!("lerp=0x{:016x}", d.lerp);
    println!("smoothstep=0x{:016x}", d.smoothstep);
    println!("tanh=0x{:016x}", d.tanh);
    println!("combined=0x{:016x}", d.combined);
}

fn main() -> ExitCode {
    match parse_args(env::args_os()) {
        Ok(Mode::Help) => {
            println!("usage: det-math-reference [--verify-all | --print-digests | --help]");
            ExitCode::SUCCESS
        }
        Ok(Mode::PrintDigests) => {
            let d = compute_digests();
            print_digests(&d);
            ExitCode::SUCCESS
        }
        Ok(Mode::VerifyAll) => match verify_all() {
            Ok(summary) => {
                println!(
                    "det-math-reference: PASS (checks={} max_exp_ulp={} max_ln_ulp={})",
                    summary.checks_passed, summary.max_exp_ulp, summary.max_ln_ulp
                );
                print_digests(&summary.digests);
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("det-math-reference: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Err(err) => {
            eprintln!("det-math-reference: {err}");
            eprintln!("usage: det-math-reference [--verify-all | --print-digests | --help]");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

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

    #[cfg(unix)]
    #[test]
    fn rejects_non_utf8_flag_without_panicking() {
        use std::os::unix::ffi::OsStringExt;
        let invalid = OsString::from_vec(vec![0xff, 0xfe]);
        assert!(parse_args([os("bin"), invalid].into_iter()).is_err());
    }
}
