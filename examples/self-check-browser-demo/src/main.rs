//! CLI driver for the deterministic self-check browser parity demo.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::process::ExitCode;

use self_check_browser_demo::verify_all;

enum Mode {
    VerifyAll,
    Html,
    Json,
    Help,
}

const USAGE: &str = "usage: self-check-browser-demo [--verify-all | --html | --json | --help]";

fn parse_args<I>(mut args: I) -> Result<Mode, String>
where
    I: Iterator<Item = OsString>,
{
    let _program = args.next();
    let Some(first) = args.next() else {
        return Ok(Mode::VerifyAll);
    };
    if args.next().is_some() {
        return Err("expected at most one flag (--verify-all | --html | --json | --help)".into());
    }
    if first == OsStr::new("--verify-all") {
        Ok(Mode::VerifyAll)
    } else if first == OsStr::new("--html") {
        Ok(Mode::Html)
    } else if first == OsStr::new("--json") {
        Ok(Mode::Json)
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
            Ok(report) => {
                let html = match report.render_html() {
                    Ok(h) => h,
                    Err(err) => {
                        eprintln!("self-check-browser-demo: FAIL (html): {err}");
                        return ExitCode::FAILURE;
                    }
                };
                let json = match report.render_json() {
                    Ok(j) => j,
                    Err(err) => {
                        eprintln!("self-check-browser-demo: FAIL (json): {err}");
                        return ExitCode::FAILURE;
                    }
                };
                println!(
                    "self-check-browser-demo: PASS (kernels={}/{} cases={}/{} max_ulp={} html_bytes={} json_bytes={})",
                    report.kernels_passed(),
                    report.kernels().len(),
                    report.total_cases_passed(),
                    report.total_cases(),
                    report.max_ulp(),
                    html.len(),
                    json.len()
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("self-check-browser-demo: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Ok(Mode::Html) => match verify_all().and_then(|r| r.render_html()) {
            Ok(out) => {
                print!("{out}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("self-check-browser-demo: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Ok(Mode::Json) => match verify_all().and_then(|r| r.render_json()) {
            Ok(out) => {
                print!("{out}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("self-check-browser-demo: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Err(err) => {
            eprintln!("self-check-browser-demo: {err}");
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
            parse_args([os("bin"), os("--html")].into_iter()),
            Ok(Mode::Html)
        ));
        assert!(matches!(
            parse_args([os("bin"), os("--json")].into_iter()),
            Ok(Mode::Json)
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
        assert!(parse_args([os("bin"), os("--html"), os("--json")].into_iter()).is_err());
        assert!(parse_args([os("bin"), os("--verify-all"), os("extra")].into_iter()).is_err());
    }
}
