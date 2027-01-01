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
        Prim::FileSize => file_size(&args[0]),
        Prim::IsSymlink => is_symlink(&args[0]),
        Prim::IsExecutable => is_executable(&args[0]),
        Prim::ChmodMode => chmod_mode(&args[0], &args[1]),
        Prim::CopyFile => copy_file(&args[0], &args[1]),
        Prim::RenameFile => rename_file(&args[0], &args[1]),
        Prim::WalkDir => walk_dir(&args[0]),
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

fn nat_arg(v: &Value, name: &str) -> Result<u64, Fault> {
    match v {
        Value::Nat(n) => Ok(*n),
        _ => Err(bad(&format!("`{name}` given a value that is not a Nat"))),
    }
}

fn file_size(path: &Value) -> Result<Value, Fault> {
    let path = text(path)?;
    if !valid_path(path) {
        return Ok(err(DENIED, Vec::new()));
    }
    match std::fs::metadata(path) {
        Ok(meta) => Ok(variant(OK, vec![Value::Nat(meta.len())])),
        Err(e) => refused(&e),
    }
}

fn is_symlink(path: &Value) -> Result<Value, Fault> {
    let path = text(path)?;
    if !valid_path(path) {
        return Ok(err(DENIED, Vec::new()));
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) => Ok(variant(
            OK,
            vec![Value::Bool(meta.file_type().is_symlink())],
        )),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(variant(OK, vec![Value::Bool(false)])),
        Err(e) => refused(&e),
    }
}

fn is_executable(path: &Value) -> Result<Value, Fault> {
    let path = text(path)?;
    if !valid_path(path) {
        return Ok(err(DENIED, Vec::new()));
    }
    #[cfg(not(unix))]
    {
        Ok(err(DENIED, Vec::new()))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match std::fs::metadata(path) {
            Ok(meta) => Ok(variant(
                OK,
                vec![Value::Bool(meta.is_file() && (meta.mode() & 0o111) != 0)],
            )),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(variant(OK, vec![Value::Bool(false)])),
            Err(e) => refused(&e),
        }
    }
}

fn chmod_mode(path: &Value, mode: &Value) -> Result<Value, Fault> {
    let path = text(path)?;
    let mode = nat_arg(mode, "chmod_mode")?;
    if !valid_path(path) || mode > 0o7777 {
        return Ok(err(DENIED, Vec::new()));
    }
    #[cfg(not(unix))]
    {
        Ok(err(DENIED, Vec::new()))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(mode as u32);
        match std::fs::set_permissions(path, perms) {
            Ok(()) => Ok(variant(OK, vec![Value::agg(Vec::new())])),
            Err(e) => refused(&e),
        }
    }
}

fn copy_file(src: &Value, dst: &Value) -> Result<Value, Fault> {
    let (src, dst) = (text(src)?, text(dst)?);
    if !valid_path(src) || !valid_path(dst) {
        return Ok(err(DENIED, Vec::new()));
    }
    match std::fs::copy(src, dst) {
        Ok(bytes) => Ok(variant(OK, vec![Value::Nat(bytes)])),
        Err(e) => refused(&e),
    }
}

fn rename_file(src: &Value, dst: &Value) -> Result<Value, Fault> {
    let (src, dst) = (text(src)?, text(dst)?);
    if !valid_path(src) || !valid_path(dst) {
        return Ok(err(DENIED, Vec::new()));
    }
    match std::fs::rename(src, dst) {
        Ok(()) => Ok(variant(OK, vec![Value::agg(Vec::new())])),
        Err(e) => refused(&e),
    }
}

const MAX_WALK_DEPTH: usize = 128;
const MAX_WALK_ENTRIES: usize = 100_000;

fn walk_dir_step(
    dir: &Path,
    prefix: &str,
    depth: usize,
    stack: &mut Vec<(PathBuf, String, usize)>,
    out: &mut Vec<String>,
) -> Result<Result<(), u32>, std::io::Error> {
    for item in std::fs::read_dir(dir)? {
        let entry = item?;
        let Ok(name) = entry.file_name().into_string() else {
            return Ok(Err(NOT_TEXT));
        };
        if out.len() >= MAX_WALK_ENTRIES {
            return Ok(Err(IO_FAILED));
        }
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let ft = entry.file_type()?;
        if ft.is_dir() && !ft.is_symlink() {
            if depth >= MAX_WALK_DEPTH {
                return Ok(Err(IO_FAILED));
            }
            stack.push((entry.path(), rel.clone(), depth + 1));
        }
        out.push(rel);
    }
    Ok(Ok(()))
}

fn walk_dir(root: &Value) -> Result<Value, Fault> {
    let root = text(root)?;
    if !valid_path(root) {
        return Ok(err(DENIED, Vec::new()));
    }
    match std::fs::metadata(root) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Ok(err(IO_FAILED, Vec::new())),
        Err(e) => return refused(&e),
    }
    let mut stack = vec![(PathBuf::from(root), String::new(), 0usize)];
    let mut out = Vec::new();
    while let Some((dir, prefix, depth)) = stack.pop() {
        match walk_dir_step(&dir, &prefix, depth, &mut stack, &mut out) {
            Ok(Ok(())) => {}
            Ok(Err(code)) => return Ok(err(code, Vec::new())),
            Err(e) => return refused(&e),
        }
    }
    out.sort();
    let items = out.into_iter().map(|s| Value::Str(Rc::from(s))).collect();
    Ok(variant(OK, vec![Value::agg(items)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::equal;

    fn s(text: &str) -> Value {
        Value::Str(Rc::from(text))
    }

    fn is(got: Value, want: Value) {
        assert_eq!(equal(&got, &want), Some(true));
    }

    #[test]
    fn fs_meta_ops_and_walk_dir_work() {
        let Value::Variant(OK, fields) = mktemp_dir(&s("ruchy-fs-pr3")).unwrap() else {
            panic!("mktemp_dir failed");
        };
        let Value::Str(root) = &fields[0] else {
            panic!("expected Str");
        };
        let root_p = PathBuf::from(&**root);
        let src_p = root_p.join("a.txt");
        let dst_p = root_p.join("b.txt");
        let ren_p = root_p.join("c.txt");
        let sub_p = root_p.join("sub");
        std::fs::create_dir_all(&sub_p).unwrap();
        std::fs::write(&src_p, "hello").unwrap();
        std::fs::write(sub_p.join("z.txt"), "z").unwrap();

        is(
            file_size(&s(&src_p.to_string_lossy())).unwrap(),
            variant(OK, vec![Value::Nat(5)]),
        );
        is(
            copy_file(&s(&src_p.to_string_lossy()), &s(&dst_p.to_string_lossy())).unwrap(),
            variant(OK, vec![Value::Nat(5)]),
        );
        is(
            rename_file(&s(&dst_p.to_string_lossy()), &s(&ren_p.to_string_lossy())).unwrap(),
            variant(OK, vec![Value::agg(Vec::new())]),
        );
        is(
            is_symlink(&s(&src_p.to_string_lossy())).unwrap(),
            variant(OK, vec![Value::Bool(false)]),
        );
        is(
            chmod_mode(&s(&src_p.to_string_lossy()), &Value::Nat(0o10000)).unwrap(),
            err(DENIED, Vec::new()),
        );

        #[cfg(unix)]
        {
            is(
                chmod_mode(&s(&src_p.to_string_lossy()), &Value::Nat(0o644)).unwrap(),
                variant(OK, vec![Value::agg(Vec::new())]),
            );
            is(
                is_executable(&s(&src_p.to_string_lossy())).unwrap(),
                variant(OK, vec![Value::Bool(false)]),
            );
            is(
                chmod_mode(&s(&src_p.to_string_lossy()), &Value::Nat(0o755)).unwrap(),
                variant(OK, vec![Value::agg(Vec::new())]),
            );
            is(
                is_executable(&s(&src_p.to_string_lossy())).unwrap(),
                variant(OK, vec![Value::Bool(true)]),
            );
            let link_p = sub_p.join("loop_root");
            std::os::unix::fs::symlink(&root_p, &link_p).unwrap();
            is(
                is_symlink(&s(&link_p.to_string_lossy())).unwrap(),
                variant(OK, vec![Value::Bool(true)]),
            );
        }

        let walked = walk_dir(&s(root)).unwrap();
        let Value::Variant(OK, wfields) = walked else {
            panic!("walk_dir failed");
        };
        let Value::Agg(items) = &wfields[0] else {
            panic!("expected Vec Str");
        };
        let names: Vec<String> = items
            .iter()
            .map(|v| match v {
                Value::Str(s) => s.to_string(),
                _ => panic!("expected Str"),
            })
            .collect();
        assert!(names.contains(&"a.txt".to_string()));
        assert!(names.contains(&"c.txt".to_string()));
        assert!(names.contains(&"sub".to_string()));
        assert!(names.contains(&"sub/z.txt".to_string()));
        #[cfg(unix)]
        assert!(names.contains(&"sub/loop_root".to_string()));
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);

        let _ = remove_temp_dir(&s(root)).unwrap();
    }
}
