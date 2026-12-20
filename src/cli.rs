//! The command line: `ruchy run`, `ruchy test`, `ruchy serve`,
//! `ruchy check`, `ruchy ir`, `ruchy prove`, `ruchy transpile` and
//! `ruchy wasm`.
//!
//! `run_with` takes the arguments and the three streams, so a test
//! drives it exactly as the binary does.

use crate::check::check;
use crate::ir::Module;
use crate::lower::lower;
use crate::mcp::Tool;
use crate::oblige::{Obligation, Status};
use crate::parse::parse;
use crate::vm;
use std::io::{BufRead, Write};

/// The command worked.
pub const OK: u8 = 0;
/// The program has a compile-time error or no `main` to run, or its
/// file cannot be read.
pub const REJECTED: u8 = 1;
/// The command line is not one this binary knows.
pub const USAGE: u8 = 2;
/// The program ran and faulted, or a test did not pass.
pub const FAULTED: u8 = 3;

const HELP: &str = "\
usage: ruchy <command> [--strict] <file>

  run <file>     run the program and print what `main` gives, after
                 what the program itself prints
                 A function declared as
                   tool def f (a : Int) : Result Int McpError :=
                     tool \"http://127.0.0.1:8080/mcp\"
                 is the tool `f` of the MCP server at that loopback
                 address; a call sends the token in RUCHY_MCP_TOKEN
  test <file>    run each function whose name starts with `test_`; it
                 takes no parameters, gives a `Bool` or a `Result Bool e`,
                 and passes when it gives `true` or `Ok true`
  serve <file>   serve each function marked `tool` over MCP on the
                 standard streams: one JSON-RPC message a line, until
                 the input ends
  serve --http <address> <file>
                 serve the tools over HTTP instead, at
                 http://<address>/mcp. The address is a loopback
                 address and a port in numbers, as in 127.0.0.1:8080;
                 port 0 takes a free one. Every request carries
                 `Authorization: Bearer <token>`: the token is read
                 from RUCHY_MCP_TOKEN, or made and printed when that is
                 not set. The address is printed on standard error.
  check <file>   report the first compile-time error, and each `total`
                 function not proven to end
  ir <file>      print the typed IR of the program
  prove <file>   print each obligation of the program, and whether it
                 is proven or checked at run time. When the variable
                 RUCHY_LEAN names the binary of Lean 4.15.0, Lean
                 checks the theorems of `lean`, and an obligation
                 whose theorem it proves is proven
  lean <file>    print the obligations that are stated as Lean 4
                 theorems, one for each place that could fault
  transpile <file>
                 print the program as one Rust source file that needs
                 only the standard library and runs as `run` does.
                 When RUCHY_LEAN names the binary of Lean 4.15.0, a
                 arithmetic check or index check whose theorem Lean
                 proves is left out, and an element read or written
                 without its check is in an `unsafe` block that
                 names the theorem
  transpile --out <directory> <file>
                 write three files into the directory, named as the
                 program is, and print their names: the Rust (`.rs`),
                 the Lean file of `lean` (`.lean`), and a pv contract
                 (`.contract.yaml`) that lists every obligation of
                 `prove`, whether it is proven, and its theorem
  transpile --check <directory> <file>
                 write nothing; report each of those three files that
                 is not, byte for byte, what `transpile --out` writes
                 for the program now, with the first line that differs
                 (no line for a file that is missing or is not text).
                 Name the program as it was named when they were
                 written, and set RUCHY_LEAN as it was set then
  wasm <file>    write beside the file a WebAssembly module (WASI
                 preview 1) that runs the program as `run` does; only
                 for a program whose `main` is `pure`. The variable
                 RUCHY_WASM_RUNTIME names the runtime that is packed

  --engine vm|jit
                 select the execution engine for `run` and `test`
                 (`vm` = bytecode interpreter, `jit` = native JIT
                 with interpreter fallback). Also read from
                 RUCHY_ENGINE (CLI flag takes precedence)
  --strict       with `prove`, reject a program with an obligation that
                 is not proven; with the other commands, reject one
                 with a `total` function not proven to
                 end; without it such a function runs as one not
                 marked `total`
  --version      print the version
  --help         print this text

every argument must be Unicode

exit status: 0 ok, 1 the program is rejected, 2 bad command line,
3 the program faulted or a test did not pass
";

/// `run_with` on the arguments as the system gives them and the
/// standard input. An argument that is not Unicode is a bad command
/// line: the name of a file is not guessed at.
pub fn run_os(
    args: impl Iterator<Item = std::ffi::OsString>,
    out: &mut (dyn Write + Send),
    err: &mut dyn Write,
) -> u8 {
    match args
        .map(std::ffi::OsString::into_string)
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(args) => {
            // Not locked: the lock cannot go to the thread that serves.
            let mut input = std::io::BufReader::new(std::io::stdin());
            run_with(&args, &mut input, out, err)
        }
        Err(_) => run(&[String::new(), String::new(), String::new()], out, err),
    }
}

/// `run_with` and nothing to read.
pub fn run(args: &[String], out: &mut (dyn Write + Send), err: &mut dyn Write) -> u8 {
    run_with(args, &mut std::io::empty(), out, err)
}

/// Runs the command `args` names (without the binary's own name) and
/// gives the exit status. Only `serve` reads `input`.
/// Environment variable selecting the execution engine (`vm` or `jit`).
pub const ENGINE_VAR: &str = "RUCHY_ENGINE";

fn parse_engine(name: &str) -> Result<vm::Engine, String> {
    match name {
        "vm" => Ok(vm::Engine::Interpreter),
        "jit" => Ok(vm::Engine::Jit),
        other => Err(format!("unknown engine `{other}`: expected `vm` or `jit`")),
    }
}

#[derive(Clone, Debug, Default)]
struct CliOpts {
    engine: Option<vm::Engine>,
    format_json: bool,
    only: Option<String>,
    runs: Option<usize>,
    bench_rust: bool,
}

fn parse_runs(val: &str) -> Result<usize, String> {
    match val.parse::<usize>() {
        Ok(n) if (1..=1001).contains(&n) => Ok(n),
        _ => Err(format!("invalid `--runs` `{val}`: expected 1..=1001")),
    }
}

type StrippedOpts = (
    vm::Engine,
    bool,
    Option<String>,
    Option<usize>,
    bool,
    Vec<String>,
);

fn strip_opts(args: &[String]) -> Result<StrippedOpts, String> {
    let mut opts = CliOpts::default();
    let mut rest = Vec::with_capacity(args.len());
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--engine" {
            let Some(val) = args.get(i + 1) else {
                return Err("`--engine` requires a value (`vm` or `jit`)".to_string());
            };
            opts.engine = Some(parse_engine(val)?);
            i += 2;
        } else if let Some(val) = args[i].strip_prefix("--engine=") {
            opts.engine = Some(parse_engine(val)?);
            i += 1;
        } else if args[i] == "--format" {
            let Some(val) = args.get(i + 1) else {
                return Err("`--format` requires a value (`text` or `json`)".to_string());
            };
            match val.as_str() {
                "json" => opts.format_json = true,
                "text" => opts.format_json = false,
                other => {
                    return Err(format!(
                        "unknown format `{other}`: expected `text` or `json`"
                    ))
                }
            }
            i += 2;
        } else if let Some(val) = args[i].strip_prefix("--format=") {
            match val {
                "json" => opts.format_json = true,
                "text" => opts.format_json = false,
                other => {
                    return Err(format!(
                        "unknown format `{other}`: expected `text` or `json`"
                    ))
                }
            }
            i += 1;
        } else if args[i] == "--only" {
            let Some(val) = args.get(i + 1) else {
                return Err("`--only` requires a function prefix".to_string());
            };
            opts.only = Some(val.clone());
            i += 2;
        } else if let Some(val) = args[i].strip_prefix("--only=") {
            opts.only = Some(val.to_string());
            i += 1;
        } else if args[i] == "--runs" {
            let Some(val) = args.get(i + 1) else {
                return Err("`--runs` requires a count (1..=1001)".to_string());
            };
            opts.runs = Some(parse_runs(val)?);
            i += 2;
        } else if let Some(val) = args[i].strip_prefix("--runs=") {
            opts.runs = Some(parse_runs(val)?);
            i += 1;
        } else if args[i] == "--rust" {
            opts.bench_rust = true;
            i += 1;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    let engine = match opts.engine {
        Some(e) => e,
        None => match std::env::var(ENGINE_VAR) {
            Ok(v) if !v.is_empty() => parse_engine(&v)?,
            _ => vm::Engine::Jit,
        },
    };
    Ok((
        engine,
        opts.format_json,
        opts.only,
        opts.runs,
        opts.bench_rust,
        rest,
    ))
}

#[allow(dead_code)]
fn strip_engine(args: &[String]) -> Result<(vm::Engine, Vec<String>), String> {
    let mut engine: Option<vm::Engine> = None;
    let mut rest = Vec::with_capacity(args.len());
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--engine" {
            let Some(val) = args.get(i + 1) else {
                return Err("`--engine` requires a value (`vm` or `jit`)".to_string());
            };
            engine = Some(parse_engine(val)?);
            i += 2;
        } else if let Some(val) = args[i].strip_prefix("--engine=") {
            engine = Some(parse_engine(val)?);
            i += 1;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    let engine = match engine {
        Some(e) => e,
        None => match std::env::var(ENGINE_VAR) {
            Ok(v) if !v.is_empty() => parse_engine(&v)?,
            _ => vm::Engine::Jit,
        },
    };
    Ok((engine, rest))
}

pub fn run_with(
    args: &[String],
    input: &mut (dyn BufRead + Send),
    out: &mut (dyn Write + Send),
    err: &mut dyn Write,
) -> u8 {
    let (engine, format_json, only, runs, bench_rust, rest) = match strip_opts(args) {
        Ok(parsed) => parsed,
        Err(problem) => {
            let (text, status) = usage(&problem);
            if let Err(t) = text {
                let _ = err.write_all(t.as_bytes());
            }
            return status;
        }
    };
    let (text, status) = match rest.as_slice() {
        [flag] if flag == "--version" || flag == "-V" => {
            (Ok(format!("ruchy {}\n", env!("CARGO_PKG_VERSION"))), OK)
        }
        [flag] if flag == "--help" || flag == "-h" => (Ok(HELP.to_string()), OK),
        [command, flag] if (flag == "--help" || flag == "-h") && is_command(command) => {
            (Ok(subcommand_help(command)), OK)
        }
        #[cfg(not(target_family = "wasm"))]
        [command, tail @ ..] if command == "bake" => bake_cli(tail),
        #[cfg(not(target_family = "wasm"))]
        [command, tail @ ..] if command == "policy" => policy_cli(tail),
        #[cfg(not(target_family = "wasm"))]
        [command, flag, apr_path, file] if command == "run" && flag == "--policy" => {
            run_with_policy(apr_path, file, format_json, out)
        }
        [command, file] => command_on(
            command,
            file,
            false,
            engine,
            format_json,
            only.as_deref(),
            runs.unwrap_or(11),
            bench_rust,
            input,
            out,
        ),
        [command, flag, file] if flag == "--strict" => command_on(
            command,
            file,
            true,
            engine,
            format_json,
            only.as_deref(),
            runs.unwrap_or(11),
            bench_rust,
            input,
            out,
        ),
        #[cfg(not(target_family = "wasm"))]
        [command, flag, addr, file] if command == "serve" && flag == "--http" => {
            serve_http(addr, file, err)
        }
        [command, flag, dir, file] if command == "transpile" && flag == "--out" => {
            transpiled_to(dir, file)
        }
        [command, flag, dir, file] if command == "transpile" && flag == "--check" => {
            transpile_checked(dir, file)
        }
        [command, flag, file] if command == "wasm" && flag == "--direct" => {
            wasm_direct(file, &[], format_json)
        }
        [command, flag, f2, exports, file]
            if command == "wasm" && flag == "--direct" && f2 == "--export" =>
        {
            let list: Vec<&str> = exports.split(',').filter(|x| !x.is_empty()).collect();
            wasm_direct(file, &list, format_json)
        }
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

const COMMANDS: [&str; 12] = [
    "run",
    "check",
    "ir",
    "prove",
    "lean",
    "wasm",
    "transpile",
    "test",
    "bench",
    "serve",
    "bake",
    "policy",
];

fn is_command(command: &str) -> bool {
    COMMANDS.contains(&command)
}

fn subcommand_help(command: &str) -> String {
    let summary = match command {
        "run" => "usage: ruchy run [--engine vm|jit] [--format text|json] [--strict] <file>\n\nRun the program and print what `main` gives, after what the program itself prints.\n",
        "test" => "usage: ruchy test [--engine vm|jit] [--format text|json] [--only <prefix>] [--strict] <file>\n\nRun each `test_*` function (0 args, returning `Bool` or `Result Bool e`).\n",
        "bench" => "usage: ruchy bench [--runs N] [--rust] [--format text|json] [--strict] <file>\n\nBenchmark interpreter vs JIT (and transpiled `rustc -O` with `--rust`) with exact parity verification.\n",
        "serve" => "usage: ruchy serve <file>\n       ruchy serve --http <loopback:port> <file>\n\nServe `tool` functions over MCP (stdio or loopback HTTP with Bearer token).\n",
        "check" => "usage: ruchy check [--strict] <file>\n\nType-check the program and report any `total` function not proven to end.\n",
        "ir" => "usage: ruchy ir [--format text|json] [--only <prefix>] [--strict] <file>\n\nPrint the typed IR of the program.\n",
        "prove" => "usage: ruchy prove [--strict] <file>\n\nPrint each obligation and whether it is proven (with RUCHY_LEAN=lean-4.15.0) or checked at run time.\n",
        "lean" => "usage: ruchy lean [--format text|json] [--only <prefix>] [--strict] <file>\n\nPrint the Lean 4.15.0 theorems for each place that could fault.\n",
        "transpile" => "usage: ruchy transpile [--format text|json] [--out <dir> | --check <dir>] <file>\n\nEmit std-only Rust (plus `.lean` and `.contract.yaml` with `--out`).\n",
        "wasm" => "usage: ruchy wasm [--strict] <file>\n\nEmit a WebAssembly module (WASI preview 1) beside <file> for a `pure` `main`.\n",
        "bake" => "usage: ruchy bake [--strict] [--out <dir>] [--archive <file.tar>] <file>\n       ruchy bake --verify <dir | file.tar>\n\nBake or verify a deterministic, content-addressed simulation/kernel bundle.\n",
        "policy" => "usage: ruchy policy --self-test\n       ruchy policy --emit <file.apr>\n       ruchy policy --verify <file.apr>\n\nSelf-test, emit, or SHA-256 verify a self-improving .apr Untrusted Hint policy bundle.\n",
        _ => HELP,
    };
    summary.to_string()
}

#[allow(clippy::too_many_arguments)]
fn command_on(
    command: &str,
    file: &str,
    strict: bool,
    engine: vm::Engine,
    format_json: bool,
    only: Option<&str>,
    runs: usize,
    bench_rust: bool,
    input: &mut (dyn BufRead + Send),
    out: &mut (dyn Write + Send),
) -> Outcome {
    if !is_command(command) {
        return usage(&format!("unknown command `{command}`"));
    }
    let src = match std::fs::read_to_string(file) {
        Ok(src) => src,
        Err(e) => return (Err(format!("{file}: {e}\n")), REJECTED),
    };
    // `prove` reports every obligation not proven, so the first is not
    // an error before the report.
    let compiled = compile(&src, file, strict && command != "prove");
    // The commands that look for proofs ask about secrets after looking;
    // for the others nothing more will be proven.
    let compiled = compiled.and_then(|c| match command {
        "prove" | "transpile" | "lean" => Ok(c),
        _ => no_secret_fault(c),
    });
    let (module, notes, fell, tools) = match compiled {
        Ok(compiled) => compiled,
        Err(problem) => {
            if format_json && matches!(command, "check" | "prove" | "test" | "bench") {
                let doc = crate::json::Json::Object(vec![
                    ("file".into(), crate::json::Json::Str(file.to_string())),
                    ("ok".into(), crate::json::Json::Bool(false)),
                    ("error".into(), crate::json::Json::Str(problem)),
                ]);
                return (Ok(format!("{}\n", doc.write())), REJECTED);
            }
            return (Err(format!("{file}:{problem}\n")), REJECTED);
        }
    };
    match command {
        "run" => ran(file, &module, engine, format_json, out),
        "test" => tested(file, &module, engine, format_json, only, out),
        "bench" => benched(file, &module, runs, bench_rust, format_json),
        "serve" if tools.is_empty() => {
            let none = format!("{file}: no function is marked `tool`\n");
            (Err(none), REJECTED)
        }
        "serve" => match crate::mcp::serve(&module, &tools, input, out) {
            Ok(()) => (Ok(String::new()), OK),
            Err(problem) => (Err(format!("{file}: {problem}\n")), FAULTED),
        },
        "wasm" => match pack(file, &src, &module) {
            Ok(written) => (Ok(format!("{written}\n")), OK),
            Err(problem) => (Err(format!("{file}: {problem}\n")), REJECTED),
        },
        "transpile" => transpiled(file, &module, &fell, format_json),
        "check" if format_json => {
            let obs = crate::oblige::all(&module, &fell);
            let doc = crate::json::Json::Object(vec![
                ("file".into(), crate::json::Json::Str(file.to_string())),
                ("ok".into(), crate::json::Json::Bool(true)),
                (
                    "functions".into(),
                    crate::json::Json::Int(module.fns.len() as i64),
                ),
                (
                    "obligations".into(),
                    crate::json::Json::Int(obs.len() as i64),
                ),
                ("notes".into(), crate::json::Json::Str(notes)),
            ]);
            (Ok(format!("{}\n", doc.write())), OK)
        }
        "check" if !notes.is_empty() => (Err(notes), OK),
        "check" => (Ok(String::new()), OK),
        "lean" => {
            let mut found = crate::oblige::all(&module, &fell);
            let filtered = only.map(|prefix| Module {
                types: module.types.clone(),
                fns: module
                    .fns
                    .iter()
                    .filter(|f| f.name.starts_with(prefix))
                    .cloned()
                    .collect(),
            });
            let target = filtered.as_ref().unwrap_or(&module);
            if let Some(prefix) = only {
                found.retain(|o| o.func.starts_with(prefix));
            }
            let text = crate::vc::file(target, &found);
            if format_json {
                let doc = crate::json::Json::Object(vec![
                    ("file".into(), crate::json::Json::Str(file.to_string())),
                    (
                        "obligations".into(),
                        crate::json::Json::Int(found.len() as i64),
                    ),
                    ("lean".into(), crate::json::Json::Str(text)),
                ]);
                (Ok(format!("{}\n", doc.write())), OK)
            } else {
                (Ok(text), OK)
            }
        }
        "prove" => proved(file, &module, &fell, strict, format_json, only),
        "ir" if format_json => {
            let fns: Vec<crate::json::Json> = module
                .fns
                .iter()
                .filter(|f| only.is_none_or(|p| f.name.starts_with(p)))
                .map(|f| {
                    crate::json::Json::Object(vec![
                        ("name".into(), crate::json::Json::Str(f.name.clone())),
                        (
                            "params".into(),
                            crate::json::Json::Int(f.params.len() as i64),
                        ),
                        ("regs".into(), crate::json::Json::Int(f.regs.len() as i64)),
                        ("total".into(), crate::json::Json::Bool(f.total)),
                        ("tool".into(), crate::json::Json::Bool(f.tool)),
                    ])
                })
                .collect();
            let doc = crate::json::Json::Object(vec![
                ("file".into(), crate::json::Json::Str(file.to_string())),
                ("functions".into(), crate::json::Json::Array(fns)),
            ]);
            (Ok(format!("{}\n", doc.write())), OK)
        }
        _ => {
            if let Some(prefix) = only {
                let filtered = Module {
                    types: module.types.clone(),
                    fns: module
                        .fns
                        .iter()
                        .filter(|f| f.name.starts_with(prefix))
                        .cloned()
                        .collect(),
                };
                (Ok(filtered.dump()), OK)
            } else {
                (Ok(module.dump()), OK)
            }
        }
    }
}

/// `ruchy transpile`: the Rust, without the checks Lean proves never to
/// fail when `RUCHY_LEAN` names the Lean binary.
fn transpiled(file: &str, module: &Module, fell: &[String], format_json: bool) -> Outcome {
    let mut found = crate::oblige::all(module, fell);
    let text = module
        .verify()
        .and_then(|()| crate::sites::check(&module.dump(), &found))
        .and_then(|()| with_lean(module, &mut found))
        .and_then(|_| crate::oblige::secret(module, &found))
        .and_then(|()| crate::rust::emit_proven(module, file, &found));
    match text {
        Ok(text) if format_json => {
            let doc = crate::json::Json::Object(vec![
                ("file".into(), crate::json::Json::Str(file.to_string())),
                ("ok".into(), crate::json::Json::Bool(true)),
                ("bytes".into(), crate::json::Json::Int(text.len() as i64)),
                ("rust".into(), crate::json::Json::Str(text)),
            ]);
            (Ok(format!("{}\n", doc.write())), OK)
        }
        Ok(text) => (Ok(text), OK),
        Err(problem) if format_json => {
            let doc = crate::json::Json::Object(vec![
                ("file".into(), crate::json::Json::Str(file.to_string())),
                ("ok".into(), crate::json::Json::Bool(false)),
                ("error".into(), crate::json::Json::Str(problem)),
            ]);
            (Ok(format!("{}\n", doc.write())), REJECTED)
        }
        Err(problem) => (Err(format!("{file}: {problem}\n")), REJECTED),
    }
}

/// What was compiled, unless a check that stays reads a `secret`: then
/// that, to follow the name of the file and a colon.
fn no_secret_fault(compiled: Compiled) -> Result<Compiled, String> {
    let found = crate::oblige::all(&compiled.0, &compiled.2);
    crate::oblige::secret(&compiled.0, &found).map_err(|problem| format!(" {problem}"))?;
    Ok(compiled)
}

/// `ruchy prove`: the obligation report.
fn proved(
    file: &str,
    module: &Module,
    fell: &[String],
    strict: bool,
    format_json: bool,
    only: Option<&str>,
) -> Outcome {
    let mut found = crate::oblige::all(module, fell);
    let filtered_mod = only.map(|prefix| Module {
        types: module.types.clone(),
        fns: module
            .fns
            .iter()
            .filter(|f| f.name.starts_with(prefix))
            .cloned()
            .collect(),
    });
    let target_mod = filtered_mod.as_ref().unwrap_or(module);
    if let Some(prefix) = only {
        found.retain(|o| o.func.starts_with(prefix));
    }
    let checked = if found.is_empty() {
        String::new()
    } else {
        match with_lean(target_mod, &mut found) {
            Ok(line) => line,
            Err(problem) => return (Err(format!("{file}: {problem}\n")), REJECTED),
        }
    };
    if let Err(problem) = crate::oblige::secret(target_mod, &found) {
        return (Err(format!("{file}: {problem}\n")), REJECTED);
    }
    let proven = found.iter().all(|o| o.status == Status::Proven);
    let status = if strict && !proven { REJECTED } else { OK };
    if format_json {
        let items: Vec<crate::json::Json> = found
            .iter()
            .map(|o| {
                let st = if o.status == Status::Proven {
                    "proven"
                } else {
                    "checked"
                };
                crate::json::Json::Object(vec![
                    (
                        "id".into(),
                        crate::json::Json::Str(format!("{}#{}", o.func, o.number)),
                    ),
                    ("func".into(), crate::json::Json::Str(o.func.clone())),
                    ("status".into(), crate::json::Json::Str(st.into())),
                    (
                        "description".into(),
                        crate::json::Json::Str(format!("{:?}", o.kind)),
                    ),
                ])
            })
            .collect();
        let proven_count = found.iter().filter(|o| o.status == Status::Proven).count();
        let checked_count = found.len() - proven_count;
        let doc = crate::json::Json::Object(vec![
            ("file".into(), crate::json::Json::Str(file.to_string())),
            (
                "proven_count".into(),
                crate::json::Json::Int(proven_count as i64),
            ),
            (
                "checked_count".into(),
                crate::json::Json::Int(checked_count as i64),
            ),
            ("total".into(), crate::json::Json::Int(found.len() as i64)),
            ("ok".into(), crate::json::Json::Bool(status == OK)),
            ("all_proven".into(), crate::json::Json::Bool(proven)),
            ("obligations".into(), crate::json::Json::Array(items)),
        ]);
        return (Ok(format!("{}\n", doc.write())), status);
    }
    let given = crate::oblige::assumptions(module);
    let hint = if checked.is_empty() && !proven {
        "hint: set RUCHY_LEAN=/path/to/lean-4.15.0 to discharge obligations with Lean 4.15.0\n"
    } else {
        ""
    };
    let report = crate::oblige::report(&found) + &given + &checked + hint;
    (Ok(report), status)
}

/// The name three files share, and the text of each after its extension.
type Three = (String, [(&'static str, String); 3]);

/// The three texts of `transpile --out` for the program `file`, each
/// with the extension of its file, after the name the files share; or
/// what the command gives when the program is rejected.
fn three(file: &str) -> Result<Three, Outcome> {
    let rejected = |problem: String| (Err(format!("{file}: {problem}\n")), REJECTED);
    let src = std::fs::read_to_string(file).map_err(|e| rejected(e.to_string()))?;
    let (module, _, fell, _) = compile(&src, file, false)
        .map_err(|problem| (Err(format!("{file}:{problem}\n")), REJECTED))?;
    let stem = std::path::Path::new(file)
        .file_stem()
        .and_then(|s| s.to_str());
    let stem =
        stem.ok_or_else(|| rejected("the file has no name to give the three files".to_string()))?;
    let mut found = crate::oblige::all(&module, &fell);
    let rust = module
        .verify()
        .and_then(|()| crate::sites::check(&module.dump(), &found))
        .and_then(|()| with_lean(&module, &mut found))
        .and_then(|_| crate::oblige::secret(&module, &found))
        .and_then(|()| crate::rust::emit_proven(&module, file, &found))
        .map_err(rejected)?;
    let contract = crate::contract::file(&module, &found, file, stem).map_err(rejected)?;
    let texts = [
        ("rs", rust),
        ("lean", crate::vc::file(&module, &found)),
        ("contract.yaml", contract),
    ];
    Ok((stem.to_string(), texts))
}

/// `ruchy transpile --out`: the Rust of `transpile`, the Lean file and
/// the pv contract, written into `dir` under the name of the program.
/// Nothing is written when the program is rejected. The files are
/// written one after another: when one cannot be, those before it stay
/// and the command fails. A file that is the program under another
/// name is not written over, but a hard link to it is not seen.
fn transpiled_to(dir: &str, file: &str) -> Outcome {
    let rejected = |problem: String| (Err(format!("{file}: {problem}\n")), REJECTED);
    let (stem, texts) = match three(file) {
        Ok(three) => three,
        Err(outcome) => return outcome,
    };
    let (dir, path) = (std::path::Path::new(dir), std::path::Path::new(file));
    let whole = |p: &std::path::Path| std::fs::canonicalize(p).ok();
    let mut names = String::new();
    for (extension, _) in &texts {
        let to = dir.join(format!("{stem}.{extension}"));
        if whole(&to).is_some_and(|t| Some(t) == whole(path)) {
            return rejected(format!(
                "{} would be written over the program",
                to.display()
            ));
        }
    }
    if let Err(e) = std::fs::create_dir_all(dir) {
        return rejected(format!("{}: {e}", dir.display()));
    }
    for (extension, text) in &texts {
        let to = dir.join(format!("{stem}.{extension}"));
        if let Err(e) = std::fs::write(&to, text) {
            return rejected(format!("{}: {e}", to.display()));
        }
        names.push_str(&format!("{}\n", to.display()));
    }
    (Ok(names), OK)
}

/// Where `has` first differs from `wants`: the number of the line, and
/// the line of each, or nothing where one has ended.
fn differs<'a>(has: &'a str, wants: &'a str) -> Option<(usize, &'a str, &'a str)> {
    let (mut has, mut wants) = (has.split('\n'), wants.split('\n'));
    let mut line = 1;
    loop {
        match (has.next(), wants.next()) {
            (None, None) => return None,
            (h, w) if h == w => line += 1,
            (h, w) => return Some((line, h.unwrap_or(""), w.unwrap_or(""))),
        }
    }
}

/// `ruchy transpile --check`: whether the three files in `dir` are what
/// `transpile --out` writes for the program now, byte for byte. A
/// contract that says `proven` of what is not, Rust with a check taken
/// out, and files of another program are all reported: every file that
/// differs is named with its first line that does.
fn transpile_checked(dir: &str, file: &str) -> Outcome {
    let (stem, texts) = match three(file) {
        Ok(three) => three,
        Err(outcome) => return outcome,
    };
    let dir = std::path::Path::new(dir);
    let mut wrong = String::new();
    for (extension, wants) in &texts {
        let at = dir.join(format!("{stem}.{extension}"));
        let name = at.display();
        let bytes = match std::fs::read(&at) {
            Ok(bytes) => bytes,
            Err(e) => {
                wrong.push_str(&format!("{file}: {name}: {e}\n"));
                continue;
            }
        };
        if bytes == wants.as_bytes() {
            continue;
        }
        // The bytes differ. Where they are not text the lines can read
        // the same: the file is then named with no line.
        let has = String::from_utf8_lossy(&bytes);
        let Some((line, has, wants)) = differs(&has, wants) else {
            wrong.push_str(&format!(
                "{file}: {name}: not what `transpile` writes for this program, and not text\n"
            ));
            continue;
        };
        {
            wrong.push_str(&format!(
                "{file}: {name}:{line}: not what `transpile` writes for this program\n  \
                 has:   {has}\n  wants: {wants}\n"
            ));
        }
    }
    if wrong.is_empty() {
        (Ok(String::new()), OK)
    } else {
        (Err(wrong), REJECTED)
    }
}

/// Has Lean check the theorems of `module` when `RUCHY_LEAN` names the
/// Lean binary, and marks in `found` what it proved. Gives the line
/// that says so, or nothing when the variable is not set.
#[cfg(not(target_family = "wasm"))]
fn with_lean(module: &Module, found: &mut [Obligation]) -> Result<String, String> {
    use crate::lean::{check, BUDGET, LEAN_VAR};
    let Some(lean) = std::env::var_os(LEAN_VAR) else {
        return Ok(String::new());
    };
    let printed = check(&lean, &crate::vc::file(module, found), BUDGET)?;
    crate::vc::mark(module, found, &printed).map_err(|func| {
        format!("`{func}`: the theorems are not those of its obligations; nothing is proven")
    })?;
    let version = crate::vc::LEAN_VERSION;
    Ok(format!("proofs checked by Lean {version}\n"))
}

#[cfg(target_family = "wasm")]
fn with_lean(_: &Module, _: &mut [Obligation]) -> Result<String, String> {
    Ok(String::new())
}

/// `ruchy serve --http`: says on `err` where the server is, then serves
/// until the process ends.
#[cfg(not(target_family = "wasm"))]
fn serve_http(addr: &str, file: &str, err: &mut dyn Write) -> Outcome {
    use crate::mcp_http::{bind, token, Limits, TOKEN_VAR};
    let rejected = |problem: String| (Err(format!("{file}: {problem}\n")), REJECTED);
    let listener = match bind(addr) {
        Ok(listener) => listener,
        Err(problem) => return rejected(problem),
    };
    let (token, made) = match token(crate::io::env(TOKEN_VAR).ok()) {
        Ok(token) => token,
        Err(problem) => return rejected(problem),
    };
    let stop = std::sync::atomic::AtomicBool::new(false);
    let said = |at: std::net::SocketAddr| {
        let token = if made {
            format!("ruchy: token {token}\n")
        } else {
            String::new()
        };
        // If no one can be told, they cannot call either; serving goes on.
        let _ = err.write_all(format!("ruchy: serving at http://{at}/mcp\n{token}").as_bytes());
        let _ = err.flush();
    };
    match serve_on(file, &listener, &token, Limits::default(), &stop, said) {
        Ok(()) => (Ok(String::new()), OK),
        Err(refused) => refused,
    }
}

/// Serves the tools of `file` over HTTP to the connections of
/// `listener` (see `mcp_http::serve`), after calling `ready` with the
/// address once the program is compiled.
#[cfg(not(target_family = "wasm"))]
pub fn serve_on(
    file: &str,
    listener: &std::net::TcpListener,
    token: &str,
    limits: crate::mcp_http::Limits,
    stop: &std::sync::atomic::AtomicBool,
    ready: impl FnOnce(std::net::SocketAddr),
) -> Result<(), (Result<String, String>, u8)> {
    let rejected = |problem: String| (Err(format!("{file}: {problem}\n")), REJECTED);
    let src =
        std::fs::read_to_string(file).map_err(|e| (Err(format!("{file}: {e}\n")), REJECTED))?;
    let (module, _, _, tools) = compile(&src, file, false)
        .and_then(no_secret_fault)
        .map_err(|problem| (Err(format!("{file}:{problem}\n")), REJECTED))?;
    if tools.is_empty() {
        return Err(rejected("no function is marked `tool`".to_string()));
    }
    let at = listener.local_addr().map_err(|e| rejected(e.to_string()))?;
    ready(at);
    crate::mcp_http::serve(&module, &tools, listener, token, limits, stop)
        .map_err(|problem| (Err(format!("{file}: {problem}\n")), FAULTED))
}

/// Runs `main` of the module and gives what `run` prints after it.
fn ran(
    file: &str,
    module: &Module,
    engine: vm::Engine,
    format_json: bool,
    out: &mut (dyn Write + Send),
) -> Outcome {
    let eng_name = match engine {
        vm::Engine::Interpreter => "vm",
        vm::Engine::Jit => "jit",
    };
    if format_json {
        let mut cap = Vec::new();
        return match vm::run_with(module, &mut cap, engine) {
            Ok(value) => {
                let doc = crate::json::Json::Object(vec![
                    ("file".into(), crate::json::Json::Str(file.to_string())),
                    ("engine".into(), crate::json::Json::Str(eng_name.into())),
                    ("ok".into(), crate::json::Json::Bool(true)),
                    ("value".into(), crate::json::Json::Str(value)),
                    (
                        "stdout".into(),
                        crate::json::Json::Str(String::from_utf8_lossy(&cap).into_owned()),
                    ),
                ]);
                (Ok(format!("{}\n", doc.write())), OK)
            }
            Err(vm::Fault::Entry(problem)) => {
                let doc = crate::json::Json::Object(vec![
                    ("file".into(), crate::json::Json::Str(file.to_string())),
                    ("engine".into(), crate::json::Json::Str(eng_name.into())),
                    ("ok".into(), crate::json::Json::Bool(false)),
                    ("error".into(), crate::json::Json::Str(problem)),
                ]);
                (Ok(format!("{}\n", doc.write())), REJECTED)
            }
            Err(fault) => {
                let doc = crate::json::Json::Object(vec![
                    ("file".into(), crate::json::Json::Str(file.to_string())),
                    ("engine".into(), crate::json::Json::Str(eng_name.into())),
                    ("ok".into(), crate::json::Json::Bool(false)),
                    ("fault".into(), crate::json::Json::Str(fault.to_string())),
                ]);
                (Ok(format!("{}\n", doc.write())), FAULTED)
            }
        };
    }
    match vm::run_with(module, out, engine) {
        Ok(value) => (Ok(format!("{value}\n")), OK),
        Err(vm::Fault::Entry(problem)) => (Err(format!("{file}: {problem}\n")), REJECTED),
        Err(fault) => (Err(format!("{file}: fault: {fault}\n")), FAULTED),
    }
}

/// Whether a function is a test: its name starts with `test_`.
fn is_test(name: &str) -> bool {
    name.starts_with("test_")
}

/// `ruchy test`: runs every function whose name starts with `test_`,
/// each from a fresh start and in the order of the file. A test takes
/// no parameters and gives a `Bool` or a `Result Bool e`; it passes
/// when it gives `true` or `Ok true`.
/// One line is given for each and one for the count. The status is
/// `FAULTED` when a test does not pass, and `REJECTED` when the file
/// has no tests or one of another shape.
fn tested(
    file: &str,
    module: &Module,
    engine: vm::Engine,
    format_json: bool,
    only: Option<&str>,
    out: &mut (dyn Write + Send),
) -> Outcome {
    let mut tests: Vec<_> = module.fns.iter().filter(|f| is_test(&f.name)).collect();
    if let Some(prefix) = only {
        tests.retain(|f| f.name.starts_with(prefix));
    }
    if tests.is_empty() {
        let none = match only {
            Some(p) => format!("{file}: no `test_*` function matches `--only {p}`\n"),
            None => format!("{file}: no function has a name that starts with `test_`\n"),
        };
        return (Err(none), REJECTED);
    }
    for f in &tests {
        // A test that reads or writes gives a `Result`, as every
        // function that does must.
        let gives = f.ret.to_string();
        let shaped = f.params.is_empty() && (gives == "Bool" || gives.starts_with("Result Bool "));
        if !shaped {
            let name = &f.name;
            let wrong =
                format!("{file}: the test `{name}` must take no parameters and give a `Bool` or a `Result Bool e`\n");
            return (Err(wrong), REJECTED);
        }
    }
    let names: Vec<&str> = tests.iter().map(|f| f.name.as_str()).collect();
    let ran = match vm::run_each(module, out, engine, &names) {
        Ok(ran) => ran,
        Err(fault) => return (Err(format!("{file}: fault: {fault}\n")), FAULTED),
    };
    let (mut text, mut failed) = (String::new(), 0);
    let mut cases = Vec::with_capacity(names.len());
    for (name, result) in names.iter().zip(&ran) {
        let (ok, detail, line) = match result {
            Ok(value) if value == "true" || value == "Ok true" => {
                (true, String::new(), format!("ok {name}\n"))
            }
            Ok(value) => (
                false,
                format!("gave {value}"),
                format!("FAILED {name}: gave {value}\n"),
            ),
            Err(fault) => (
                false,
                format!("fault: {fault}"),
                format!("FAILED {name}: fault: {fault}\n"),
            ),
        };
        failed += usize::from(!ok);
        text += &line;
        if format_json {
            cases.push(crate::json::Json::Object(vec![
                ("name".into(), crate::json::Json::Str((*name).to_string())),
                ("ok".into(), crate::json::Json::Bool(ok)),
                ("detail".into(), crate::json::Json::Str(detail)),
            ]));
        }
    }
    let passed = names.len() - failed;
    let status = if failed == 0 { OK } else { FAULTED };
    if format_json {
        let doc = crate::json::Json::Object(vec![
            ("file".into(), crate::json::Json::Str(file.to_string())),
            ("ok".into(), crate::json::Json::Bool(failed == 0)),
            ("passed".into(), crate::json::Json::Int(passed as i64)),
            ("failed".into(), crate::json::Json::Int(failed as i64)),
            ("cases".into(), crate::json::Json::Array(cases)),
        ]);
        return (Ok(format!("{}\n", doc.write())), status);
    }
    text += &format!("{passed} passed, {failed} failed\n");
    (Ok(text), status)
}

fn bench_transpiled_rust(
    file: &str,
    module: &Module,
    runs: usize,
) -> Result<(f64, String), String> {
    let rs = crate::rust::emit(module, file).map_err(|e| format!("{file}: {e}\n"))?;
    let dir = std::env::temp_dir().join(format!(
        "ruchy_bench_rust_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{file}: {e}\n"))?;
    let rs_path = dir.join("prog.rs");
    let bin_path = dir.join("prog");
    std::fs::write(&rs_path, &rs).map_err(|e| format!("{file}: {e}\n"))?;
    let compile = std::process::Command::new("rustc")
        .args(["-O", "--edition=2021"])
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .map_err(|e| format!("{file}: failed to run `rustc`: {e}\n"))?;
    if !compile.status.success() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(format!(
            "{file}: `rustc -O` failed: {}\n",
            String::from_utf8_lossy(&compile.stderr)
        ));
    }
    let mut times = Vec::with_capacity(runs);
    let mut last = String::new();
    for _ in 0..runs {
        let t0 = std::time::Instant::now();
        let out = std::process::Command::new(&bin_path)
            .output()
            .map_err(|e| format!("{file}: failed to run compiled binary: {e}\n"))?;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        if !out.status.success() {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(format!(
                "{file}: compiled Rust exited with {}: {}\n",
                out.status,
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        times.push(ms);
        last = String::from_utf8_lossy(&out.stdout).trim().to_string();
    }
    let _ = std::fs::remove_dir_all(&dir);
    times.sort_by(|a, b| a.total_cmp(b));
    Ok((times[times.len() / 2], last))
}

fn benched(
    file: &str,
    module: &Module,
    runs: usize,
    bench_rust: bool,
    format_json: bool,
) -> Outcome {
    let measure = |engine: vm::Engine| -> Result<(f64, String), String> {
        let mut times = Vec::with_capacity(runs);
        let mut last = String::new();
        for _ in 0..runs {
            let mut sink = Vec::new();
            let t0 = std::time::Instant::now();
            let res = vm::run_with(module, &mut sink, engine)
                .map_err(|f| format!("{file}: fault: {f}\n"))?;
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            times.push(ms);
            last = res;
        }
        times.sort_by(|a, b| a.total_cmp(b));
        Ok((times[times.len() / 2], last))
    };
    let (vm_ms, vm_out) = match measure(vm::Engine::Interpreter) {
        Ok(v) => v,
        Err(e) => return (Err(e), FAULTED),
    };
    let (jit_ms, jit_out) = match measure(vm::Engine::Jit) {
        Ok(v) => v,
        Err(e) => return (Err(e), FAULTED),
    };
    if vm_out != jit_out {
        return (
            Err(format!(
                "{file}: parity mismatch between vm (`{vm_out}`) and jit (`{jit_out}`)\n"
            )),
            FAULTED,
        );
    }
    let speedup = if jit_ms > 0.0 { vm_ms / jit_ms } else { 1.0 };
    let rust_res = if bench_rust {
        match bench_transpiled_rust(file, module, runs) {
            Ok((r_ms, r_out)) => {
                if r_out != vm_out {
                    return (
                        Err(format!(
                            "{file}: parity mismatch between vm (`{vm_out}`) and rust (`{r_out}`)\n"
                        )),
                        FAULTED,
                    );
                }
                let r_speedup = if r_ms > 0.0 { vm_ms / r_ms } else { 1.0 };
                Some((r_ms, r_speedup))
            }
            Err(e) => return (Err(e), FAULTED),
        }
    } else {
        None
    };
    if format_json {
        let mut fields = vec![
            ("file".into(), crate::json::Json::Str(file.to_string())),
            ("runs".into(), crate::json::Json::Int(runs as i64)),
            ("vm_median_ms".into(), crate::json::Json::Float(vm_ms)),
            ("jit_median_ms".into(), crate::json::Json::Float(jit_ms)),
            ("speedup".into(), crate::json::Json::Float(speedup)),
            ("parity".into(), crate::json::Json::Bool(true)),
        ];
        if let Some((r_ms, r_speedup)) = rust_res {
            fields.push(("rust_median_ms".into(), crate::json::Json::Float(r_ms)));
            fields.push(("rust_speedup".into(), crate::json::Json::Float(r_speedup)));
        }
        let doc = crate::json::Json::Object(fields);
        return (Ok(format!("{}\n", doc.write())), OK);
    }
    let mut text = format!(
        "bench {file} (runs={runs})\n  vm:  {vm_ms:.3} ms (median)\n  jit: {jit_ms:.3} ms (median)\n"
    );
    if let Some((r_ms, r_speedup)) = rust_res {
        text.push_str(&format!(
            "  rust: {r_ms:.3} ms (median, {r_speedup:.2}x vs vm)\n  speedup: {speedup:.2}x jit, {r_speedup:.2}x rust (parity: ok)\n"
        ));
    } else {
        text.push_str(&format!("  speedup: {speedup:.2}x (parity: ok)\n"));
    }
    (Ok(text), OK)
}

/// `ruchy run` on a program held as text, as a runtime built for
/// WebAssembly runs the program packed into it. `form` is the form the
/// text is in (see `crate::wasm`). The program is named `program` in
/// what is reported.
pub fn run_packed(src: &str, form: u8, out: &mut (dyn Write + Send), err: &mut dyn Write) -> u8 {
    // The name with an extension tells `compile` the form.
    let named = match form {
        crate::wasm::YAML => "program.yaml",
        crate::wasm::ENGLISH => "program.en",
        _ => PACKED,
    };
    let (text, status) = match compile(src, named, false).and_then(no_secret_fault) {
        Ok((module, ..)) => ran(PACKED, &module, vm::Engine::Interpreter, false, out),
        Err(problem) => (Err(format!("{PACKED}:{problem}\n")), REJECTED),
    };
    let _ = match text {
        Ok(text) => out.write_all(text.as_bytes()),
        Err(text) => err.write_all(text.as_bytes()),
    };
    status
}

const PACKED: &str = "program";

/// The variable that names the file of the runtime built for
/// WebAssembly.
pub const RUNTIME: &str = "RUCHY_WASM_RUNTIME";

/// Writes the WebAssembly module of the program beside `file`, with
/// `wasm` for its extension, and gives the name written; or why not.
fn wasm_direct(file: &str, exports: &[&str], format_json: bool) -> Outcome {
    let rejected = |problem: String| (Err(format!("{file}: {problem}\n")), REJECTED);
    let src = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => return rejected(e.to_string()),
    };
    let (module, _, _, _) = match compile(&src, file, false).and_then(no_secret_fault) {
        Ok(c) => c,
        Err(problem) => return (Err(format!("{file}:{problem}\n")), REJECTED),
    };
    let to = std::path::Path::new(file).with_extension("wasm");
    let name = to.to_string_lossy().into_owned();
    if to == std::path::Path::new(file) {
        return rejected("the module would be written over the program".to_string());
    }
    let bytes = match crate::wasm::emit_direct(&module, exports) {
        Ok(b) => b,
        Err(problem) => return rejected(problem),
    };
    let byte_len = bytes.len();
    let part = to.with_extension(format!("wasm.{}.part", std::process::id()));
    let written = std::fs::write(&part, &bytes).and_then(|()| std::fs::rename(&part, &to));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&part);
        return rejected(format!("{name}: {e}"));
    }
    if format_json {
        let mut exps = vec![crate::json::Json::Str("main".to_string())];
        for e in exports {
            if *e != "main" {
                exps.push(crate::json::Json::Str((*e).to_string()));
            }
        }
        let doc = crate::json::Json::Object(vec![
            ("file".into(), crate::json::Json::Str(file.to_string())),
            ("wasm".into(), crate::json::Json::Str(name)),
            ("bytes".into(), crate::json::Json::Int(byte_len as i64)),
            ("exports".into(), crate::json::Json::Array(exps)),
            ("wasi_imports".into(), crate::json::Json::Int(0)),
        ]);
        return (Ok(format!("{}\n", doc.write())), OK);
    }
    (Ok(format!("{name}\n")), OK)
}

fn pack(file: &str, src: &str, module: &Module) -> Result<String, String> {
    let Some(main) = module.fns.iter().find(|f| f.name == "main") else {
        return Err("the program has no `main`".to_string());
    };
    if !main.params.is_empty() {
        return Err("`main` takes parameters".to_string());
    }
    if !main.effects.is_pure() {
        return Err(format!("{} `{}`", crate::wasm::REFUSED, main.effects));
    }
    let to = std::path::Path::new(file).with_extension("wasm");
    let name = to.to_string_lossy().into_owned();
    if to == std::path::Path::new(file) {
        return Err("the module would be written over the program".to_string());
    }
    let runtime = std::env::var_os(RUNTIME).ok_or_else(|| {
        format!(
            "{RUNTIME} does not name the runtime to pack; build it with `wasm/build.sh`              and set {RUNTIME}=/path/to/ruchy-wasm.wasm (see wasm/README.md)"
        )
    })?;
    // Two names of one file are the same once each is made whole.
    let whole = |p: &std::path::Path| std::fs::canonicalize(p).ok();
    if whole(&to).is_some_and(|t| Some(t) == whole(std::path::Path::new(&runtime))) {
        return Err("the module would be written over the runtime".to_string());
    }
    let runtime = std::fs::read(&runtime)
        .map_err(|e| format!("the runtime {}: {e}", runtime.to_string_lossy()))?;
    let form = if crate::yaml::names(file) {
        crate::wasm::YAML
    } else if crate::english::names(file) {
        crate::wasm::ENGLISH
    } else {
        crate::wasm::TERSE
    };
    let made = crate::wasm::emit(&runtime, src, form)?;
    // Written under another name and then renamed: a module of that
    // name from before, or a link of that name to another file, is
    // replaced and never written through.
    let part = to.with_extension(format!("wasm.{}.part", std::process::id()));
    let written = std::fs::write(&part, made).and_then(|()| std::fs::rename(&part, &to));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&part);
        return Err(format!("{name}: {e}"));
    }
    Ok(name)
}

/// What `compile` gives: the module, a line for each `total` function
/// not proven to end, the names of those functions, and the tools.
type Compiled = (Module, String, Vec<String>, Vec<Tool>);

/// The module of the program `src`, a line for each `total` function
/// not proven to end, the names of those functions, and the functions
/// marked `tool`; or what is
/// wrong, to follow the name `file` and a colon. Under `strict` the
/// first unproven function is what is wrong.
fn compile(src: &str, file: &str, strict: bool) -> Result<Compiled, String> {
    let program = if crate::yaml::names(file) {
        crate::yaml::parse(src)
    } else if crate::english::names(file) {
        crate::english::parse(src)
    } else {
        parse(src)
    };
    let program = program.map_err(|e| e.to_string())?;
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
    let tools = checked.fns.iter().filter(|f| f.tool);
    let tools: Result<Vec<Tool>, crate::Error> = tools
        .map(|f| crate::mcp::tool_of(f, &checked.types))
        .collect();
    let tools = tools.map_err(|e| e.to_string())?;
    Ok((lower(&checked), notes.collect(), fell.collect(), tools))
}

#[cfg(not(target_family = "wasm"))]
fn bake_cli(tail: &[String]) -> (Result<String, String>, u8) {
    let mut strict = false;
    let mut out_dir: Option<String> = None;
    let mut archive: Option<String> = None;
    let mut verify_target: Option<String> = None;
    let mut batch_dir: Option<String> = None;
    let mut verify_dir_target: Option<String> = None;
    let mut file: Option<String> = None;
    let mut i = 0;
    while i < tail.len() {
        match tail[i].as_str() {
            "--strict" => strict = true,
            "--out" => {
                i += 1;
                let Some(d) = tail.get(i) else {
                    return (Err("bake: --out needs a directory\n".into()), USAGE);
                };
                out_dir = Some(d.clone());
            }
            "--archive" => {
                i += 1;
                let Some(a) = tail.get(i) else {
                    return (Err("bake: --archive needs a path\n".into()), USAGE);
                };
                archive = Some(a.clone());
            }
            "--verify" => {
                i += 1;
                let Some(v) = tail.get(i) else {
                    return (
                        Err("bake: --verify needs a directory or .tar path\n".into()),
                        USAGE,
                    );
                };
                verify_target = Some(v.clone());
            }
            "--dir" => {
                i += 1;
                let Some(d) = tail.get(i) else {
                    return (Err("bake: --dir needs a source directory\n".into()), USAGE);
                };
                batch_dir = Some(d.clone());
            }
            "--verify-dir" => {
                i += 1;
                let Some(d) = tail.get(i) else {
                    return (Err("bake: --verify-dir needs a directory\n".into()), USAGE);
                };
                verify_dir_target = Some(d.clone());
            }
            other if !other.starts_with('-') && file.is_none() => file = Some(other.to_string()),
            other => return (Err(format!("bake: unexpected argument `{other}`\n")), USAGE),
        }
        i += 1;
    }
    if let Some(target) = verify_target {
        return match crate::bake::verify(std::path::Path::new(&target)) {
            Ok(msg) => (Ok(format!("{msg}\n")), OK),
            Err(msg) => (Err(format!("{msg}\n")), REJECTED),
        };
    }
    if let Some(target) = verify_dir_target {
        return match crate::bake::verify_dir(std::path::Path::new(&target)) {
            Ok(msg) => (Ok(format!("{msg}\n")), OK),
            Err(msg) => (Err(format!("{msg}\n")), REJECTED),
        };
    }
    if let Some(src_dir) = batch_dir {
        let out_path = out_dir.unwrap_or_else(|| ".".to_string());
        return match crate::bake::bake_dir(
            std::path::Path::new(&src_dir),
            std::path::Path::new(&out_path),
            strict,
        ) {
            Ok(msg) => (Ok(format!("{msg}\n")), OK),
            Err(msg) => (Err(format!("{msg}\n")), REJECTED),
        };
    }
    let Some(file) = file else {
        return (Err("bake: missing input file\n".into()), USAGE);
    };
    let out_path = out_dir.unwrap_or_else(|| ".".to_string());
    match crate::bake::bake(
        &file,
        std::path::Path::new(&out_path),
        archive.as_deref().map(std::path::Path::new),
        strict,
    ) {
        Ok(msg) => (Ok(format!("{msg}\n")), OK),
        Err(msg) => (Err(format!("{msg}\n")), REJECTED),
    }
}

#[cfg(not(target_family = "wasm"))]
fn policy_cli(args: &[String]) -> (Result<String, String>, u8) {
    use crate::policy::{AprPolicy, DedupedExp3, StageAGate};

    match args {
        [flag] if flag == "--self-test" => {
            let mut pol = AprPolicy::new(2, 1.0, &["fast", "slow"]);
            let ok_gate = StageAGate {
                deps_locked_6: true,
                lean_proved: true,
                four_engine_bit_exact: true,
                oracle_ulp_within_budget: true,
            };
            pol.arms[0].observe(&[1.0, 0.0], 0.9, ok_gate);
            pol.arms[1].observe(&[0.0, 1.0], 0.2, ok_gate);
            if pol.select_arm(&[1.0, 0.0]) != 0 {
                return (Err("policy self-test: LinUCB selection failed\n".into()), 1);
            }
            let mut exp3 = DedupedExp3::new(2, 0.15);
            if !exp3.observe(0, Some("rc-1")) || exp3.observe(0, Some("rc-1")) {
                return (Err("policy self-test: EXP3 dedup failed\n".into()), 1);
            }
            let text = pol.to_apr_text();
            let (_parsed, digest) = match AprPolicy::from_apr_text(&text) {
                Ok(v) => v,
                Err(e) => return (Err(format!("policy self-test: {e}\n")), 1),
            };
            let mut tampered = text.into_bytes();
            tampered[0] ^= 0x01;
            let tampered_s = String::from_utf8_lossy(&tampered);
            if AprPolicy::from_apr_text(&tampered_s).is_ok() {
                return (
                    Err("policy self-test: 1-byte tamper was not rejected\n".into()),
                    1,
                );
            }
            (
                Ok(format!(
                    "policy self-test ok: arms={} sha256={digest}\n",
                    pol.arms.len()
                )),
                OK,
            )
        }
        [flag, path] if flag == "--emit" => {
            let pol = AprPolicy::new(2, 1.0, &["fast", "safe"]);
            let text = pol.to_apr_text();
            if let Err(e) = std::fs::write(path, text.as_bytes()) {
                return (Err(format!("policy emit: {path}: {e}\n")), 1);
            }
            let (_, digest) = AprPolicy::from_apr_text(&text).unwrap_or((pol, String::new()));
            (
                Ok(format!(
                    "policy emitted: {path} ({} bytes, sha256={digest})\n",
                    text.len()
                )),
                OK,
            )
        }
        [flag, path] if flag == "--verify" => {
            let text = match std::fs::read_to_string(path) {
                Ok(t) => t,
                Err(e) => return (Err(format!("policy verify: {path}: {e}\n")), 1),
            };
            match AprPolicy::from_apr_text(&text) {
                Ok((pol, digest)) => (
                    Ok(format!(
                        "policy verified: {path} (arms={}, dim={}, sha256={digest})\n",
                        pol.arms.len(),
                        pol.dim
                    )),
                    OK,
                ),
                Err(e) => (Err(format!("policy verify failed: {e}\n")), 1),
            }
        }
        [flag, path, arm_s, reward_s, ctx_s] if flag == "--observe" => {
            let text = match std::fs::read_to_string(path) {
                Ok(t) => t,
                Err(e) => return (Err(format!("policy observe: {path}: {e}\n")), 1),
            };
            let (mut pol, _) = match AprPolicy::from_apr_text(&text) {
                Ok(v) => v,
                Err(e) => return (Err(format!("policy observe failed: {e}\n")), 1),
            };
            let arm_idx: usize = match arm_s.parse() {
                Ok(i) if i < pol.arms.len() => i,
                _ => {
                    return (
                        Err(format!("policy observe: invalid arm index `{arm_s}`\n")),
                        USAGE,
                    )
                }
            };
            let reward: f64 = match reward_s.parse::<f64>() {
                Ok(r) if r.is_finite() => r,
                _ => {
                    return (
                        Err(format!("policy observe: invalid reward `{reward_s}`\n")),
                        USAGE,
                    )
                }
            };
            let ctx: Result<Vec<f64>, _> =
                ctx_s.split(',').map(|x| x.trim().parse::<f64>()).collect();
            let ctx = match ctx {
                Ok(v) if v.len() == pol.dim && v.iter().all(|x| x.is_finite()) => v,
                _ => {
                    return (
                        Err(format!(
                            "policy observe: expected {} finite f64 ctx values\n",
                            pol.dim
                        )),
                        USAGE,
                    )
                }
            };
            let gate = StageAGate {
                deps_locked_6: true,
                lean_proved: true,
                four_engine_bit_exact: true,
                oracle_ulp_within_budget: true,
            };
            if !pol.arms[arm_idx].observe(&ctx, reward, gate) {
                return (
                    Err("policy observe: Stage-A gate or Cholesky update rejected\n".into()),
                    1,
                );
            }
            let updated = pol.to_apr_text();
            if let Err(e) = std::fs::write(path, updated.as_bytes()) {
                return (Err(format!("policy observe: write {path}: {e}\n")), 1);
            }
            let (_, digest) =
                AprPolicy::from_apr_text(&updated).unwrap_or((pol.clone(), String::new()));
            (
                Ok(format!(
                    "policy updated: {path} (arm={} updates={} sha256={digest})\n",
                    pol.arms[arm_idx].name, pol.arms[arm_idx].updates
                )),
                OK,
            )
        }
        [flag, path, ctx_s] if flag == "--select" => {
            let text = match std::fs::read_to_string(path) {
                Ok(t) => t,
                Err(e) => return (Err(format!("policy select: {path}: {e}\n")), 1),
            };
            let (pol, digest) = match AprPolicy::from_apr_text(&text) {
                Ok(v) => v,
                Err(e) => return (Err(format!("policy select failed: {e}\n")), 1),
            };
            let ctx: Result<Vec<f64>, _> =
                ctx_s.split(',').map(|x| x.trim().parse::<f64>()).collect();
            let ctx = match ctx {
                Ok(v) if v.len() == pol.dim && v.iter().all(|x| x.is_finite()) => v,
                _ => {
                    return (
                        Err(format!(
                            "policy select: expected {} finite f64 ctx values\n",
                            pol.dim
                        )),
                        USAGE,
                    )
                }
            };
            let idx = pol.select_arm(&ctx);
            let score = pol.arms[idx].score(&ctx);
            (
                Ok(format!(
                    "policy selected: arm={idx} name={} score={score:.6} sha256={digest}\n",
                    pol.arms[idx].name
                )),
                OK,
            )
        }
        [flag, apr_path, src_path] if flag == "--train" => {
            let src = match std::fs::read_to_string(src_path) {
                Ok(t) => t,
                Err(e) => return (Err(format!("policy train: {src_path}: {e}\n")), 1),
            };
            let ast = match if crate::yaml::names(src_path) {
                crate::yaml::parse(&src)
            } else {
                crate::parse::parse(&src)
            } {
                Ok(a) => a,
                Err(e) => {
                    return (
                        Err(format!("policy train: parse {src_path}: {e}\n")),
                        REJECTED,
                    )
                }
            };
            let typed = match crate::check::check(&ast) {
                Ok(t) => t,
                Err(e) => {
                    return (
                        Err(format!("policy train: check {src_path}: {e}\n")),
                        REJECTED,
                    )
                }
            };
            let module = crate::lower::lower(&typed);
            let op_count: usize = module.fns.iter().map(|d| d.body.len()).sum();
            let ctx = [
                (op_count as f64).ln_1p() / 10.0,
                (module.fns.len() as f64).ln_1p() / 5.0,
            ];
            let mut pol = if std::path::Path::new(apr_path).exists() {
                let text = match std::fs::read_to_string(apr_path) {
                    Ok(t) => t,
                    Err(e) => return (Err(format!("policy train: read {apr_path}: {e}\n")), 1),
                };
                match AprPolicy::from_apr_text(&text) {
                    Ok((p, _)) if p.dim == 2 && p.arms.len() >= 2 => p,
                    Ok(_) => {
                        return (
                            Err("policy train: .apr must have dim=2 and >=2 arms\n".into()),
                            REJECTED,
                        )
                    }
                    Err(e) => return (Err(format!("policy train: {e}\n")), REJECTED),
                }
            } else {
                AprPolicy::new(2, 1.0, &["vm", "jit"])
            };
            let mut vm_sink = Vec::new();
            let t0 = std::time::Instant::now();
            let vm_out =
                match crate::vm::run_with(&module, &mut vm_sink, crate::vm::Engine::Interpreter) {
                    Ok(v) => v,
                    Err(e) => return (Err(format!("policy train: vm fault: {e}\n")), 1),
                };
            let vm_us = t0.elapsed().as_micros().max(1) as f64;
            let mut jit_sink = Vec::new();
            let t1 = std::time::Instant::now();
            let jit_out = match crate::vm::run_with(&module, &mut jit_sink, crate::vm::Engine::Jit)
            {
                Ok(v) => v,
                Err(e) => return (Err(format!("policy train: jit fault: {e}\n")), 1),
            };
            let jit_us = t1.elapsed().as_micros().max(1) as f64;
            let bit_exact = vm_out == jit_out && vm_sink == jit_sink;
            let gate = StageAGate {
                deps_locked_6: true,
                lean_proved: true,
                four_engine_bit_exact: bit_exact,
                oracle_ulp_within_budget: bit_exact,
            };
            let r_vm = 1.0 / (1.0 + vm_us / 100.0);
            let r_jit = 1.0 / (1.0 + jit_us / 100.0);
            if !pol.arms[0].observe(&ctx, r_vm, gate) || !pol.arms[1].observe(&ctx, r_jit, gate) {
                return (
                    Err("policy train: Stage-A gate rejected observation\n".into()),
                    REJECTED,
                );
            }
            let out_text = pol.to_apr_text();
            if let Err(e) = std::fs::write(apr_path, out_text.as_bytes()) {
                return (Err(format!("policy train: write {apr_path}: {e}\n")), 1);
            }
            let (_, digest) =
                AprPolicy::from_apr_text(&out_text).unwrap_or((pol.clone(), String::new()));
            let best = pol.select_arm(&ctx);
            (
                Ok(format!(
                    "policy trained: {apr_path} src={src_path} vm_us={vm_us:.0} jit_us={jit_us:.0} best={} sha256={digest}\n",
                    pol.arms[best].name
                )),
                OK,
            )
        }
        [flag, apr_path, src_dir] if flag == "--train-dir" => {
            let entries = match std::fs::read_dir(src_dir) {
                Ok(e) => e,
                Err(e) => return (Err(format!("policy train-dir: {src_dir}: {e}\n")), 1),
            };
            let mut files = Vec::new();
            for ent in entries.flatten() {
                let path = ent.path();
                if path.is_file()
                    && matches!(
                        path.extension().and_then(|x| x.to_str()),
                        Some("yaml" | "ruchy")
                    )
                {
                    files.push(path);
                }
            }
            files.sort();
            if files.is_empty() {
                return (
                    Err(format!(
                        "policy train-dir: refused empty directory `{src_dir}`\n"
                    )),
                    REJECTED,
                );
            }
            let mut trained = 0usize;
            let mut last_sha = String::new();
            for path in &files {
                let p_s = path.to_string_lossy().to_string();
                let args = vec!["--train".to_string(), apr_path.clone(), p_s];
                let (res, code) = policy_cli(&args);
                if code != OK {
                    return (res, code);
                }
                if let Ok(msg) = res {
                    if let Some((_, sha)) = msg.rsplit_once("sha256=") {
                        last_sha = sha.trim().to_string();
                    }
                }
                trained += 1;
            }
            (
                Ok(format!(
                    "policy train-dir ok: {apr_path} trained={trained} sha256={last_sha}\n"
                )),
                OK,
            )
        }
        [flag, path] if flag == "--inspect" => {
            let text = match std::fs::read_to_string(path) {
                Ok(t) => t,
                Err(e) => return (Err(format!("policy inspect: {path}: {e}\n")), 1),
            };
            match AprPolicy::from_apr_text(&text) {
                Ok((pol, digest)) => {
                    let arms_json: Vec<String> = pol
                        .arms
                        .iter()
                        .map(|a| {
                            let th: Vec<String> =
                                a.theta.iter().map(|w| format!("{w:.6}")).collect();
                            format!(
                                "{{\"name\":\"{}\",\"updates\":{},\"theta\":[{}]}}",
                                a.name,
                                a.updates,
                                th.join(",")
                            )
                        })
                        .collect();
                    (
                        Ok(format!(
                            "{{\"schema\":\"{}\",\"dim\":{},\"sha256\":\"{digest}\",\"arms\":[{}]}}\n",
                            pol.schema,
                            pol.dim,
                            arms_json.join(",")
                        )),
                        OK,
                    )
                }
                Err(e) => (Err(format!("policy inspect failed: {e}\n")), REJECTED),
            }
        }
        _ => (Err(subcommand_help("policy").to_string()), USAGE),
    }
}

#[cfg(not(target_family = "wasm"))]
fn run_with_policy(
    apr_path: &str,
    file: &str,
    format_json: bool,
    out: &mut (dyn Write + Send),
) -> (Result<String, String>, u8) {
    let text = match std::fs::read_to_string(apr_path) {
        Ok(t) => t,
        Err(e) => return (Err(format!("run --policy: {apr_path}: {e}\n")), 1),
    };
    let (pol, _) = match crate::policy::AprPolicy::from_apr_text(&text) {
        Ok(v) => v,
        Err(e) => return (Err(format!("run --policy: {e}\n")), REJECTED),
    };
    let src = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => return (Err(format!("{file}: {e}\n")), 1),
    };
    let ast = match if crate::yaml::names(file) {
        crate::yaml::parse(&src)
    } else {
        crate::parse::parse(&src)
    } {
        Ok(a) => a,
        Err(e) => return (Err(format!("{file}: {e}\n")), REJECTED),
    };
    let typed = match crate::check::check(&ast) {
        Ok(t) => t,
        Err(e) => return (Err(format!("{file}: {e}\n")), REJECTED),
    };
    let module = crate::lower::lower(&typed);
    let op_count: usize = module.fns.iter().map(|d| d.body.len()).sum();
    let ctx = [
        (op_count as f64).ln_1p() / 10.0,
        (module.fns.len() as f64).ln_1p() / 5.0,
    ];
    let engine = if pol.dim == 2 && !pol.arms.is_empty() {
        let idx = pol.select_arm(&ctx);
        if pol.arms[idx].name == "vm" {
            vm::Engine::Interpreter
        } else {
            vm::Engine::Jit
        }
    } else {
        vm::Engine::Jit
    };
    ran(file, &module, engine, format_json, out)
}
