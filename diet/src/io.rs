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
pub(crate) fn call(prim: Prim, args: &[Value], out: Out) -> Option<Result<Value, Fault>> {
    Some(match prim {
        Prim::ReadFile => read_file(&args[0]),
        Prim::WriteFile => write_file(&args[0], &args[1]),
        Prim::Print => print(&args[0], out),
        _ => return None,
    })
}

fn text(v: &Value) -> Result<&str, Fault> {
    match v {
        Value::Str(s) => Ok(s),
        _ => Err(bad("an `io` built-in given a value that is not a Str")),
    }
}

/// What a built-in gives for an error of the system.
fn refused(e: &Error) -> Result<Value, Fault> {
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

/// `write_file path text`: makes the file hold `text` and nothing else,
/// and gives the number of bytes written.
fn write_file(path: &Value, contents: &Value) -> Result<Value, Fault> {
    let (path, contents) = (text(path)?, text(contents)?);
    match std::fs::write(path, contents) {
        Ok(()) => Ok(ok_count(contents.len())),
        Err(e) => refused(&e),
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
        match call(prim, args, &quiet) {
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
    fn print_writes_the_line_and_counts_it() {
        let seen = Mutex::new(Vec::new());
        let keep = |bytes: &[u8]| {
            seen.lock().unwrap().extend_from_slice(bytes);
            Ok(())
        };
        let got = call(Prim::Print, &[s("hi")], &keep).unwrap().ok().unwrap();
        is(&got, &ok_count(3));
        assert_eq!(*seen.lock().unwrap(), b"hi\n");
        let closed = |_: &[u8]| Err(Error::from(ErrorKind::BrokenPipe));
        let got = call(Prim::Print, &[s("hi")], &closed)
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
                call(prim, args, &quiet),
                Some(Err(Fault::Internal(_)))
            ));
        };
        internal(Prim::ReadFile, std::slice::from_ref(&n));
        internal(Prim::WriteFile, &[n.clone(), s("x")]);
        internal(Prim::WriteFile, &[s("x"), n.clone()]);
        internal(Prim::Print, std::slice::from_ref(&n));
        assert!(call(Prim::Sum, &[n], &quiet).is_none());
    }
}
