//! The command line: `ruchy run`, `ruchy check` and `ruchy ir`.
//!
//! `run` takes the arguments and the two streams, so a test drives it
//! exactly as the binary does.

use crate::check::check;
use crate::ir::Module;
use crate::lower::lower;
use crate::parse::parse;
use crate::vm;
use std::io::Write;

/// The command worked.
pub const OK: u8 = 0;
/// The program has a compile-time error or no `main` to run, or its
/// file cannot be read.
pub const REJECTED: u8 = 1;
/// The command line is not one this binary knows.
pub const USAGE: u8 = 2;
/// The program ran and faulted.
pub const FAULTED: u8 = 3;

const HELP: &str = "\
usage: ruchy <command> <file>

  run <file>     run the program and print what `main` gives
  check <file>   report the first compile-time error, or nothing
  ir <file>      print the typed IR of the program

  --version      print the version
  --help         print this text

every argument must be Unicode

exit status: 0 ok, 1 the program is rejected, 2 bad command line,
3 the program faulted
";

/// `run` on the arguments as the system gives them. One that is not
/// Unicode is a bad command line: the name of a file is not guessed at.
pub fn run_os(
    args: impl Iterator<Item = std::ffi::OsString>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    match args
        .map(std::ffi::OsString::into_string)
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(args) => run(&args, out, err),
        Err(_) => run(&[String::new(), String::new(), String::new()], out, err),
    }
}

/// Runs the command `args` names (without the binary's own name) and
/// gives the exit status.
pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let (text, status) = match args {
        [flag] if flag == "--version" => (Ok(format!("ruchy {}\n", env!("CARGO_PKG_VERSION"))), OK),
        [flag] if flag == "--help" => (Ok(HELP.to_string()), OK),
        [command, file] => match command.as_str() {
            "run" => on_file(file, |m| match vm::run(m) {
                Ok(value) => (Ok(format!("{value}\n")), OK),
                Err(vm::Fault::Entry(problem)) => (Err(format!("{file}: {problem}\n")), REJECTED),
                Err(fault) => (Err(format!("{file}: fault: {fault}\n")), FAULTED),
            }),
            "check" => on_file(file, |_| (Ok(String::new()), OK)),
            "ir" => on_file(file, |m| (Ok(m.dump()), OK)),
            _ => usage(&format!("unknown command `{command}`")),
        },
        _ => usage("expected a command and a file"),
    };
    // A closed stream is not an error of the program: there is no one
    // left to tell.
    let _ = match text {
        Ok(text) => out.write_all(text.as_bytes()),
        Err(text) => err.write_all(text.as_bytes()),
    };
    status
}

type Outcome = (Result<String, String>, u8);

fn usage(problem: &str) -> Outcome {
    (Err(format!("ruchy: {problem}\n{HELP}")), USAGE)
}

/// Compiles `file` and gives its module to `then`.
fn on_file(file: &str, then: impl FnOnce(&Module) -> Outcome) -> Outcome {
    match compile(file) {
        Ok(module) => then(&module),
        Err(problem) => (Err(format!("{file}:{problem}\n")), REJECTED),
    }
}

/// The module of the program in `file`, or what is wrong, to follow
/// the file's name and a colon.
fn compile(file: &str) -> Result<Module, String> {
    let src = std::fs::read_to_string(file).map_err(|e| format!(" {e}"))?;
    let program = parse(&src).map_err(|e| e.to_string())?;
    let checked = check(&program).map_err(|e| e.to_string())?;
    Ok(lower(&checked))
}
