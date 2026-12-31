//! CLI entrypoint for the ruled `lang-next` compiler demo (`paiml/ruchy#224`).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use lang_next_compiler_demo::verify_all;
use std::env;
use std::process::ExitCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    VerifyAll,
    EmitRust,
    Help,
}

fn parse_args_from<I, S>(args: I) -> Result<Mode, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let mut args = args.into_iter();
    let _prog = args.next();
    let Some(first) = args.next() else {
        return Ok(Mode::VerifyAll);
    };
    if args.next().is_some() {
        return Err("unexpected extra argument".to_owned());
    }
    let Some(flag) = first.as_ref().to_str() else {
        return Err("non-UTF-8 command-line argument".to_owned());
    };
    match flag {
        "--verify-all" => Ok(Mode::VerifyAll),
        "--emit-rust" => Ok(Mode::EmitRust),
        "--help" | "-h" => Ok(Mode::Help),
        other => Err(format!("unknown flag: {other:?}")),
    }
}

fn parse_args() -> Result<Mode, String> {
    parse_args_from(env::args_os())
}

fn main() -> ExitCode {
    let mode = match parse_args() {
        Ok(mode) => mode,
        Err(err) => {
            eprintln!("lang-next-compiler-demo: {err}");
            eprintln!("usage: lang-next-compiler-demo [--verify-all | --emit-rust | --help]");
            return ExitCode::from(2);
        }
    };

    match mode {
        Mode::Help => {
            println!("usage: lang-next-compiler-demo [--verify-all | --emit-rust | --help]");
            ExitCode::SUCCESS
        }
        Mode::VerifyAll => match verify_all() {
            Ok(report) => {
                println!(
                    "lang-next-compiler-demo: verify-all PASS (intents={}, surfaces={}, refusals={})",
                    report.intents_verified, report.surfaces_per_intent, report.refusals_verified
                );
                for unit in &report.units {
                    println!(
                        "  {} [{}] sha256={}",
                        unit.ir.entry, unit.ir.contract_template, unit.sha256
                    );
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("lang-next-compiler-demo: verify-all FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Mode::EmitRust => match verify_all() {
            Ok(report) => {
                for (idx, unit) in report.units.iter().enumerate() {
                    if idx > 0 {
                        println!();
                    }
                    print!("{}", unit.rust_source);
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("lang-next-compiler-demo: emit-rust FAIL: {err}");
                ExitCode::FAILURE
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_args_accepts_known_modes_and_rejects_unknown() {
        assert_eq!(parse_args_from(["prog"]), Ok(Mode::VerifyAll));
        assert_eq!(
            parse_args_from(["prog", "--verify-all"]),
            Ok(Mode::VerifyAll)
        );
        assert_eq!(parse_args_from(["prog", "--emit-rust"]), Ok(Mode::EmitRust));
        assert_eq!(parse_args_from(["prog", "--help"]), Ok(Mode::Help));
        assert_eq!(parse_args_from(["prog", "-h"]), Ok(Mode::Help));
        assert!(parse_args_from(["prog", "--unknown"]).is_err());
        assert!(parse_args_from(["prog", "--verify-all", "extra"]).is_err());
        let err = parse_args_from(["prog", "--bad\x1b[31m"]).unwrap_err();
        assert!(!err.contains('\x1b'));
    }

    #[cfg(unix)]
    #[test]
    fn parse_args_rejects_non_utf8_argument() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let bad = OsString::from_vec(vec![0xFF, 0xFE]);
        let res = parse_args_from([OsString::from("prog"), bad]);
        assert!(res.is_err());
    }
}
