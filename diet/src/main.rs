//! The `ruchy` binary. All of it is `ruchy::cli::run_os`.

use std::process::ExitCode;

fn main() -> ExitCode {
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    ExitCode::from(ruchy::cli::run_os(
        std::env::args_os().skip(1),
        &mut out,
        &mut err,
    ))
}
