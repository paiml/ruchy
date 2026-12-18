//! The `ruchy` binary. All of it is `ruchy::cli::run`.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    ExitCode::from(ruchy::cli::run(&args, &mut out, &mut err))
}
