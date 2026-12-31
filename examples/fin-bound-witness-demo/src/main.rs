//! CLI entrypoint for the deterministic `Fin n` bound witness checker demo (`#738`).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use fin_bound_witness_demo::{
    compute_golden_receipts, verify_all, SuiteSummary, VerificationReceipt,
};
use std::env;
use std::ffi::OsStr;
use std::io::{self, Write};
use std::process::ExitCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    VerifyAll,
    PrintDigests,
    Help,
}

fn parse_args_from<I, S>(args: I) -> Result<Mode, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut args = args.into_iter();
    let _program = args.next();
    let Some(first) = args.next() else {
        return Ok(Mode::VerifyAll);
    };
    if args.next().is_some() {
        return Err("expected at most one flag (--verify-all | --print-digests | --help)".into());
    }
    let Some(flag) = first.as_ref().to_str() else {
        return Err("non-UTF-8 command-line argument".to_owned());
    };
    match flag {
        "--verify-all" => Ok(Mode::VerifyAll),
        "--print-digests" => Ok(Mode::PrintDigests),
        "--help" | "-h" => Ok(Mode::Help),
        other => Err(format!("unknown flag: {other:?}")),
    }
}

fn finish_stdout(res: io::Result<()>, err_out: &mut impl Write) -> u8 {
    match res {
        Ok(()) => 0,
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => 0,
        Err(err) => {
            let _ = writeln!(err_out, "fin-bound-witness-demo: stdout error: {err}");
            1
        }
    }
}

fn write_verify_all<WOut: Write>(summary: &SuiteSummary, out: &mut WOut) -> io::Result<()> {
    writeln!(
        out,
        "fin-bound-witness-demo: PASS (scenarios={} refusals={})",
        summary.receipts.len(),
        summary.refusals_verified
    )?;
    for receipt in &summary.receipts {
        writeln!(out, "  {} sha256={}", receipt.fn_name, receipt.sha256)?;
    }
    Ok(())
}

fn write_print_digests<WOut: Write>(
    items: &[(String, VerificationReceipt)],
    out: &mut WOut,
) -> io::Result<()> {
    for (id, receipt) in items {
        writeln!(out, "{id} {} {}", receipt.sha256, receipt.canonical_json)?;
    }
    Ok(())
}

fn run_mode<WOut: Write, WErr: Write>(mode: Mode, out: &mut WOut, err_out: &mut WErr) -> u8 {
    match mode {
        Mode::Help => finish_stdout(
            writeln!(
                out,
                "usage: fin-bound-witness-demo [--verify-all | --print-digests | --help]"
            ),
            err_out,
        ),
        Mode::VerifyAll => match verify_all() {
            Ok(summary) => finish_stdout(write_verify_all(&summary, out), err_out),
            Err(err) => {
                let _ = writeln!(err_out, "fin-bound-witness-demo: FAIL: {err}");
                1
            }
        },
        Mode::PrintDigests => match compute_golden_receipts() {
            Ok(items) => finish_stdout(write_print_digests(&items, out), err_out),
            Err(err) => {
                let _ = writeln!(err_out, "fin-bound-witness-demo: FAIL: {err}");
                1
            }
        },
    }
}

fn main() -> ExitCode {
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    let mode = match parse_args_from(env::args_os()) {
        Ok(mode) => mode,
        Err(err) => {
            let _ = writeln!(stderr, "fin-bound-witness-demo: {err}");
            let _ = writeln!(
                stderr,
                "usage: fin-bound-witness-demo [--verify-all | --print-digests | --help]"
            );
            return ExitCode::from(2);
        }
    };

    ExitCode::from(run_mode(mode, &mut stdout, &mut stderr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_and_known_flags() {
        assert_eq!(parse_args_from(["bin"]), Ok(Mode::VerifyAll));
        assert_eq!(
            parse_args_from(["bin", "--verify-all"]),
            Ok(Mode::VerifyAll)
        );
        assert_eq!(
            parse_args_from(["bin", "--print-digests"]),
            Ok(Mode::PrintDigests)
        );
        assert_eq!(parse_args_from(["bin", "--help"]), Ok(Mode::Help));
        assert_eq!(parse_args_from(["bin", "-h"]), Ok(Mode::Help));
    }

    #[test]
    fn rejects_unknown_and_extra_flags() {
        assert!(parse_args_from(["bin", "--bogus"]).is_err());
        assert!(parse_args_from(["bin", "--verify-all", "--print-digests"]).is_err());
        let err = parse_args_from(["bin", "--bad\x1b[31m"]).unwrap_err();
        assert!(!err.contains('\x1b'));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_non_utf8_flag_without_panicking() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let bad = OsString::from_vec(vec![0xff, 0xfe]);
        assert!(parse_args_from([OsString::from("bin"), bad]).is_err());
    }

    struct FailingWriter {
        kind: io::ErrorKind,
    }

    impl Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(self.kind, "simulated write failure"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn handles_broken_pipe_without_panicking() {
        for mode in [Mode::Help, Mode::VerifyAll, Mode::PrintDigests] {
            let mut out = FailingWriter {
                kind: io::ErrorKind::BrokenPipe,
            };
            let mut err = Vec::new();
            assert_eq!(run_mode(mode, &mut out, &mut err), 0);
            assert!(err.is_empty());
        }
    }

    #[test]
    fn handles_other_stdout_io_errors_without_panicking() {
        let mut out = FailingWriter {
            kind: io::ErrorKind::PermissionDenied,
        };
        let mut err = Vec::new();
        assert_eq!(run_mode(Mode::Help, &mut out, &mut err), 1);
        let err_str = String::from_utf8(err).expect("stderr must be UTF-8");
        assert!(err_str.contains("stdout error"));
    }
}
