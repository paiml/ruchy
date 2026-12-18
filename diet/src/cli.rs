//! The command line: `ruchy run`, `ruchy check`, `ruchy ir` and
//! `ruchy prove`.
//!
//! `run` takes the arguments and the two streams, so a test drives it
//! exactly as the binary does.

use crate::check::check;
use crate::ir::Module;
use crate::lower::lower;
use crate::oblige::Status;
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
  prove <file>   print each obligation of the program, and whether it
                 is proven or checked at run time

  --strict       with `prove`, reject a program with an obligation that
                 is not proven; with the other commands, reject one
                 with a `total` function not proven to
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
    if !["run", "check", "ir", "prove"].contains(&command) {
        return usage(&format!("unknown command `{command}`"));
    }
    // `prove` reports every obligation not proven, so the first is not
    // an error before the report.
    let (module, notes, fell) = match compile(file, strict && command != "prove") {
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
        "prove" => {
            let found = crate::oblige::all(&module, &fell);
            let proven = found.iter().all(|o| o.status == Status::Proven);
            let status = if strict && !proven { REJECTED } else { OK };
            (Ok(crate::oblige::report(&found)), status)
        }
        _ => (Ok(module.dump()), OK),
    }
}

/// The module of the program in `file`, a line for each `total`
/// function not proven to end, and the names of those functions; or
/// what is wrong, to follow the file's
/// name and a colon. Under `strict` the first unproven function is what
/// is wrong.
fn compile(file: &str, strict: bool) -> Result<(Module, String, Vec<String>), String> {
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
    let fell = checked.fallbacks.iter().map(|b| b.func.clone());
    Ok((lower(&checked), notes.collect(), fell.collect()))
}
