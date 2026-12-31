//! CLI entrypoint for the deterministic compiler error oracle demo.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use error_oracle_demo::verify_sample_oracle;
use std::env;
use std::process::ExitCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    VerifyAll,
    Json,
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
        "--json" => Ok(Mode::Json),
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
            eprintln!("error-oracle-demo: {err}");
            eprintln!("usage: error-oracle-demo [--verify-all | --json | --help]");
            return ExitCode::from(2);
        }
    };

    match mode {
        Mode::Help => {
            println!("usage: error-oracle-demo [--verify-all | --json | --help]");
            ExitCode::SUCCESS
        }
        Mode::VerifyAll => match verify_sample_oracle() {
            Ok((report, json)) => {
                println!(
                    "error-oracle-demo: verify-all PASS (folds={}, samples={}, correct={}, accuracy={:.2}%, json_bytes={})",
                    report.folds,
                    report.total_samples,
                    report.correct,
                    report.accuracy * 100.0,
                    json.len()
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("error-oracle-demo: verify-all FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Mode::Json => match verify_sample_oracle() {
            Ok((_, json)) => {
                print!("{json}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("error-oracle-demo: json FAIL: {err}");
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
        assert_eq!(parse_args_from(["prog", "--json"]), Ok(Mode::Json));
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
