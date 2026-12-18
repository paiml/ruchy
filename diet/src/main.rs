//! The `ruchy` binary. All of it is `ruchy::cli::run_os`.

use std::process::ExitCode;

fn main() -> ExitCode {
    // Not locked: the program runs on a thread of its own and prints
    // from there.
    let (mut out, mut err) = (std::io::stdout(), std::io::stderr().lock());
    ExitCode::from(ruchy::cli::run_os(
        std::env::args_os().skip(1),
        &mut out,
        &mut err,
    ))
}
