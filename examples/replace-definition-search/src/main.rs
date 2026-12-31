//! CLI driver for definition-level algebraic rewrite search (`#745`).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::process::ExitCode;

use replace_definition_search::{
    select_winner, verify_all_definitions, CandidateMetrics, VerificationReport,
};

enum Mode {
    VerifyAll,
    Summary,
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
        return Err("expected at most one flag (--verify-all | --summary | --help)".into());
    }
    if first == OsStr::new("--verify-all") {
        Ok(Mode::VerifyAll)
    } else if first == OsStr::new("--summary") {
        Ok(Mode::Summary)
    } else if first == OsStr::new("--help") || first == OsStr::new("-h") {
        Ok(Mode::Help)
    } else {
        Err(format!("unknown flag: {}", first.to_string_lossy()))
    }
}

fn print_report(report: &VerificationReport) {
    for k in &report.kernels {
        println!(
            "kernel={} baseline={} alternative={} cases={} max_ulp={}",
            k.kernel, k.baseline_name, k.alternative_name, k.cases_checked, k.max_observed_ulp
        );
    }
}

fn main() -> ExitCode {
    match parse_args(env::args_os()) {
        Ok(Mode::Help) => {
            println!("usage: replace-definition-search [--verify-all | --summary | --help]");
            ExitCode::SUCCESS
        }
        Ok(Mode::VerifyAll) => match verify_all_definitions() {
            Ok(report) => {
                println!(
                    "replace-definition-search: PASS (kernels={} total_cases={})",
                    report.kernels.len(),
                    report.total_cases
                );
                print_report(&report);
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("replace-definition-search: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Ok(Mode::Summary) => match verify_all_definitions() {
            Ok(report) => {
                print_report(&report);
                let sample = [
                    CandidateMetrics {
                        name: "poly_eval_naive".into(),
                        median_ns: 145.0,
                        code_nodes: 18,
                        equivalent: true,
                    },
                    CandidateMetrics {
                        name: "poly_eval_horner".into(),
                        median_ns: 92.0,
                        code_nodes: 14,
                        equivalent: true,
                    },
                ];
                match select_winner(&sample, 0.05) {
                    Ok(winner) => {
                        println!(
                            "sample_winner={} median_ns={:.1} code_nodes={}",
                            winner.name, winner.median_ns, winner.code_nodes
                        );
                        ExitCode::SUCCESS
                    }
                    Err(err) => {
                        eprintln!("replace-definition-search: FAIL: {err}");
                        ExitCode::FAILURE
                    }
                }
            }
            Err(err) => {
                eprintln!("replace-definition-search: FAIL: {err}");
                ExitCode::FAILURE
            }
        },
        Err(err) => {
            eprintln!("replace-definition-search: {err}");
            eprintln!("usage: replace-definition-search [--verify-all | --summary | --help]");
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
            parse_args([os("bin"), os("--summary")].into_iter()),
            Ok(Mode::Summary)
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
        assert!(parse_args([os("bin"), os("--verify-all"), os("--summary")].into_iter()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_non_utf8_flag_without_panicking() {
        use std::os::unix::ffi::OsStringExt;
        let invalid = OsString::from_vec(vec![0xff, 0xfe]);
        assert!(parse_args([os("bin"), invalid].into_iter()).is_err());
    }
}
