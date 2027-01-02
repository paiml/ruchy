//! The `io` built-ins: files, and the standard output.
//!
//! Each gives a `Result`, and what the system refuses is an `IoError`:
//! `NotFound`, `Denied`, `NotText` for a file that is not UTF-8, and
//! `IoFailed` for everything else.

use crate::aprender::{bad, err, variant, OK};
use crate::code::Prim;
use crate::value::Value;
use crate::vm::Fault;
use std::io::{Error, ErrorKind};
use std::rc::Rc;

/// The variants of `IoError`, by index.
pub(crate) const NOT_FOUND: u32 = 0;
pub(crate) const DENIED: u32 = 1;
pub(crate) const NOT_TEXT: u32 = 2;
pub(crate) const IO_FAILED: u32 = 3;

/// Where `print` writes.
pub(crate) type Out<'a> = &'a (dyn Fn(&[u8]) -> Result<(), Error> + Sync);

/// Runs the built-in `prim` if it is one of the `io` functions. `args`
/// has as many values as the built-in takes.
pub(crate) fn call(
    prim: Prim,
    args: &[Value],
    cli_args: &[String],
    out: Out,
) -> Option<Result<Value, Fault>> {
    Some(match prim {
        Prim::ReadFile | Prim::SecretFile => read_file(&args[0]),
        Prim::SecretMatches => matches(&args[0], &args[1]),
        Prim::SecretEnv => secret_env(&args[0]),
        Prim::EnvVar => public_env(&args[0]),
        Prim::Args => cli_args_val(&args[0], cli_args),
        Prim::ReadStdin => read_stdin(&args[0]),
        Prim::ReadTtySecret => read_tty_secret(&args[0]),
        Prim::WriteFile => write_file(&args[0], &args[1]),
        Prim::AppendFile => append_file(&args[0], &args[1]),
        Prim::RemoveFile => remove_file(&args[0]),
        Prim::PathExists
        | Prim::IsFile
        | Prim::IsDir
        | Prim::ListDir
        | Prim::MkdirP
        | Prim::Cwd
        | Prim::Realpath
        | Prim::MktempDir
        | Prim::RemoveTempDir
        | Prim::FileSize
        | Prim::IsSymlink
        | Prim::IsExecutable
        | Prim::ChmodMode
        | Prim::CopyFile
        | Prim::RenameFile
        | Prim::WalkDir => return crate::fs_prims::call(prim, args),
        Prim::NowEpochMs
        | Prim::NowUtcIso
        | Prim::NowMonotonicMs
        | Prim::SleepMs
        | Prim::Sha256File => return crate::time_hash_prims::call(prim, args),
        Prim::Exit => exit(&args[0]),
        Prim::Print => print(&args[0], out),
        Prim::Eprint => eprint(&args[0]),
        Prim::Exec => crate::proc::exec(&args[0], &args[1]),
        Prim::ExecOk => crate::proc::exec_ok(&args[0], &args[1]),
        Prim::Pipe => crate::proc::pipe(&args[0], &args[1], &args[2], &args[3]),
        Prim::ExecTimeout => crate::proc::exec_timeout(&args[0], &args[1], &args[2]),
        Prim::ExecWith => {
            crate::proc::exec_with(&args[0], &args[1], &args[2], &args[3], None, &args[4])
        }
        Prim::ExecWithSecrets => crate::proc::exec_with(
            &args[0],
            &args[1],
            &args[2],
            &args[3],
            Some(&args[4]),
            &args[5],
        ),
        _ => return None,
    })
}

pub(crate) fn text(v: &Value) -> Result<&str, Fault> {
    match v {
        Value::Str(s) => Ok(s),
        _ => Err(bad("an `io` built-in given a value that is not a Str")),
    }
}

/// What a built-in gives for an error of the system.
pub(crate) fn refused(e: &Error) -> Result<Value, Fault> {
    let index = match e.kind() {
        ErrorKind::NotFound => NOT_FOUND,
        ErrorKind::PermissionDenied => DENIED,
        ErrorKind::InvalidData => NOT_TEXT,
        ErrorKind::OutOfMemory => return Err(Fault::Memory),
        _ => IO_FAILED,
    };
    Ok(err(index, Vec::new()))
}

fn ok_count(bytes: usize) -> Value {
    variant(OK, vec![Value::Nat(bytes as u64)])
}

/// `read_file path`: the whole file as a `Str`.
fn read_file(path: &Value) -> Result<Value, Fault> {
    let bytes = match std::fs::read(text(path)?) {
        Ok(bytes) => bytes,
        Err(e) => return refused(&e),
    };
    match String::from_utf8(bytes) {
        Ok(s) => Ok(variant(OK, vec![Value::Str(Rc::from(s))])),
        Err(_) => Ok(err(NOT_TEXT, Vec::new())),
    }
}

/// Substrings that mark an environment variable name as secret.
/// Public `env_var` refuses any name whose uppercase form contains one of these
/// before reading the environment; callers must use `secret_env` instead.
const SECRET_ENV_TOKENS: [&str; 17] = [
    "TOKEN",
    "SECRET",
    "KEY",
    "PASSWORD",
    "PASSWD",
    "PASSPHRASE",
    "CREDENTIAL",
    "CREDS",
    "AUTH",
    "BEARER",
    "COOKIE",
    "JWT",
    "WEBHOOK",
    "_PASS",
    "_PWD",
    "DATABASE_URL",
    "PRIVATE",
];

/// Whether `name` looks like a secret environment variable.
pub(crate) fn is_secret_env_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    SECRET_ENV_TOKENS.iter().any(|word| upper.contains(word))
}

/// `env_var name`: a public variable of the environment. Refuses secret-looking
/// names with `Denied` before consulting `std::env::var_os`.
fn public_env(name: &Value) -> Result<Value, Fault> {
    let name = text(name)?;
    if is_secret_env_name(name) {
        return Ok(err(DENIED, Vec::new()));
    }
    Ok(match env(name) {
        Ok(value) => variant(OK, vec![Value::Str(Rc::from(value))]),
        Err(index) => err(index, Vec::new()),
    })
}

/// `args ()`: the command-line arguments passed to the program.
fn cli_args_val(unit: &Value, cli_args: &[String]) -> Result<Value, Fault> {
    match unit {
        Value::Agg(items) if items.is_empty() => {
            let items = cli_args
                .iter()
                .map(|s| Value::Str(Rc::from(s.as_str())))
                .collect();
            Ok(variant(OK, vec![Value::agg(items)]))
        }
        _ => Err(bad("`args` given a value that is not ()")),
    }
}

/// `secret_env name`: the variable `name` of the environment.
/// `NotFound` when it is not set, `NotText` when it is not UTF-8.
fn secret_env(name: &Value) -> Result<Value, Fault> {
    Ok(match env(text(name)?) {
        Ok(value) => variant(OK, vec![Value::Str(Rc::from(value))]),
        Err(index) => err(index, Vec::new()),
    })
}

/// The variable `name` of the environment, or the index of the
/// `IoError`. The server reads the token it asks for with this too.
pub(crate) fn env(name: &str) -> Result<String, u32> {
    // The standard library panics on a name it cannot look up.
    if name.is_empty() || name.contains(['=', '\0']) {
        return Err(NOT_FOUND);
    }
    match std::env::var_os(name).map(std::ffi::OsString::into_string) {
        None => Err(NOT_FOUND),
        Some(Err(_)) => Err(NOT_TEXT),
        Some(Ok(value)) => Ok(value),
    }
}

/// `secret.matches secret public`: whether the two texts are the same.
///
/// Every byte of `public` is compared, whatever the earlier ones gave,
/// so the time taken follows the length of `public` and not where the
/// two differ. `black_box` asks the compiler to keep it so; nothing
/// here measures that it does.
fn matches(secret: &Value, public: &Value) -> Result<Value, Fault> {
    Ok(Value::Bool(same(
        text(secret)?.as_bytes(),
        text(public)?.as_bytes(),
    )))
}

pub(crate) fn same(secret: &[u8], public: &[u8]) -> bool {
    use std::hint::black_box;
    let mut differ = u8::from(secret.len() != public.len());
    for (i, byte) in public.iter().enumerate() {
        // A secret of another length is read round and round: the
        // answer is already no.
        let other = if secret.is_empty() {
            0
        } else {
            secret[i % secret.len()]
        };
        differ = black_box(differ | (byte ^ other));
    }
    black_box(differ) == 0
}

/// `write_file path text`: makes the file hold `text` and nothing else,
/// and gives the number of bytes written.
fn write_file(path: &Value, contents: &Value) -> Result<Value, Fault> {
    let (path, contents) = (text(path)?, text(contents)?);
    match std::fs::write(path, contents) {
        Ok(()) => Ok(ok_count(contents.len())),
        Err(e) => refused(&e),
    }
}

/// `append_file path text`: appends `text` to the file (creating it if
/// missing), and gives the number of bytes written.
fn append_file(path: &Value, contents: &Value) -> Result<Value, Fault> {
    use std::io::Write;
    let (path, contents) = (text(path)?, text(contents)?);
    match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(contents.as_bytes()))
    {
        Ok(()) => Ok(ok_count(contents.len())),
        Err(e) => refused(&e),
    }
}

/// Whether `path` is safe to pass to `std::fs::remove_file`: non-empty, not
/// `"/"` or `"."`, no NUL byte, no trailing slash or `.` segment, at least one
/// normal component, and no `..` traversal component.
fn safe_remove_path(path: &str) -> bool {
    use std::path::{Component, Path};
    if path.is_empty()
        || path == "."
        || path.contains('\0')
        || path.ends_with(['/', '\\'])
        || path.ends_with("/.")
        || path.ends_with("\\.")
    {
        return false;
    }
    let mut normal = false;
    for c in Path::new(path).components() {
        match c {
            Component::ParentDir => return false,
            Component::Normal(_) => normal = true,
            _ => {}
        }
    }
    normal
}

/// `remove_file path`: removes the file at `path`, refusing unsafe paths
/// with `Err Denied`.
fn remove_file(path: &Value) -> Result<Value, Fault> {
    let path = text(path)?;
    if !safe_remove_path(path) {
        return Ok(err(DENIED, Vec::new()));
    }
    match std::fs::remove_file(path) {
        Ok(()) => Ok(variant(OK, vec![Value::agg(Vec::new())])),
        Err(e) => refused(&e),
    }
}

/// `exit code`: stops the program with status `code` in `0..=255`.
/// Negative codes (such as `-1` from a signal-terminated child) fail closed
/// as `1` rather than clamping to `0`; codes above `255` clamp to `255`.
fn exit(code: &Value) -> Result<Value, Fault> {
    match code {
        Value::Int(n) => {
            let status = if *n < 0 { 1 } else { (*n).min(255) as u8 };
            Err(Fault::Exit(status))
        }
        _ => Err(bad("`exit` given a value that is not an Int")),
    }
}

/// `print text`: writes `text` and a newline to the standard output,
/// and gives the number of bytes written.
fn print(line: &Value, out: Out) -> Result<Value, Fault> {
    let line = text(line)?;
    match out(line.as_bytes()).and_then(|()| out(b"\n")) {
        Ok(()) => Ok(ok_count(line.len().saturating_add(1))),
        Err(e) => refused(&e),
    }
}

/// `eprint text`: writes `text` and a newline to the standard error,
/// flushes it, and gives the number of bytes written.
fn eprint(line: &Value) -> Result<Value, Fault> {
    use std::io::Write;
    let line = text(line)?;
    let mut err = std::io::stderr().lock();
    let done = err
        .write_all(line.as_bytes())
        .and_then(|()| err.write_all(b"\n"))
        .and_then(|()| err.flush());
    match done {
        Ok(()) => Ok(ok_count(line.len().saturating_add(1))),
        Err(e) => refused(&e),
    }
}

const MAX_STDIN_BYTES: u64 = 16 * 1024 * 1024;
const MAX_TTY_SECRET_BYTES: usize = 64 * 1024;

/// `read_stdin ()`: reads standard input as UTF-8 text, capped at 16 MiB.
fn read_stdin(unit: &Value) -> Result<Value, Fault> {
    use std::io::Read;
    match unit {
        Value::Agg(items) if items.is_empty() => {}
        _ => return Err(bad("`read_stdin` given a value that is not ()")),
    }
    let mut bytes = Vec::new();
    let stdin = std::io::stdin();
    if let Err(e) = stdin
        .lock()
        .take(MAX_STDIN_BYTES + 1)
        .read_to_end(&mut bytes)
    {
        return refused(&e);
    }
    if bytes.len() > MAX_STDIN_BYTES as usize {
        return Ok(err(IO_FAILED, Vec::new()));
    }
    match String::from_utf8(bytes) {
        Ok(s) => Ok(variant(OK, vec![Value::Str(Rc::from(s))])),
        Err(_) => Ok(err(NOT_TEXT, Vec::new())),
    }
}

#[cfg(unix)]
fn run_stty_mode(tty: &std::fs::File, mode: &str) -> Result<std::process::ExitStatus, Error> {
    use std::process::{Command, Stdio};
    let fd = tty.try_clone()?;
    let mut cmd = Command::new("stty");
    for (k, _) in std::env::vars_os() {
        if is_secret_env_name(&k.to_string_lossy()) {
            cmd.env_remove(k);
        }
    }
    cmd.arg(mode)
        .stdin(Stdio::from(fd))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
}

#[cfg(unix)]
fn read_tty_line(tty: &mut std::fs::File) -> Result<Result<Vec<u8>, u32>, Error> {
    use std::io::Read;
    let mut bytes = Vec::new();
    let mut buf = [0u8; 1];
    loop {
        match tty.read(&mut buf) {
            Ok(0) => return Ok(Ok(bytes)),
            Ok(_) if buf[0] == b'\n' => return Ok(Ok(bytes)),
            Ok(_) if bytes.len() >= MAX_TTY_SECRET_BYTES => return Ok(Err(IO_FAILED)),
            Ok(_) => bytes.push(buf[0]),
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
}

/// `read_tty_secret prompt`: reads a hidden line directly from `/dev/tty` with
/// echo disabled and returns it as a compile-time tainted `secret Str`.
/// Fails closed on non-Unix targets, when `/dev/tty` cannot be opened, or when
/// echo cannot be disabled — never falls back to stdin or cleartext echo.
fn read_tty_secret(prompt: &Value) -> Result<Value, Fault> {
    let prompt = text(prompt)?;
    #[cfg(not(unix))]
    {
        let _ = prompt;
        Ok(err(DENIED, Vec::new()))
    }
    #[cfg(unix)]
    {
        use std::fs::{File, OpenOptions};
        use std::io::Write;

        struct EchoGuard(File);
        impl Drop for EchoGuard {
            fn drop(&mut self) {
                let _ = run_stty_mode(&self.0, "echo");
            }
        }

        let mut tty = match OpenOptions::new().read(true).write(true).open("/dev/tty") {
            Ok(f) => f,
            Err(e) => return refused(&e),
        };
        if !prompt.is_empty() {
            if let Err(e) = tty.write_all(prompt.as_bytes()).and_then(|()| tty.flush()) {
                return refused(&e);
            }
        }
        let guard_fd = match tty.try_clone() {
            Ok(f) => f,
            Err(e) => return refused(&e),
        };
        match run_stty_mode(&tty, "-echo") {
            Ok(s) if s.success() => {}
            Ok(_) => return Ok(err(IO_FAILED, Vec::new())),
            Err(e) => return refused(&e),
        }
        let guard = EchoGuard(guard_fd);
        let line = read_tty_line(&mut tty);
        drop(guard);
        let _ = tty.write_all(b"\n").and_then(|()| tty.flush());
        let mut bytes = match line {
            Ok(Ok(b)) => b,
            Ok(Err(code)) => return Ok(err(code, Vec::new())),
            Err(e) => return refused(&e),
        };
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
        match String::from_utf8(bytes) {
            Ok(s) => Ok(variant(OK, vec![Value::Str(Rc::from(s))])),
            Err(_) => Ok(err(NOT_TEXT, Vec::new())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::equal;
    use std::sync::Mutex;

    fn s(text: &str) -> Value {
        Value::Str(Rc::from(text))
    }

    fn quiet(_: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn run(prim: Prim, args: &[Value]) -> Value {
        assert_eq!(args.len(), prim.arity());
        match call(prim, args, &[], &quiet) {
            Some(Ok(v)) => v,
            _ => panic!("no value"),
        }
    }

    #[track_caller]
    fn is(got: &Value, want: &Value) {
        assert_eq!(equal(got, want), Some(true));
    }

    fn no(index: u32) -> Value {
        err(index, Vec::new())
    }

    /// A path in a directory of this test's own.
    fn scratch(test: &str, file: &str) -> String {
        let dir = std::env::temp_dir().join(format!("ruchy-io-{}-{test}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(file).to_str().unwrap().to_string()
    }

    #[test]
    fn a_file_written_is_read_back() {
        let path = scratch("round", "a.txt");
        is(
            &run(Prim::WriteFile, &[s(&path), s("héllo\n")]),
            &ok_count(7),
        );
        is(
            &run(Prim::ReadFile, &[s(&path)]),
            &variant(OK, vec![s("héllo\n")]),
        );
        is(&run(Prim::WriteFile, &[s(&path), s("")]), &ok_count(0));
        is(&run(Prim::ReadFile, &[s(&path)]), &variant(OK, vec![s("")]));
    }

    #[test]
    fn a_variable_of_the_environment_is_read_or_is_not_there() {
        // `PATH` is set wherever cargo runs a test.
        let path = std::env::var("PATH").expect("PATH is set and is text");
        is(
            &run(Prim::SecretEnv, &[s("PATH")]),
            &variant(OK, vec![s(&path)]),
        );
        // Not set, and the names nothing can be set under.
        for name in ["RUCHY_TEST_NO_SUCH_VARIABLE", "", "A=B", "A\0B"] {
            is(&run(Prim::SecretEnv, &[s(name)]), &no(NOT_FOUND));
        }
    }

    #[test]
    fn what_the_system_refuses_is_an_io_error() {
        let missing = scratch("refused", "none.txt");
        is(&run(Prim::ReadFile, &[s(&missing)]), &no(NOT_FOUND));
        let inside = scratch("refused", "none/b.txt");
        is(&run(Prim::WriteFile, &[s(&inside), s("x")]), &no(NOT_FOUND));
        let binary = scratch("refused", "bytes");
        std::fs::write(&binary, [0xFF, 0xFE]).unwrap();
        is(&run(Prim::ReadFile, &[s(&binary)]), &no(NOT_TEXT));
        // A path cannot hold a NUL.
        is(&run(Prim::ReadFile, &[s("a\0b")]), &no(IO_FAILED));
        let of = |kind: ErrorKind| refused(&Error::from(kind));
        is(
            &of(ErrorKind::PermissionDenied).unwrap_or(s("")),
            &no(DENIED),
        );
        is(&of(ErrorKind::InvalidData).unwrap_or(s("")), &no(NOT_TEXT));
        is(&of(ErrorKind::BrokenPipe).unwrap_or(s("")), &no(IO_FAILED));
        assert!(matches!(of(ErrorKind::OutOfMemory), Err(Fault::Memory)));
    }

    #[test]
    fn a_secret_matches_only_the_same_text() {
        let yes = |a: &str, b: &str| {
            let got = run(Prim::SecretMatches, &[s(a), s(b)]);
            equal(&got, &Value::Bool(true)) == Some(true)
        };
        assert!(yes("", ""));
        assert!(yes("abc", "abc"));
        assert!(yes("tøken", "tøken"));
        // Another byte at each place in turn, and each other length.
        for (secret, public) in [
            ("abc", "xbc"),
            ("abc", "axc"),
            ("abc", "abx"),
            ("abc", ""),
            ("", "abc"),
            ("abc", "ab"),
            ("abc", "abcd"),
            // The secret read round again gives the same bytes.
            ("ab", "abab"),
            ("abab", "ab"),
            ("a", "aaa"),
            ("\0", ""),
            ("", "\0"),
        ] {
            assert!(!yes(secret, public), "{secret:?} {public:?}");
        }
    }

    #[test]
    fn a_secret_file_is_read_as_a_file_is() {
        let path = scratch("secret", "a.txt");
        std::fs::write(&path, "tok").unwrap();
        is(
            &run(Prim::SecretFile, &[s(&path)]),
            &variant(OK, vec![s("tok")]),
        );
        std::fs::remove_file(&path).unwrap();
        is(&run(Prim::SecretFile, &[s(&path)]), &no(NOT_FOUND));
    }

    #[test]
    fn public_env_refuses_secret_names_and_reads_public_ones() {
        let path = std::env::var("PATH").expect("PATH is set and is text");
        is(
            &run(Prim::EnvVar, &[s("PATH")]),
            &variant(OK, vec![s(&path)]),
        );
        for name in ["RUCHY_TEST_NO_SUCH_VARIABLE", "", "A=B", "A\0B"] {
            is(&run(Prim::EnvVar, &[s(name)]), &no(NOT_FOUND));
        }
        for secret in [
            "GITHUB_TOKEN",
            "github_token",
            "API_SECRET_KEY",
            "MY_SECRET",
            "SSH_KEY",
            "DB_PASSWORD",
            "USER_PASSWD",
            "GPG_PASSPHRASE",
            "GCP_CREDENTIAL_FILE",
            "AWS_CREDS",
            "OAUTH_CLIENT",
            "API_BEARER",
            "SESSION_COOKIE",
            "APP_JWT",
            "SLACK_WEBHOOK",
            "DB_PASS",
            "ADMIN_PWD",
            "DATABASE_URL",
            "TLS_PRIVATE_PEM",
            "my_Jwt_Val",
        ] {
            is(&run(Prim::EnvVar, &[s(secret)]), &no(DENIED));
        }
    }

    #[test]
    fn args_returns_cli_arguments() {
        let unit = Value::agg(Vec::new());
        let got = call(
            Prim::Args,
            std::slice::from_ref(&unit),
            &["alpha".to_string(), "beta".to_string()],
            &quiet,
        )
        .unwrap()
        .ok()
        .unwrap();
        is(
            &got,
            &variant(OK, vec![Value::agg(vec![s("alpha"), s("beta")])]),
        );
        is(
            &run(Prim::Args, &[unit]),
            &variant(OK, vec![Value::agg(Vec::new())]),
        );
    }

    #[test]
    fn print_writes_the_line_and_counts_it() {
        let seen = Mutex::new(Vec::new());
        let keep = |bytes: &[u8]| {
            seen.lock().unwrap().extend_from_slice(bytes);
            Ok(())
        };
        let got = call(Prim::Print, &[s("hi")], &[], &keep)
            .unwrap()
            .ok()
            .unwrap();
        is(&got, &ok_count(3));
        assert_eq!(*seen.lock().unwrap(), b"hi\n");
        let closed = |_: &[u8]| Err(Error::from(ErrorKind::BrokenPipe));
        let got = call(Prim::Print, &[s("hi")], &[], &closed)
            .unwrap()
            .ok()
            .unwrap();
        is(&got, &no(IO_FAILED));
    }

    #[test]
    fn a_value_of_the_wrong_kind_is_an_internal_fault() {
        let n = Value::Nat(0);
        let internal = |prim, args: &[Value]| {
            assert!(matches!(
                call(prim, args, &[], &quiet),
                Some(Err(Fault::Internal(_)))
            ));
        };
        internal(Prim::ReadFile, std::slice::from_ref(&n));
        internal(Prim::SecretFile, std::slice::from_ref(&n));
        internal(Prim::SecretMatches, &[n.clone(), s("x")]);
        internal(Prim::SecretMatches, &[s("x"), n.clone()]);
        internal(Prim::SecretEnv, std::slice::from_ref(&n));
        internal(Prim::EnvVar, std::slice::from_ref(&n));
        internal(Prim::Args, std::slice::from_ref(&n));
        internal(Prim::ReadStdin, std::slice::from_ref(&n));
        internal(Prim::ReadTtySecret, std::slice::from_ref(&n));
        internal(Prim::WriteFile, &[n.clone(), s("x")]);
        internal(Prim::WriteFile, &[s("x"), n.clone()]);
        internal(Prim::AppendFile, &[n.clone(), s("x")]);
        internal(Prim::AppendFile, &[s("x"), n.clone()]);
        internal(Prim::RemoveFile, std::slice::from_ref(&n));
        internal(Prim::Exit, std::slice::from_ref(&n));
        internal(Prim::Print, std::slice::from_ref(&n));
        internal(Prim::Eprint, std::slice::from_ref(&n));
        assert!(call(Prim::Sum, &[n], &[], &quiet).is_none());
    }

    #[test]
    fn eprint_writes_and_returns_byte_count() {
        let got = call(Prim::Eprint, &[s("hi")], &[], &quiet)
            .unwrap()
            .ok()
            .unwrap();
        is(&got, &ok_count(3));
    }
}
