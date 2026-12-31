//! CLI driver for the deterministic sealed final evaluation scorecard engine.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::process::ExitCode;

use sealed_eval_scorecard::verify_all;

enum Mode {
    VerifyAll,
    Json,
    Markdown,
    Help,
}

const USAGE: &str = "usage: sealed-eval-scorecard [--verify-all | --json | --markdown | --help]";

fn parse_args<I>(mut args: I) -> Result<Mode, String>
where
    I: Iterator<Item = OsString>,
{
    let _program = args.next();
    let Some(first) = args.next() else {
        return Ok(Mode::VerifyAll);
    };
    if args.next().is_some() {
        return Err(
            "expected at most one flag (--verify-all | --json | --markdown | --help)".into(),
        );
    }
    if first == OsStr::new("--verify-all") {
        Ok(Mode::VerifyAll)
    } else if first == OsStr::new("--json") {
        Ok(Mode::Json)
    } else if first == OsStr::new("--markdown") {
        Ok(Mode::Markdown)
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
            Ok(card) => {
                println!(
                    "sealed-eval-scorecard: PASS (tasks={} trainable={} pass@1={:.4} faster_105={} faster_115={} geomean_all={:.6} mean8_gm={:.6} receipt={})",
                    card.total_tasks(),
                    card.trainable_tasks(),
                    card.pass_at_1(),
                    card.faster_105(),
                    card.faster_115(),
                    card.geomean_all(),
                    card.mean8_gm(),
                    card.receipt_sha256()
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("sealed-eval-scorecard: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Ok(Mode::Json) => match verify_all().and_then(|c| c.render_json()) {
            Ok(out) => {
                print!("{out}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("sealed-eval-scorecard: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Ok(Mode::Markdown) => match verify_all().and_then(|c| c.render_markdown()) {
            Ok(out) => {
                print!("{out}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("sealed-eval-scorecard: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Err(err) => {
            eprintln!("sealed-eval-scorecard: {err}");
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
            parse_args([os("bin"), os("--json")].into_iter()),
            Ok(Mode::Json)
        ));
        assert!(matches!(
            parse_args([os("bin"), os("--markdown")].into_iter()),
            Ok(Mode::Markdown)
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
        assert!(parse_args([os("bin"), os("--json"), os("--markdown")].into_iter()).is_err());
        assert!(parse_args([os("bin"), os("--verify-all"), os("extra")].into_iter()).is_err());
    }
}
