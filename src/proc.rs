//! Direct-process `exec` built-ins: `exec`, `exec_ok`, `pipe`, and `exec_timeout`.
//!
//! Each spawns OS processes directly via `std::process::Command` without
//! invoking a shell, scrubbing secret-named environment variables before
//! spawning. Errors map to `IoError` (`NotFound`, `Denied`, `NotText`,
//! `IoFailed`), and `OutOfMemory` surfaces as `Fault::Memory`.

use crate::aprender::{bad, err, variant, OK};
use crate::io::{refused, text, DENIED, IO_FAILED, NOT_TEXT};
use crate::value::Value;
use crate::vm::Fault;
use std::io::{Error, ErrorKind, Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::rc::Rc;
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

type DrainHandle = JoinHandle<Result<Vec<u8>, Error>>;

const MAX_PROC_OUTPUT: u64 = 16 * 1024 * 1024;

fn scrub_secret_env(cmd: &mut Command) {
    for (k, _) in std::env::vars_os() {
        if crate::io::is_secret_env_name(&k.to_string_lossy()) {
            cmd.env_remove(k);
        }
    }
}

fn str_vec(v: &Value) -> Result<Vec<&str>, Fault> {
    let Value::Agg(items) = v else {
        return Err(bad(
            "a process built-in given a value that is not a Vec Str",
        ));
    };
    items.iter().map(text).collect()
}

fn nat(v: &Value) -> Result<u64, Fault> {
    match v {
        Value::Nat(n) => Ok(*n),
        _ => Err(bad("a process built-in given a value that is not a Nat")),
    }
}

fn ok_proc(code: i64, stdout: String, stderr: String) -> Value {
    let tup = Value::agg(vec![
        Value::Int(code),
        Value::Str(Rc::from(stdout)),
        Value::Str(Rc::from(stderr)),
    ]);
    variant(OK, vec![tup])
}

fn kill_and_wait(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn spawn_drain<R: Read + Send + 'static>(pipe: Option<R>) -> Result<DrainHandle, Error> {
    Builder::new().spawn(move || {
        let mut buf = Vec::new();
        if let Some(r) = pipe {
            r.take(MAX_PROC_OUTPUT + 1).read_to_end(&mut buf)?;
        }
        Ok(buf)
    })
}

fn finish_drain(handle: DrainHandle) -> Result<Result<Vec<u8>, Value>, Fault> {
    match handle.join() {
        Ok(Ok(bytes)) if bytes.len() > MAX_PROC_OUTPUT as usize => {
            Ok(Err(err(IO_FAILED, Vec::new())))
        }
        Ok(Ok(bytes)) => Ok(Ok(bytes)),
        Ok(Err(e)) => Ok(Err(refused(&e)?)),
        Err(_) => Ok(Err(err(IO_FAILED, Vec::new()))),
    }
}

fn try_join_one(h: DrainHandle) {
    let start = Instant::now();
    let grace = Duration::from_millis(50);
    while !h.is_finished() {
        let rem = grace.saturating_sub(start.elapsed());
        if rem.is_zero() {
            return;
        }
        std::thread::sleep(rem.min(Duration::from_millis(5)));
    }
    let _ = h.join();
}

fn wait_drains_for(a: &DrainHandle, b: &DrainHandle, grace: Duration) -> bool {
    let start = Instant::now();
    while !(a.is_finished() && b.is_finished()) {
        let rem = grace.saturating_sub(start.elapsed());
        if rem.is_zero() {
            return false;
        }
        std::thread::sleep(rem.min(Duration::from_millis(5)));
    }
    true
}

fn try_join_briefly(a: DrainHandle, b: DrainHandle, grace: Duration) {
    let _ = wait_drains_for(&a, &b, grace);
    if a.is_finished() {
        let _ = a.join();
    }
    if b.is_finished() {
        let _ = b.join();
    }
}

type Captured = (ExitStatus, Vec<u8>, Vec<u8>);

fn capture_child(mut child: Child) -> Result<Result<Captured, Value>, Fault> {
    let out_reader = match spawn_drain(child.stdout.take()) {
        Ok(h) => h,
        Err(e) => {
            kill_and_wait(&mut child);
            return Ok(Err(refused(&e)?));
        }
    };
    let err_reader = match spawn_drain(child.stderr.take()) {
        Ok(h) => h,
        Err(e) => {
            kill_and_wait(&mut child);
            try_join_one(out_reader);
            return Ok(Err(refused(&e)?));
        }
    };
    let status = match child.wait() {
        Ok(s) => s,
        Err(e) => {
            kill_and_wait(&mut child);
            try_join_briefly(out_reader, err_reader, Duration::from_millis(50));
            return Ok(Err(refused(&e)?));
        }
    };
    let stdout = match finish_drain(out_reader)? {
        Ok(b) => b,
        Err(v) => {
            try_join_one(err_reader);
            return Ok(Err(v));
        }
    };
    let stderr = match finish_drain(err_reader)? {
        Ok(b) => b,
        Err(v) => return Ok(Err(v)),
    };
    Ok(Ok((status, stdout, stderr)))
}

/// `exec prog args`: runs `prog` directly with `args` (no shell).
pub(crate) fn exec(prog: &Value, args: &Value) -> Result<Value, Fault> {
    let (prog, args) = (text(prog)?, str_vec(args)?);
    let mut cmd = Command::new(prog);
    scrub_secret_env(&mut cmd);
    let child = match cmd
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return refused(&e),
    };
    let (status, stdout_bytes, stderr_bytes) = match capture_child(child)? {
        Ok(r) => r,
        Err(v) => return Ok(v),
    };
    let (Ok(stdout), Ok(stderr)) = (
        String::from_utf8(stdout_bytes),
        String::from_utf8(stderr_bytes),
    ) else {
        return Ok(err(NOT_TEXT, Vec::new()));
    };
    let code = i64::from(status.code().unwrap_or(-1));
    Ok(ok_proc(code, stdout, stderr))
}

/// `exec_ok prog args`: runs `prog` directly; returns `Ok stdout` on exit 0,
/// or `Err IoFailed` on non-zero exit.
pub(crate) fn exec_ok(prog: &Value, args: &Value) -> Result<Value, Fault> {
    let (prog, args) = (text(prog)?, str_vec(args)?);
    let mut cmd = Command::new(prog);
    scrub_secret_env(&mut cmd);
    let mut child = match cmd
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return refused(&e),
    };
    let mut stdout_bytes = Vec::new();
    if let Some(r) = child.stdout.take() {
        if let Err(e) = r.take(MAX_PROC_OUTPUT + 1).read_to_end(&mut stdout_bytes) {
            kill_and_wait(&mut child);
            return refused(&e);
        }
    }
    let status = match child.wait() {
        Ok(s) => s,
        Err(e) => return refused(&e),
    };
    if !status.success() || stdout_bytes.len() > MAX_PROC_OUTPUT as usize {
        return Ok(err(IO_FAILED, Vec::new()));
    }
    match String::from_utf8(stdout_bytes) {
        Ok(stdout) => Ok(variant(OK, vec![Value::Str(Rc::from(stdout))])),
        Err(_) => Ok(err(NOT_TEXT, Vec::new())),
    }
}

/// `pipe p1 a1 p2 a2`: pipes stdout of `p1 a1` directly to stdin of `p2 a2`
/// without invoking a shell.
pub(crate) fn pipe(p1: &Value, a1: &Value, p2: &Value, a2: &Value) -> Result<Value, Fault> {
    let (p1, a1, p2, a2) = (text(p1)?, str_vec(a1)?, text(p2)?, str_vec(a2)?);
    let mut cmd1 = Command::new(p1);
    scrub_secret_env(&mut cmd1);
    let mut c1 = match cmd1
        .args(&a1)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return refused(&e),
    };
    let Some(c1_stdout) = c1.stdout.take() else {
        kill_and_wait(&mut c1);
        return Ok(err(IO_FAILED, Vec::new()));
    };
    let err1 = match spawn_drain(c1.stderr.take()) {
        Ok(h) => h,
        Err(e) => {
            drop(c1_stdout);
            kill_and_wait(&mut c1);
            return refused(&e);
        }
    };
    let mut cmd2 = Command::new(p2);
    scrub_secret_env(&mut cmd2);
    cmd2.args(&a2)
        .stdin(Stdio::from(c1_stdout))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let spawn2 = cmd2.spawn();
    drop(cmd2);
    let c2 = match spawn2 {
        Ok(c) => c,
        Err(e) => {
            kill_and_wait(&mut c1);
            try_join_one(err1);
            return refused(&e);
        }
    };
    let (status2, out2_bytes, err2_bytes) = match capture_child(c2)? {
        Ok(r) => r,
        Err(v) => {
            kill_and_wait(&mut c1);
            try_join_one(err1);
            return Ok(v);
        }
    };
    let status1 = match c1.wait() {
        Ok(s) => s,
        Err(e) => {
            try_join_one(err1);
            return refused(&e);
        }
    };
    let err1_bytes = match finish_drain(err1)? {
        Ok(b) => b,
        Err(v) => return Ok(v),
    };
    let (Ok(stdout2), Ok(mut stderr), Ok(err2)) = (
        String::from_utf8(out2_bytes),
        String::from_utf8(err1_bytes),
        String::from_utf8(err2_bytes),
    ) else {
        return Ok(err(NOT_TEXT, Vec::new()));
    };
    stderr.push_str(&err2);
    let c1_code = i64::from(status1.code().unwrap_or(-1));
    let c2_code = i64::from(status2.code().unwrap_or(-1));
    let code = if c2_code != 0 { c2_code } else { c1_code };
    Ok(ok_proc(code, stdout2, stderr))
}

fn wait_with_deadline(
    child: &mut Child,
    start: Instant,
    limit: Duration,
) -> Result<Option<std::process::ExitStatus>, Error> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        let rem = limit.saturating_sub(start.elapsed());
        if rem.is_zero() {
            return Ok(None);
        }
        std::thread::sleep(rem.min(Duration::from_millis(5)));
    }
}

/// `exec_timeout ms prog args`: runs `prog` directly with a deadline in ms.
pub(crate) fn exec_timeout(ms: &Value, prog: &Value, args: &Value) -> Result<Value, Fault> {
    let (timeout_ms, prog, args) = (nat(ms)?, text(prog)?, str_vec(args)?);
    let mut cmd = Command::new(prog);
    scrub_secret_env(&mut cmd);
    let mut child = match cmd
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return refused(&e),
    };
    let out_reader = match spawn_drain(child.stdout.take()) {
        Ok(h) => h,
        Err(e) => {
            kill_and_wait(&mut child);
            return refused(&e);
        }
    };
    let err_reader = match spawn_drain(child.stderr.take()) {
        Ok(h) => h,
        Err(e) => {
            kill_and_wait(&mut child);
            try_join_one(out_reader);
            return refused(&e);
        }
    };
    let start = Instant::now();
    let limit = Duration::from_millis(timeout_ms);
    let status = match wait_with_deadline(&mut child, start, limit) {
        Ok(Some(s)) => s,
        Ok(None) => {
            kill_and_wait(&mut child);
            try_join_briefly(out_reader, err_reader, Duration::from_millis(50).min(limit));
            return Ok(err(IO_FAILED, Vec::new()));
        }
        Err(e) => {
            kill_and_wait(&mut child);
            try_join_briefly(out_reader, err_reader, Duration::from_millis(50).min(limit));
            return refused(&e);
        }
    };
    let remaining = limit.saturating_sub(start.elapsed());
    if !wait_drains_for(
        &out_reader,
        &err_reader,
        remaining.min(Duration::from_millis(250)),
    ) {
        return Ok(err(IO_FAILED, Vec::new()));
    }
    let stdout_bytes = match finish_drain(out_reader)? {
        Ok(b) => b,
        Err(v) => return Ok(v),
    };
    let stderr_bytes = match finish_drain(err_reader)? {
        Ok(b) => b,
        Err(v) => return Ok(v),
    };
    let (Ok(stdout), Ok(stderr)) = (
        String::from_utf8(stdout_bytes),
        String::from_utf8(stderr_bytes),
    ) else {
        return Ok(err(NOT_TEXT, Vec::new()));
    };
    let code = i64::from(status.code().unwrap_or(-1));
    Ok(ok_proc(code, stdout, stderr))
}

fn str_pair_vec(v: &Value) -> Result<Vec<(&str, &str)>, Fault> {
    let Value::Agg(items) = v else {
        return Err(bad(
            "a process built-in given a value that is not a Vec (Str, Str)",
        ));
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items.iter() {
        let Value::Agg(pair) = item else {
            return Err(bad(
                "a process built-in given an env entry that is not a (Str, Str) tuple",
            ));
        };
        if pair.len() != 2 {
            return Err(bad(
                "a process built-in given an env entry that is not a (Str, Str) tuple",
            ));
        }
        out.push((text(&pair[0])?, text(&pair[1])?));
    }
    Ok(out)
}

fn validate_exec_with_inputs(
    prog: &str,
    cwd: &str,
    env_pairs: &[(&str, &str)],
    secret_env_pairs: &[(&str, &str)],
) -> bool {
    if prog.is_empty() || prog.contains('\0') || (!cwd.is_empty() && cwd.contains('\0')) {
        return false;
    }
    let valid_pair =
        |(k, v): &(&str, &str)| !k.is_empty() && !k.contains(['=', '\0']) && !v.contains('\0');
    if !env_pairs.iter().all(valid_pair) || !secret_env_pairs.iter().all(valid_pair) {
        return false;
    }
    // Refuse overlapping keys between public env_pairs and secret_env_pairs so
    // an explicit secret override can never be ambiguously shadowed or clobbered.
    for (k, _) in env_pairs {
        if secret_env_pairs.iter().any(|(sk, _)| sk == k) {
            return false;
        }
    }
    true
}

fn capture_child_with_stdin(
    mut child: Child,
    stdin_data: &str,
) -> Result<Result<Captured, Value>, Fault> {
    let out_reader = match spawn_drain(child.stdout.take()) {
        Ok(h) => h,
        Err(e) => {
            kill_and_wait(&mut child);
            return Ok(Err(refused(&e)?));
        }
    };
    let err_reader = match spawn_drain(child.stderr.take()) {
        Ok(h) => h,
        Err(e) => {
            kill_and_wait(&mut child);
            try_join_one(out_reader);
            return Ok(Err(refused(&e)?));
        }
    };
    if let Some(mut child_in) = (!stdin_data.is_empty())
        .then(|| child.stdin.take())
        .flatten()
    {
        if let Err(e) = child_in.write_all(stdin_data.as_bytes()) {
            if e.kind() != ErrorKind::BrokenPipe {
                drop(child_in);
                kill_and_wait(&mut child);
                try_join_briefly(out_reader, err_reader, Duration::from_millis(50));
                return Ok(Err(refused(&e)?));
            }
        }
    }
    let status = match child.wait() {
        Ok(s) => s,
        Err(e) => {
            kill_and_wait(&mut child);
            try_join_briefly(out_reader, err_reader, Duration::from_millis(50));
            return Ok(Err(refused(&e)?));
        }
    };
    let stdout = match finish_drain(out_reader)? {
        Ok(b) => b,
        Err(v) => {
            try_join_one(err_reader);
            return Ok(Err(v));
        }
    };
    let stderr = match finish_drain(err_reader)? {
        Ok(b) => b,
        Err(v) => return Ok(Err(v)),
    };
    Ok(Ok((status, stdout, stderr)))
}

fn run_exec_with(
    prog: &str,
    args: &[&str],
    cwd: &str,
    env_pairs: &[(&str, &str)],
    secret_env_pairs: &[(&str, &str)],
    stdin_data: &str,
) -> Result<Value, Fault> {
    if !validate_exec_with_inputs(prog, cwd, env_pairs, secret_env_pairs) {
        return Ok(err(DENIED, Vec::new()));
    }
    let mut cmd = Command::new(prog);
    scrub_secret_env(&mut cmd);
    cmd.args(args);
    if !cwd.is_empty() {
        cmd.current_dir(cwd);
    }
    for (k, v) in env_pairs {
        cmd.env(k, v);
    }
    for (k, v) in secret_env_pairs {
        cmd.env(k, v);
    }
    let child = match cmd
        .stdin(if stdin_data.is_empty() {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return refused(&e),
    };
    let (status, stdout_bytes, stderr_bytes) = match capture_child_with_stdin(child, stdin_data)? {
        Ok(r) => r,
        Err(v) => return Ok(v),
    };
    let (Ok(stdout), Ok(stderr)) = (
        String::from_utf8(stdout_bytes),
        String::from_utf8(stderr_bytes),
    ) else {
        return Ok(err(NOT_TEXT, Vec::new()));
    };
    Ok(ok_proc(
        i64::from(status.code().unwrap_or(-1)),
        stdout,
        stderr,
    ))
}

/// `exec_with prog args cwd env_pairs stdin_data`: runs `prog` directly
/// (no shell) with optional working directory (`""` = inherit), explicit
/// public environment overrides (after scrubbing inherited secret-named
/// variables), and deadlock-free `stdin_data` piping.
pub(crate) fn exec_with(
    prog: &Value,
    args: &Value,
    cwd: &Value,
    env_pairs: &Value,
    stdin_data: &Value,
) -> Result<Value, Fault> {
    let (prog, args, cwd, env_pairs, stdin_data) = (
        text(prog)?,
        str_vec(args)?,
        text(cwd)?,
        str_pair_vec(env_pairs)?,
        text(stdin_data)?,
    );
    run_exec_with(prog, &args, cwd, &env_pairs, &[], stdin_data)
}

/// `exec_with_secrets prog args cwd env_pairs secret_env_pairs stdin_data`:
/// runs `prog` directly (no shell) after scrubbing all inherited secret-named
/// environment variables, then applies explicit public `env_pairs` and
/// explicitly authorized `secret_env_pairs` (`Vec (Str, secret Str) ?`).
pub(crate) fn exec_with_secrets(
    prog: &Value,
    args: &Value,
    cwd: &Value,
    env_pairs: &Value,
    secret_env_pairs: &Value,
    stdin_data: &Value,
) -> Result<Value, Fault> {
    let (prog, args, cwd, env_pairs, secret_env_pairs, stdin_data) = (
        text(prog)?,
        str_vec(args)?,
        text(cwd)?,
        str_pair_vec(env_pairs)?,
        str_pair_vec(secret_env_pairs)?,
        text(stdin_data)?,
    );
    run_exec_with(prog, &args, cwd, &env_pairs, &secret_env_pairs, stdin_data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code::Prim;
    use crate::io::{call, NOT_FOUND};
    use crate::value::equal;

    fn s(text: &str) -> Value {
        Value::Str(Rc::from(text))
    }

    fn vs(items: &[&str]) -> Value {
        Value::agg(items.iter().map(|t| s(t)).collect())
    }

    fn quiet(_: &[u8]) -> Result<(), std::io::Error> {
        Ok(())
    }

    fn run(prim: Prim, args: &[Value]) -> Value {
        assert_eq!(args.len(), prim.arity());
        call(prim, args, &[], &quiet).unwrap().ok().unwrap()
    }

    #[track_caller]
    fn is(got: &Value, want: &Value) {
        assert_eq!(equal(got, want), Some(true));
    }

    fn no(index: u32) -> Value {
        err(index, Vec::new())
    }

    #[test]
    fn exec_captures_stdout_and_exit_status() {
        is(
            &run(Prim::Exec, &[s("echo"), vs(&["hi"])]),
            &ok_proc(0, "hi\n".to_string(), String::new()),
        );
        is(
            &run(Prim::Exec, &[s("false"), vs(&[])]),
            &ok_proc(1, String::new(), String::new()),
        );
        is(
            &run(Prim::Exec, &[s("/no/such/ruchy/binary"), vs(&[])]),
            &no(NOT_FOUND),
        );
    }

    #[test]
    fn exec_ok_returns_stdout_or_io_failed() {
        is(
            &run(Prim::ExecOk, &[s("echo"), vs(&["ok"])]),
            &variant(OK, vec![s("ok\n")]),
        );
        is(&run(Prim::ExecOk, &[s("false"), vs(&[])]), &no(IO_FAILED));
        is(
            &run(Prim::ExecOk, &[s("/no/such/ruchy/binary"), vs(&[])]),
            &no(NOT_FOUND),
        );
    }

    #[test]
    fn pipe_connects_two_processes_directly() {
        let got = run(
            Prim::Pipe,
            &[s("printf"), vs(&["a\nb\n"]), s("wc"), vs(&["-l"])],
        );
        let Value::Variant(OK, fields) = got else {
            panic!("expected Ok");
        };
        let Value::Agg(parts) = &fields[0] else {
            panic!("expected tuple");
        };
        assert_eq!(equal(&parts[0], &Value::Int(0)), Some(true));
        let Value::Str(out) = &parts[1] else {
            panic!("expected Str");
        };
        assert_eq!(out.trim(), "2");
        is(
            &run(Prim::Pipe, &[s("false"), vs(&[]), s("true"), vs(&[])]),
            &ok_proc(1, String::new(), String::new()),
        );
        is(
            &run(
                Prim::Pipe,
                &[s("echo"), vs(&["x"]), s("/no/such/ruchy/binary"), vs(&[])],
            ),
            &no(NOT_FOUND),
        );
    }

    #[test]
    fn exec_timeout_kills_slow_process_and_succeeds_on_fast() {
        is(
            &run(
                Prim::ExecTimeout,
                &[Value::Nat(2000), s("echo"), vs(&["fast"])],
            ),
            &ok_proc(0, "fast\n".to_string(), String::new()),
        );
        let start = Instant::now();
        is(
            &run(
                Prim::ExecTimeout,
                &[Value::Nat(100), s("sleep"), vs(&["5"])],
            ),
            &no(IO_FAILED),
        );
        assert!(start.elapsed() < Duration::from_millis(500));

        // Grandchild inherits stdout/stderr after child exits early: must return
        // after the bounded post-exit grace window rather than waiting timeout_ms.
        let start = Instant::now();
        is(
            &run(
                Prim::ExecTimeout,
                &[
                    Value::Nat(2000),
                    s("/bin/sh"),
                    vs(&["-c", "(sleep 5 &); echo hi"]),
                ],
            ),
            &no(IO_FAILED),
        );
        assert!(start.elapsed() < Duration::from_millis(600));
    }

    #[test]
    fn bad_argument_kinds_are_internal_faults() {
        let n = Value::Nat(0);
        let internal = |prim, args: &[Value]| {
            assert!(matches!(
                call(prim, args, &[], &quiet),
                Some(Err(Fault::Internal(_)))
            ));
        };
        internal(Prim::Exec, &[n.clone(), vs(&[])]);
        internal(Prim::Exec, &[s("echo"), n.clone()]);
        internal(Prim::ExecOk, &[n.clone(), vs(&[])]);
        internal(Prim::Pipe, &[n.clone(), vs(&[]), s("true"), vs(&[])]);
        internal(Prim::ExecTimeout, &[s("10"), s("echo"), vs(&[])]);
        internal(
            Prim::ExecWith,
            &[n.clone(), vs(&[]), s(""), Value::agg(Vec::new()), s("")],
        );
        internal(Prim::ExecWith, &[s("echo"), vs(&[]), s(""), n, s("")]);
    }

    #[test]
    fn exec_with_supports_cwd_env_stdin_and_validation() {
        let pair = |k: &str, v: &str| Value::agg(vec![s(k), s(v)]);
        let pairs = |xs: &[(&str, &str)]| Value::agg(xs.iter().map(|(k, v)| pair(k, v)).collect());

        // 1. Explicit cwd + env override + stdin piping.
        let tmp = std::env::temp_dir();
        let tmp_str = tmp.to_string_lossy().to_string();
        let got = run(
            Prim::ExecWith,
            &[
                s("pwd"),
                vs(&[]),
                s(&tmp_str),
                pairs(&[("RUCHY_EXEC_WITH_TEST", "hello")]),
                s(""),
            ],
        );
        let Value::Variant(OK, fields) = got else {
            panic!("expected Ok from pwd");
        };
        let Value::Agg(parts) = &fields[0] else {
            panic!("expected tuple");
        };
        assert_eq!(equal(&parts[0], &Value::Int(0)), Some(true));

        let env_got = run(
            Prim::ExecWith,
            &[
                s("printenv"),
                vs(&["RUCHY_EXEC_WITH_TEST"]),
                s(""),
                pairs(&[("RUCHY_EXEC_WITH_TEST", "override_val")]),
                s(""),
            ],
        );
        is(
            &env_got,
            &ok_proc(0, "override_val\n".to_string(), String::new()),
        );

        // 2. Large (>128 KiB) stdin payload without pipe deadlock.
        let big = "a".repeat(140 * 1024);
        let cat_got = run(
            Prim::ExecWith,
            &[s("cat"), vs(&[]), s(""), pairs(&[]), s(&big)],
        );
        is(&cat_got, &ok_proc(0, big, String::new()));

        // 3. Invalid env keys / NUL refused with Err Denied.
        is(
            &run(
                Prim::ExecWith,
                &[s("true"), vs(&[]), s(""), pairs(&[("A=B", "1")]), s("")],
            ),
            &no(DENIED),
        );
        is(
            &run(
                Prim::ExecWith,
                &[s("true"), vs(&[]), s(""), pairs(&[("", "1")]), s("")],
            ),
            &no(DENIED),
        );
        is(
            &run(Prim::ExecWith, &[s(""), vs(&[]), s(""), pairs(&[]), s("")]),
            &no(DENIED),
        );

        // 4. Missing cwd yields Err NotFound; non-zero exit preserved.
        is(
            &run(
                Prim::ExecWith,
                &[
                    s("true"),
                    vs(&[]),
                    s("/no/such/ruchy/cwd/dir"),
                    pairs(&[]),
                    s(""),
                ],
            ),
            &no(NOT_FOUND),
        );
        is(
            &run(
                Prim::ExecWith,
                &[s("false"), vs(&[]), s(""), pairs(&[]), s("")],
            ),
            &ok_proc(1, String::new(), String::new()),
        );
    }

    #[test]
    fn exec_with_secrets_forwards_authorized_and_validates() {
        let pair = |k: &str, v: &str| Value::agg(vec![s(k), s(v)]);
        let pairs = |xs: &[(&str, &str)]| Value::agg(xs.iter().map(|(k, v)| pair(k, v)).collect());

        // 1. Authorized secret env pair reaches child alongside public env pair.
        let got = run(
            Prim::ExecWithSecrets,
            &[
                s("printenv"),
                vs(&["HF_TOKEN", "RUCHY_PUBLIC_TAG"]),
                s(""),
                pairs(&[("RUCHY_PUBLIC_TAG", "pub1")]),
                pairs(&[("HF_TOKEN", "hf_test_secret_880")]),
                s(""),
            ],
        );
        is(
            &got,
            &ok_proc(0, "hf_test_secret_880\npub1\n".to_string(), String::new()),
        );

        // 2. Invalid secret env keys / NUL / overlap with public env refused with Err Denied.
        is(
            &run(
                Prim::ExecWithSecrets,
                &[
                    s("true"),
                    vs(&[]),
                    s(""),
                    pairs(&[]),
                    pairs(&[("BAD=KEY", "v")]),
                    s(""),
                ],
            ),
            &no(DENIED),
        );
        is(
            &run(
                Prim::ExecWithSecrets,
                &[
                    s("true"),
                    vs(&[]),
                    s(""),
                    pairs(&[]),
                    pairs(&[("", "v")]),
                    s(""),
                ],
            ),
            &no(DENIED),
        );
        is(
            &run(
                Prim::ExecWithSecrets,
                &[
                    s("true"),
                    vs(&[]),
                    s(""),
                    pairs(&[]),
                    pairs(&[("HF_TOKEN", "bad\0val")]),
                    s(""),
                ],
            ),
            &no(DENIED),
        );
        is(
            &run(
                Prim::ExecWithSecrets,
                &[
                    s("true"),
                    vs(&[]),
                    s(""),
                    pairs(&[("HF_TOKEN", "public")]),
                    pairs(&[("HF_TOKEN", "secret")]),
                    s(""),
                ],
            ),
            &no(DENIED),
        );
    }
}
