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
usage: ruchy <command> [--strict] <file>

  run <file>     run the program and print what `main` gives, after
                 what the program itself prints
  check <file>   report the first compile-time error, and each `total`
                 function not proven to end
  ir <file>      print the typed IR of the program

  --strict       reject a program with a `total` function not proven to
                 end; without it such a function runs as one not
                 marked `total`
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
    out: &mut (dyn Write + Send),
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
pub fn run(args: &[String], out: &mut (dyn Write + Send), err: &mut dyn Write) -> u8 {
    let (text, status) = match args {
        [flag] if flag == "--version" => (Ok(format!("ruchy {}\n", env!("CARGO_PKG_VERSION"))), OK),
        [flag] if flag == "--help" => (Ok(HELP.to_string()), OK),
        [command, file] => command_on(command, file, false, out),
        [command, flag, file] if flag == "--strict" => command_on(command, file, true, out),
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

fn command_on(command: &str, file: &str, strict: bool, out: &mut (dyn Write + Send)) -> Outcome {
    if !["run", "check", "ir"].contains(&command) {
        return usage(&format!("unknown command `{command}`"));
    }
    let (module, notes) = match compile(file, strict) {
        Ok(compiled) => compiled,
        Err(problem) => return (Err(format!("{file}:{problem}\n")), REJECTED),
    };
    match command {
        "run" => match vm::run_to(&module, out) {
            Ok(value) => (Ok(format!("{value}\n")), OK),
            Err(vm::Fault::Entry(problem)) => (Err(format!("{file}: {problem}\n")), REJECTED),
            Err(fault) => (Err(format!("{file}: fault: {fault}\n")), FAULTED),
        },
        "check" if !notes.is_empty() => (Err(notes), OK),
        "check" => (Ok(String::new()), OK),
        _ => (Ok(module.dump()), OK),
    }
}

/// The module of the program in `file` with a line for each `total`
/// function not proven to end; or what is wrong, to follow the file's
/// name and a colon. Under `strict` the first unproven function is what
/// is wrong.
fn compile(file: &str, strict: bool) -> Result<(Module, String), String> {
    let src = std::fs::read_to_string(file).map_err(|e| format!(" {e}"))?;
    let program = parse(&src).map_err(|e| e.to_string())?;
    let checked = check(&program).map_err(|e| e.to_string())?;
    if let (true, Some(first)) = (strict, checked.fallbacks.first()) {
        return Err(format!(
            "{}:{}: {}",
            first.pos.line, first.pos.col, first.msg
        ));
    }
    let notes = checked.fallbacks.iter().map(|b| {
        let (line, col) = (b.pos.line, b.pos.col);
        format!("{file}:{line}:{col}: note: {}\n", b.msg)
    });
    Ok((lower(&checked), notes.collect()))
}
