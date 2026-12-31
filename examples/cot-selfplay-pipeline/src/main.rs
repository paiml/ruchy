//! CLI entrypoint for the structured-CoT self-play pipeline.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use cot_selfplay_pipeline::{sample_dataset, verify_sample_pipeline};
use std::env;
use std::process::ExitCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    VerifyAll,
    EmitSample,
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
        "--emit-sample" => Ok(Mode::EmitSample),
        "--help" | "-h" => Ok(Mode::Help),
        other => Err(format!("unknown flag: {other}")),
    }
}

fn parse_args() -> Result<Mode, String> {
    parse_args_from(env::args_os())
}

fn main() -> ExitCode {
    let mode = match parse_args() {
        Ok(mode) => mode,
        Err(err) => {
            eprintln!("cot-selfplay-pipeline: {err}");
            eprintln!("usage: cot-selfplay-pipeline [--verify-all | --emit-sample | --help]");
            return ExitCode::from(2);
        }
    };

    match mode {
        Mode::Help => {
            println!("usage: cot-selfplay-pipeline [--verify-all | --emit-sample | --help]");
            ExitCode::SUCCESS
        }
        Mode::VerifyAll => match verify_sample_pipeline() {
            Ok(jsonl) => {
                let (train, sealed) = sample_dataset();
                let on_policy = train.iter().filter(|r| !r.hard_margin).count();
                let hard_margin = train.iter().filter(|r| r.hard_margin).count();
                println!(
                    "cot-selfplay-pipeline: verify-all PASS (records={}, on_policy={}, hard_margin={}, sealed={}, bytes={})",
                    train.len(),
                    on_policy,
                    hard_margin,
                    sealed.len(),
                    jsonl.len()
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("cot-selfplay-pipeline: verify-all FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Mode::EmitSample => match verify_sample_pipeline() {
            Ok(jsonl) => {
                print!("{jsonl}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("cot-selfplay-pipeline: emit-sample FAIL: {err}");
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
        assert_eq!(
            parse_args_from(["prog", "--emit-sample"]),
            Ok(Mode::EmitSample)
        );
        assert_eq!(parse_args_from(["prog", "--help"]), Ok(Mode::Help));
        assert_eq!(parse_args_from(["prog", "-h"]), Ok(Mode::Help));
        assert!(parse_args_from(["prog", "--unknown"]).is_err());
        assert!(parse_args_from(["prog", "--verify-all", "extra"]).is_err());
    }
}
