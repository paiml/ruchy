//! Guarded filesystem and scoped temporary-directory `io` built-ins.
//!
//! `remove_temp_dir` only removes directories minted by `mktemp_dir` in the
//! current process; any other path is refused with `Err Denied` without
//! modifying the filesystem.

use crate::aprender::{bad, err, variant, OK};
use crate::code::Prim;
use crate::io::{refused, text, DENIED, IO_FAILED, NOT_TEXT};
use crate::value::Value;
use crate::vm::Fault;
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

type DirId = (u64, u64);

static MINTED_TEMP_DIRS: OnceLock<Mutex<BTreeMap<PathBuf, DirId>>> = OnceLock::new();
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn minted_temp_dirs() -> &'static Mutex<BTreeMap<PathBuf, DirId>> {
    MINTED_TEMP_DIRS.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn dir_identity(meta: &std::fs::Metadata) -> Option<DirId> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some((meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        None
    }
}

fn is_private_dir_mode(meta: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (meta.mode() & 0o777) == 0o700
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        false
    }
}

fn resolve_leaf_without_following(path: &str) -> Option<PathBuf> {
    let p = Path::new(path);
    let leaf = p.file_name()?;
    let parent = match p.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    let canon_parent = std::fs::canonicalize(parent).ok()?;
    Some(canon_parent.join(leaf))
}

fn valid_path(path: &str) -> bool {
    !path.is_empty() && !path.contains('\0')
}

fn valid_mkdir_path(path: &str) -> bool {
    valid_path(path)
        && !Path::new(path)
            .components()
            .any(|c| matches!(c, Component::ParentDir))
}

fn valid_temp_prefix(prefix: &str) -> bool {
    !prefix.is_empty()
        && prefix.len() <= 64
        && !prefix.contains(['/', '\\', ':', '\0'])
        && !prefix.contains("..")
}

fn create_private_dir(path: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

fn temp_base() -> PathBuf {
    match std::env::var_os("TMPDIR") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => std::env::temp_dir(),
    }
}

/// Runs the built-in `prim` if it is one of the guarded filesystem functions.
pub(crate) fn call(prim: Prim, args: &[Value]) -> Option<Result<Value, Fault>> {
    Some(match prim {
        Prim::PathExists => path_exists(&args[0]),
        Prim::IsFile => is_file(&args[0]),
        Prim::IsDir => is_dir(&args[0]),
        Prim::ListDir => list_dir(&args[0]),
        Prim::MkdirP => mkdir_p(&args[0]),
        Prim::Cwd => cwd(&args[0]),
        Prim::Realpath => realpath(&args[0]),
        Prim::MktempDir => mktemp_dir(&args[0]),
        Prim::RemoveTempDir => remove_temp_dir(&args[0]),
        _ => return None,
    })
}

fn path_exists(path: &Value) -> Result<Value, Fault> {
    let path = text(path)?;
    if !valid_path(path) {
        return Ok(err(DENIED, Vec::new()));
    }
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(variant(OK, vec![Value::Bool(true)])),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(variant(OK, vec![Value::Bool(false)])),
        Err(e) => refused(&e),
    }
}

fn is_file(path: &Value) -> Result<Value, Fault> {
    let path = text(path)?;
    if !valid_path(path) {
        return Ok(err(DENIED, Vec::new()));
    }
    match std::fs::metadata(path) {
        Ok(meta) => Ok(variant(OK, vec![Value::Bool(meta.is_file())])),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(variant(OK, vec![Value::Bool(false)])),
        Err(e) => refused(&e),
    }
}

fn is_dir(path: &Value) -> Result<Value, Fault> {
    let path = text(path)?;
    if !valid_path(path) {
        return Ok(err(DENIED, Vec::new()));
    }
    match std::fs::metadata(path) {
        Ok(meta) => Ok(variant(OK, vec![Value::Bool(meta.is_dir())])),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(variant(OK, vec![Value::Bool(false)])),
        Err(e) => refused(&e),
    }
}

fn list_dir(path: &Value) -> Result<Value, Fault> {
    let path = text(path)?;
    if !valid_path(path) {
        return Ok(err(DENIED, Vec::new()));
    }
    let entries = match std::fs::read_dir(path) {
        Ok(entries) => entries,
        Err(e) => return refused(&e),
    };
    let mut names = Vec::new();
    for item in entries {
        let entry = match item {
            Ok(entry) => entry,
            Err(e) => return refused(&e),
        };
        let Ok(name) = entry.file_name().into_string() else {
            return Ok(err(NOT_TEXT, Vec::new()));
        };
        names.push(name);
    }
    names.sort();
    let items = names.into_iter().map(|s| Value::Str(Rc::from(s))).collect();
    Ok(variant(OK, vec![Value::agg(items)]))
}

fn mkdir_p(path: &Value) -> Result<Value, Fault> {
    let path = text(path)?;
    if !valid_mkdir_path(path) {
        return Ok(err(DENIED, Vec::new()));
    }
    match std::fs::create_dir_all(path) {
        Ok(()) => Ok(variant(OK, vec![Value::agg(Vec::new())])),
        Err(e) => refused(&e),
    }
}

fn cwd(unit: &Value) -> Result<Value, Fault> {
    match unit {
        Value::Agg(items) if items.is_empty() => {}
        _ => return Err(bad("`cwd` given a value that is not ()")),
    }
    let dir = match std::env::current_dir() {
        Ok(dir) => dir,
        Err(e) => return refused(&e),
    };
    match dir.into_os_string().into_string() {
        Ok(s) => Ok(variant(OK, vec![Value::Str(Rc::from(s))])),
        Err(_) => Ok(err(NOT_TEXT, Vec::new())),
    }
}

fn realpath(path: &Value) -> Result<Value, Fault> {
    let path = text(path)?;
    if !valid_path(path) {
        return Ok(err(DENIED, Vec::new()));
    }
    let canon = match std::fs::canonicalize(path) {
        Ok(canon) => canon,
        Err(e) => return refused(&e),
    };
    match canon.into_os_string().into_string() {
        Ok(s) => Ok(variant(OK, vec![Value::Str(Rc::from(s))])),
        Err(_) => Ok(err(NOT_TEXT, Vec::new())),
    }
}

fn register_temp_dir(candidate: &Path) -> Result<Value, Fault> {
    let meta = match std::fs::symlink_metadata(candidate) {
        Ok(m) => m,
        Err(e) => {
            let _ = std::fs::remove_dir(candidate);
            return refused(&e);
        }
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() || !is_private_dir_mode(&meta) {
        return Ok(err(DENIED, Vec::new()));
    }
    let Some(id) = dir_identity(&meta) else {
        let _ = std::fs::remove_dir(candidate);
        return Ok(err(DENIED, Vec::new()));
    };
    let Ok(path_str) = candidate.to_path_buf().into_os_string().into_string() else {
        let _ = std::fs::remove_dir(candidate);
        return Ok(err(NOT_TEXT, Vec::new()));
    };
    minted_temp_dirs()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(candidate.to_path_buf(), id);
    Ok(variant(OK, vec![Value::Str(Rc::from(path_str))]))
}

fn mktemp_dir(prefix: &Value) -> Result<Value, Fault> {
    let prefix = text(prefix)?;
    if !cfg!(unix) || !valid_temp_prefix(prefix) {
        return Ok(err(DENIED, Vec::new()));
    }
    let base = match std::fs::canonicalize(temp_base()) {
        Ok(b) => b,
        Err(e) => return refused(&e),
    };
    let pid = std::process::id();
    for _ in 0..10_000 {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = base.join(format!("{prefix}-{pid}-{seq}"));
        match create_private_dir(&candidate) {
            Ok(()) => return register_temp_dir(&candidate),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return refused(&e),
        }
    }
    Ok(err(IO_FAILED, Vec::new()))
}

fn remove_temp_dir(path: &Value) -> Result<Value, Fault> {
    let path = text(path)?;
    if !valid_path(path) {
        return Ok(err(DENIED, Vec::new()));
    }
    if minted_temp_dirs()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_empty()
    {
        return Ok(err(DENIED, Vec::new()));
    }
    let Some(key) = resolve_leaf_without_following(path) else {
        return Ok(err(DENIED, Vec::new()));
    };
    let Some(expected_id) = minted_temp_dirs()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&key)
    else {
        return Ok(err(DENIED, Vec::new()));
    };
    let Ok(meta) = std::fs::symlink_metadata(&key) else {
        return Ok(err(DENIED, Vec::new()));
    };
    if meta.file_type().is_symlink()
        || !meta.file_type().is_dir()
        || dir_identity(&meta) != Some(expected_id)
    {
        return Ok(err(DENIED, Vec::new()));
    }
    match std::fs::remove_dir_all(&key) {
        Ok(()) => Ok(variant(OK, vec![Value::agg(Vec::new())])),
        Err(e) => refused(&e),
    }
}
