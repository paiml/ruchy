#![forbid(unsafe_code)]
#![deny(missing_docs)]

//! Command-line runner for the five-target lowering parity scorecard.

use std::env;
use std::ffi::OsString;
use std::process::ExitCode;

use judge_ptx_parity::run_canonical_parity_suite;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CliAction {
    Help,
    VerifyAll { json: bool },
}

fn print_usage() {
    eprintln!("usage: judge-ptx-parity --verify-all [--json]");
}

fn set_flag_once(slot: &mut bool, name: &str) -> Result<(), String> {
    if *slot {
        return Err(format!("duplicate flag {name}"));
    }
    *slot = true;
    Ok(())
}

fn parse_args<I>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = String>,
{
    let mut verify_all = false;
    let mut emit_json = false;
    let mut show_help = false;

    for arg in args {
        match arg.as_str() {
            "--verify-all" => set_flag_once(&mut verify_all, "--verify-all")?,
            "--json" => set_flag_once(&mut emit_json, "--json")?,
            "--help" | "-h" => set_flag_once(&mut show_help, "--help")?,
            unknown => return Err(format!("unknown argument: {unknown}")),
        }
    }

    if show_help {
        if verify_all || emit_json {
            return Err("--help cannot be combined with other flags".to_owned());
        }
        return Ok(CliAction::Help);
    }

    if !verify_all {
        return Err("missing required flag --verify-all".to_owned());
    }

    Ok(CliAction::VerifyAll { json: emit_json })
}

fn run_verify(emit_json: bool) -> ExitCode {
    let scorecard = match run_canonical_parity_suite() {
        Ok(sc) => sc,
        Err(err) => {
            eprintln!("judge-ptx-parity: verification failed: {err}");
            return ExitCode::from(1);
        }
    };

    if emit_json {
        match scorecard.render_json() {
            Ok(json) => println!("{json}"),
            Err(err) => {
                eprintln!("judge-ptx-parity: JSON rendering failed: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        println!(
            "judge-ptx-parity: PASS ({} records verified across 6 kernels x 5 targets)",
            scorecard.records().len()
        );
    }

    ExitCode::SUCCESS
}

fn parse_args_os<I>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = OsString>,
{
    let mut utf8_args = Vec::new();
    for raw in args {
        let s = raw
            .into_string()
            .map_err(|_| "non-UTF-8 command-line argument".to_owned())?;
        utf8_args.push(s);
    }
    parse_args(utf8_args)
}

fn main() -> ExitCode {
    match parse_args_os(env::args_os().skip(1)) {
        Ok(CliAction::Help) => {
            print_usage();
            ExitCode::SUCCESS
        }
        Ok(CliAction::VerifyAll { json }) => run_verify(json),
        Err(msg) => {
            eprintln!("judge-ptx-parity: {msg}");
            print_usage();
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn parses_verify_all_and_json_flags() {
        assert_eq!(
            parse_args(to_strings(&["--verify-all"])),
            Ok(CliAction::VerifyAll { json: false })
        );
        assert_eq!(
            parse_args(to_strings(&["--verify-all", "--json"])),
            Ok(CliAction::VerifyAll { json: true })
        );
        assert_eq!(parse_args(to_strings(&["--help"])), Ok(CliAction::Help));
        assert_eq!(parse_args(to_strings(&["-h"])), Ok(CliAction::Help));
    }

    #[test]
    fn rejects_unknown_duplicate_conflicting_or_missing_flags() {
        assert!(parse_args(to_strings(&[])).is_err());
        assert!(parse_args(to_strings(&["--json"])).is_err());
        assert!(parse_args(to_strings(&["--bogus"])).is_err());
        assert!(parse_args(to_strings(&["--verify-all", "--verify-all"])).is_err());
        assert!(parse_args(to_strings(&["--verify-all", "--json", "--json"])).is_err());
        assert!(parse_args(to_strings(&["--help", "--bogus"])).is_err());
        assert!(parse_args(to_strings(&["--help", "--help"])).is_err());
        assert!(parse_args(to_strings(&["--help", "-h"])).is_err());
        assert!(parse_args(to_strings(&["--verify-all", "--help"])).is_err());
        assert!(parse_args(to_strings(&["--json", "-h"])).is_err());
    }
}
