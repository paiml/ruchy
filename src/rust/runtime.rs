//! On-demand Rust runtime snippets assembled for transpiled output.

const RUNTIME_CORE: &str = r##"use std::io::Write;
enum Fault { Overflow, DivideByZero, Index { index: i128, len: usize }, Depth, Registers, Requires(&'static str), Ensures(&'static str), Memory, Internal(&'static str) }
impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fault::Overflow => write!(f, "the result of integer arithmetic does not fit"),
            Fault::DivideByZero => write!(f, "division by zero"),
            Fault::Index { index, len } => write!(f, "index {index} is outside a vector of length {len}"),
            Fault::Depth => write!(f, "more than {MAX_CALL_DEPTH} calls in progress"),
            Fault::Registers => write!(f, "the calls in progress hold more than {MAX_STACK_REGISTERS} registers"),
            Fault::Requires(name) => write!(f, "a `requires` of `{name}` does not hold"),
            Fault::Ensures(name) => write!(f, "an `ensures` of `{name}` does not hold"),
            Fault::Memory => write!(f, "a vector is too large to allocate"),
            Fault::Internal(msg) => write!(f, "internal: {msg}"),
        }
    }
}
struct Rt { depth: usize, regs: usize, out: std::io::Stdout }
impl Rt {
    fn enter(&mut self, nregs: usize) -> Result<(), Fault> {
        if self.depth >= MAX_CALL_DEPTH { return Err(Fault::Depth); }
        if nregs > MAX_STACK_REGISTERS - self.regs { return Err(Fault::Registers); }
        self.depth += 1; self.regs += nregs; Ok(())
    }
}
"##;

/// Demand-driven I/O helpers (emitted only when I/O built-ins or `rt.print` are used).
const RUNTIME_IO: &str = r##"
impl Rt {
    /// The number of bytes written, or the index of the `IoError`.
    fn print(&mut self, line: &str) -> Result<Result<u64, u32>, Fault> {
        let mut out = self.out.lock();
        let done = out.write_all(line.as_bytes()).and_then(|()| out.write_all(b"\n"));
        match done {
            Ok(()) => Ok(Ok(line.len().saturating_add(1) as u64)),
            Err(e) => refused(&e),
        }
    }
}

/// `eprint`: writes `line` and a newline to standard error, flushes it,
/// and gives the number of bytes written.
fn eprint(line: &str) -> Result<Result<u64, u32>, Fault> {
    let mut err = std::io::stderr().lock();
    let done = err
        .write_all(line.as_bytes())
        .and_then(|()| err.write_all(b"\n"))
        .and_then(|()| err.flush());
    match done {
        Ok(()) => Ok(Ok(line.len().saturating_add(1) as u64)),
        Err(e) => refused(&e),
    }
}

/// What a built-in gives for an error of the system: the index of the
/// `IoError`.
fn refused<T>(e: &std::io::Error) -> Result<Result<T, u32>, Fault> {
    use std::io::ErrorKind;
    Ok(Err(match e.kind() {
        ErrorKind::NotFound => 0,
        ErrorKind::PermissionDenied => 1,
        ErrorKind::InvalidData => 2,
        ErrorKind::OutOfMemory => return Err(Fault::Memory),
        _ => 3,
    }))
}

/// `read_file` and `secret_file`: the whole file as text.
fn read_file(path: &str) -> Result<Result<Rc<str>, u32>, Fault> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) => return refused(&e),
    };
    Ok(match String::from_utf8(bytes) {
        Ok(text) => Ok(Rc::from(text)),
        Err(_) => Err(2),
    })
}

/// `write_file`: the number of bytes written.
fn write_file(path: &str, text: &str) -> Result<Result<u64, u32>, Fault> {
    match std::fs::write(path, text) {
        Ok(()) => Ok(Ok(text.len() as u64)),
        Err(e) => refused(&e),
    }
}

/// `append_file`: appends text and gives the number of bytes written.
fn append_file(path: &str, text: &str) -> Result<Result<u64, u32>, Fault> {
    let opened = std::fs::OpenOptions::new().create(true).append(true).open(path);
    match opened.and_then(|mut file| file.write_all(text.as_bytes())) {
        Ok(()) => Ok(Ok(text.len() as u64)),
        Err(e) => refused(&e),
    }
}

/// `remove_file`: removes a file after refusing unsafe paths.
fn remove_file(path: &str) -> Result<Result<(), u32>, Fault> {
    use std::path::{Component, Path};
    if path.is_empty()
        || path == "/"
        || path == "."
        || path.contains('\0')
        || path.ends_with('/')
        || path.ends_with('\\')
        || path.ends_with("/.")
        || path.ends_with("\\.")
    {
        return Ok(Err(1));
    }
    let mut normal = 0usize;
    for component in Path::new(path).components() {
        match component {
            Component::ParentDir => return Ok(Err(1)),
            Component::Normal(_) => normal += 1,
            _ => {}
        }
    }
    if normal == 0 {
        return Ok(Err(1));
    }
    match std::fs::remove_file(path) {
        Ok(()) => Ok(Ok(())),
        Err(e) => refused(&e),
    }
}

/// `exit`: flushes standard output and stops the process with `code` in `0..=255`.
/// Negative codes fail closed as `1`; codes above `255` clamp to `255`.
fn exit_process(code: i64) -> Result<Result<(), u32>, Fault> {
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let status = if code < 0 { 1 } else { code.min(255) as i32 };
    std::process::exit(status);
}

/// `secret_env`: the variable of the environment with this name.
fn secret_env(name: &str) -> Result<Result<Rc<str>, u32>, Fault> {
    // The standard library panics on a name it cannot look up.
    if name.is_empty() || name.contains(|c| c == '=' || c == '\0') {
        return Ok(Err(0));
    }
    Ok(match std::env::var_os(name).map(std::ffi::OsString::into_string) {
        None => Err(0),
        Some(Err(_)) => Err(2),
        Some(Ok(value)) => Ok(Rc::from(value)),
    })
}

/// Whether an environment variable name looks like a secret and must be
/// refused by public `env_var` (use `secret_env` instead).
fn is_secret_env_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    [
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
    ]
    .iter()
    .any(|word| upper.contains(word))
}

/// `env_var`: a public variable of the environment; secret-looking names are
/// refused with `Denied` before reading the environment.
fn public_env(name: &str) -> Result<Result<Rc<str>, u32>, Fault> {
    if is_secret_env_name(name) {
        return Ok(Err(1));
    }
    secret_env(name)
}

/// `args`: the command-line arguments given to the program.
fn cli_args() -> Result<Result<Rc<Vec<Rc<str>>>, u32>, Fault> {
    let mut items = Vec::new();
    for arg in std::env::args_os().skip(1) {
        match arg.into_string() {
            Ok(s) => items.push(Rc::from(s)),
            Err(_) => return Ok(Err(2)),
        }
    }
    Ok(Ok(Rc::new(items)))
}

/// `read_stdin`: reads standard input as UTF-8 text, capped at 16 MiB.
fn read_stdin() -> Result<Result<Rc<str>, u32>, Fault> {
    use std::io::Read;
    const MAX_STDIN_BYTES: u64 = 16 * 1024 * 1024;
    let mut bytes = Vec::new();
    let stdin = std::io::stdin();
    if let Err(e) = stdin.lock().take(MAX_STDIN_BYTES + 1).read_to_end(&mut bytes) {
        return refused(&e);
    }
    if bytes.len() > MAX_STDIN_BYTES as usize {
        return Ok(Err(3));
    }
    Ok(match String::from_utf8(bytes) {
        Ok(s) => Ok(Rc::from(s)),
        Err(_) => Err(2),
    })
}

/// `read_tty_secret`: reads a hidden line directly from `/dev/tty` with echo
/// disabled (fail-closed on non-Unix, missing TTY, or `stty -echo` failure).
fn read_tty_secret(prompt: &str) -> Result<Result<Rc<str>, u32>, Fault> {
    #[cfg(not(unix))]
    {
        let _ = prompt;
        Ok(Err(1))
    }
    #[cfg(unix)]
    {
        use std::fs::{File, OpenOptions};
        use std::io::{ErrorKind as TtyErrKind, Read};
        use std::process::{Command, Stdio};
        const MAX_TTY_SECRET_BYTES: usize = 64 * 1024;
        struct TtyEchoGuard(File);
        impl Drop for TtyEchoGuard {
            fn drop(&mut self) {
                if let Ok(fd) = self.0.try_clone() {
                    let mut cmd = Command::new("stty");
                    for (k, _) in std::env::vars_os() {
                        if is_secret_env_name(&k.to_string_lossy()) {
                            cmd.env_remove(k);
                        }
                    }
                    let _ = cmd.arg("echo").stdin(Stdio::from(fd)).stdout(Stdio::null()).stderr(Stdio::null()).status();
                }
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
        let stty_in = match tty.try_clone() { Ok(f) => f, Err(e) => return refused(&e) };
        let guard_fd = match tty.try_clone() { Ok(f) => f, Err(e) => return refused(&e) };
        let mut stty_off = Command::new("stty");
        for (k, _) in std::env::vars_os() {
            if is_secret_env_name(&k.to_string_lossy()) {
                stty_off.env_remove(k);
            }
        }
        let off_status = match stty_off.arg("-echo").stdin(Stdio::from(stty_in)).stdout(Stdio::null()).stderr(Stdio::null()).status() {
            Ok(s) => s,
            Err(e) => return refused(&e),
        };
        if !off_status.success() {
            return Ok(Err(3));
        }
        let guard = TtyEchoGuard(guard_fd);
        let mut bytes = Vec::new();
        let mut buf = [0u8; 1];
        loop {
            match tty.read(&mut buf) {
                Ok(0) => break,
                Ok(_) => {
                    if buf[0] == b'\n' { break; }
                    if bytes.len() >= MAX_TTY_SECRET_BYTES {
                        drop(guard);
                        let _ = tty.write_all(b"\n").and_then(|()| tty.flush());
                        return Ok(Err(3));
                    }
                    bytes.push(buf[0]);
                }
                Err(e) if e.kind() == TtyErrKind::Interrupted => continue,
                Err(e) => {
                    drop(guard);
                    let _ = tty.write_all(b"\n").and_then(|()| tty.flush());
                    return refused(&e);
                }
            }
        }
        drop(guard);
        let _ = tty.write_all(b"\n").and_then(|()| tty.flush());
        if bytes.last() == Some(&b'\r') { bytes.pop(); }
        Ok(match String::from_utf8(bytes) {
            Ok(s) => Ok(Rc::from(s)),
            Err(_) => Err(2),
        })
    }
}
"##;

/// Demand-driven guarded filesystem and scoped TempDir helpers.
const RUNTIME_FS: &str = r##"
type FsDirId = (u64, u64);

static FS_MINTED_TEMP_DIRS: std::sync::OnceLock<std::sync::Mutex<std::collections::BTreeMap<std::path::PathBuf, FsDirId>>> =
    std::sync::OnceLock::new();
static FS_TEMP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn fs_minted_temp_dirs() -> &'static std::sync::Mutex<std::collections::BTreeMap<std::path::PathBuf, FsDirId>> {
    FS_MINTED_TEMP_DIRS.get_or_init(|| std::sync::Mutex::new(std::collections::BTreeMap::new()))
}

fn fs_dir_identity(meta: &std::fs::Metadata) -> Option<FsDirId> {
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

fn fs_is_private_dir_mode(meta: &std::fs::Metadata) -> bool {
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

fn fs_resolve_leaf_without_following(path: &str) -> Option<std::path::PathBuf> {
    let p = std::path::Path::new(path);
    let leaf = p.file_name()?;
    let parent = match p.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => std::path::Path::new("."),
    };
    let canon_parent = std::fs::canonicalize(parent).ok()?;
    Some(canon_parent.join(leaf))
}

fn fs_valid_path(path: &str) -> bool {
    !path.is_empty() && !path.contains('\0')
}

fn fs_valid_mkdir_path(path: &str) -> bool {
    use std::path::{Component, Path};
    fs_valid_path(path)
        && !Path::new(path)
            .components()
            .any(|c| matches!(c, Component::ParentDir))
}

fn fs_valid_temp_prefix(prefix: &str) -> bool {
    !prefix.is_empty()
        && prefix.len() <= 64
        && !prefix.contains(['/', '\\', ':', '\0'])
        && !prefix.contains("..")
}

fn fs_create_private_dir(path: &std::path::Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

fn fs_temp_base() -> std::path::PathBuf {
    match std::env::var_os("TMPDIR") {
        Some(dir) if !dir.is_empty() => std::path::PathBuf::from(dir),
        _ => std::env::temp_dir(),
    }
}

fn fs_path_exists(path: &str) -> Result<Result<bool, u32>, Fault> {
    if !fs_valid_path(path) {
        return Ok(Err(1));
    }
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(Ok(true)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Ok(false)),
        Err(e) => refused(&e),
    }
}

fn fs_is_file(path: &str) -> Result<Result<bool, u32>, Fault> {
    if !fs_valid_path(path) {
        return Ok(Err(1));
    }
    match std::fs::metadata(path) {
        Ok(meta) => Ok(Ok(meta.is_file())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Ok(false)),
        Err(e) => refused(&e),
    }
}

fn fs_is_dir(path: &str) -> Result<Result<bool, u32>, Fault> {
    if !fs_valid_path(path) {
        return Ok(Err(1));
    }
    match std::fs::metadata(path) {
        Ok(meta) => Ok(Ok(meta.is_dir())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Ok(false)),
        Err(e) => refused(&e),
    }
}

fn fs_list_dir(path: &str) -> Result<Result<Rc<Vec<Rc<str>>>, u32>, Fault> {
    if !fs_valid_path(path) {
        return Ok(Err(1));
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
            return Ok(Err(2));
        };
        names.push(name);
    }
    names.sort();
    Ok(Ok(Rc::new(names.into_iter().map(Rc::from).collect())))
}

fn fs_mkdir_p(path: &str) -> Result<Result<(), u32>, Fault> {
    if !fs_valid_mkdir_path(path) {
        return Ok(Err(1));
    }
    match std::fs::create_dir_all(path) {
        Ok(()) => Ok(Ok(())),
        Err(e) => refused(&e),
    }
}

fn fs_cwd() -> Result<Result<Rc<str>, u32>, Fault> {
    let dir = match std::env::current_dir() {
        Ok(dir) => dir,
        Err(e) => return refused(&e),
    };
    Ok(match dir.into_os_string().into_string() {
        Ok(s) => Ok(Rc::from(s)),
        Err(_) => Err(2),
    })
}

fn fs_realpath(path: &str) -> Result<Result<Rc<str>, u32>, Fault> {
    if !fs_valid_path(path) {
        return Ok(Err(1));
    }
    let canon = match std::fs::canonicalize(path) {
        Ok(canon) => canon,
        Err(e) => return refused(&e),
    };
    Ok(match canon.into_os_string().into_string() {
        Ok(s) => Ok(Rc::from(s)),
        Err(_) => Err(2),
    })
}

fn fs_mktemp_dir(prefix: &str) -> Result<Result<Rc<str>, u32>, Fault> {
    if !cfg!(unix) || !fs_valid_temp_prefix(prefix) {
        return Ok(Err(1));
    }
    let base = match std::fs::canonicalize(fs_temp_base()) {
        Ok(b) => b,
        Err(e) => return refused(&e),
    };
    let pid = std::process::id();
    for _ in 0..10_000 {
        let seq = FS_TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let candidate = base.join(format!("{prefix}-{pid}-{seq}"));
        match fs_create_private_dir(&candidate) {
            Ok(()) => {
                let meta = match std::fs::symlink_metadata(&candidate) {
                    Ok(m) => m,
                    Err(e) => {
                        let _ = std::fs::remove_dir(&candidate);
                        return refused(&e);
                    }
                };
                if meta.file_type().is_symlink()
                    || !meta.file_type().is_dir()
                    || !fs_is_private_dir_mode(&meta)
                {
                    return Ok(Err(1));
                }
                let Some(id) = fs_dir_identity(&meta) else {
                    let _ = std::fs::remove_dir(&candidate);
                    return Ok(Err(1));
                };
                let Ok(path_str) = candidate.clone().into_os_string().into_string() else {
                    let _ = std::fs::remove_dir(&candidate);
                    return Ok(Err(2));
                };
                fs_minted_temp_dirs()
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .insert(candidate, id);
                return Ok(Ok(Rc::from(path_str)));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return refused(&e),
        }
    }
    Ok(Err(3))
}

fn fs_remove_temp_dir(path: &str) -> Result<Result<(), u32>, Fault> {
    if !fs_valid_path(path) {
        return Ok(Err(1));
    }
    if fs_minted_temp_dirs()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_empty()
    {
        return Ok(Err(1));
    }
    let Some(key) = fs_resolve_leaf_without_following(path) else {
        return Ok(Err(1));
    };
    let Some(expected_id) = fs_minted_temp_dirs()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&key)
    else {
        return Ok(Err(1));
    };
    let Ok(meta) = std::fs::symlink_metadata(&key) else {
        return Ok(Err(1));
    };
    if meta.file_type().is_symlink()
        || !meta.file_type().is_dir()
        || fs_dir_identity(&meta) != Some(expected_id)
    {
        return Ok(Err(1));
    }
    match std::fs::remove_dir_all(&key) {
        Ok(()) => Ok(Ok(())),
        Err(e) => refused(&e),
    }
}

fn fs_file_size(path: &str) -> Result<Result<u64, u32>, Fault> {
    if !fs_valid_path(path) {
        return Ok(Err(1));
    }
    match std::fs::metadata(path) {
        Ok(meta) => Ok(Ok(meta.len())),
        Err(e) => refused(&e),
    }
}

fn fs_is_symlink(path: &str) -> Result<Result<bool, u32>, Fault> {
    if !fs_valid_path(path) {
        return Ok(Err(1));
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) => Ok(Ok(meta.file_type().is_symlink())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Ok(false)),
        Err(e) => refused(&e),
    }
}

fn fs_is_executable(path: &str) -> Result<Result<bool, u32>, Fault> {
    if !fs_valid_path(path) {
        return Ok(Err(1));
    }
    #[cfg(not(unix))]
    {
        Ok(Err(1))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match std::fs::metadata(path) {
            Ok(meta) => Ok(Ok(meta.is_file() && (meta.mode() & 0o111) != 0)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Ok(false)),
            Err(e) => refused(&e),
        }
    }
}

fn fs_chmod_mode(path: &str, mode: u64) -> Result<Result<(), u32>, Fault> {
    if !fs_valid_path(path) || mode > 0o7777 {
        return Ok(Err(1));
    }
    #[cfg(not(unix))]
    {
        Ok(Err(1))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode as u32)) {
            Ok(()) => Ok(Ok(())),
            Err(e) => refused(&e),
        }
    }
}

fn fs_copy_file(src: &str, dst: &str) -> Result<Result<u64, u32>, Fault> {
    if !fs_valid_path(src) || !fs_valid_path(dst) {
        return Ok(Err(1));
    }
    match std::fs::copy(src, dst) {
        Ok(bytes) => Ok(Ok(bytes)),
        Err(e) => refused(&e),
    }
}

fn fs_rename_file(src: &str, dst: &str) -> Result<Result<(), u32>, Fault> {
    if !fs_valid_path(src) || !fs_valid_path(dst) {
        return Ok(Err(1));
    }
    match std::fs::rename(src, dst) {
        Ok(()) => Ok(Ok(())),
        Err(e) => refused(&e),
    }
}

fn fs_walk_dir(root: &str) -> Result<Result<Rc<Vec<Rc<str>>>, u32>, Fault> {
    const MAX_WALK_DEPTH: usize = 128;
    const MAX_WALK_ENTRIES: usize = 100_000;
    if !fs_valid_path(root) {
        return Ok(Err(1));
    }
    match std::fs::metadata(root) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Ok(Err(3)),
        Err(e) => return refused(&e),
    }
    let mut stack = vec![(std::path::PathBuf::from(root), String::new(), 0usize)];
    let mut out = Vec::new();
    while let Some((dir, prefix, depth)) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) => return refused(&e),
        };
        for item in entries {
            let entry = match item {
                Ok(e) => e,
                Err(e) => return refused(&e),
            };
            let Ok(name) = entry.file_name().into_string() else {
                return Ok(Err(2));
            };
            if out.len() >= MAX_WALK_ENTRIES {
                return Ok(Err(3));
            }
            let rel = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
            let ft = match entry.file_type() {
                Ok(t) => t,
                Err(e) => return refused(&e),
            };
            if ft.is_dir() && !ft.is_symlink() {
                if depth >= MAX_WALK_DEPTH {
                    return Ok(Err(3));
                }
                stack.push((entry.path(), rel.clone(), depth + 1));
            }
            out.push(rel);
        }
    }
    out.sort();
    Ok(Ok(Rc::new(out.into_iter().map(Rc::from).collect())))
}
"##;

/// Demand-driven process helpers (direct OS exec without a shell).
const RUNTIME_PROC: &str = r##"
const MAX_PROC_OUTPUT: u64 = 16 * 1024 * 1024;

fn scrub_secret_env(cmd: &mut std::process::Command) {
    for (k, _) in std::env::vars_os() {
        if is_secret_env_name(&k.to_string_lossy()) {
            cmd.env_remove(k);
        }
    }
}

fn proc_drain<R: std::io::Read + Send + 'static>(pipe: Option<R>) -> std::io::Result<std::thread::JoinHandle<std::io::Result<Vec<u8>>>> {
    std::thread::Builder::new().spawn(move || {
        use std::io::Read;
        let mut buf = Vec::new();
        if let Some(r) = pipe { r.take(MAX_PROC_OUTPUT + 1).read_to_end(&mut buf)?; }
        Ok(buf)
    })
}

fn proc_finish(h: std::thread::JoinHandle<std::io::Result<Vec<u8>>>) -> Result<Result<Vec<u8>, u32>, Fault> {
    match h.join() {
        Ok(Ok(bytes)) if bytes.len() > MAX_PROC_OUTPUT as usize => Ok(Err(3)),
        Ok(Ok(bytes)) => Ok(Ok(bytes)),
        Ok(Err(e)) => refused(&e),
        Err(_) => Ok(Err(3)),
    }
}

fn proc_join_one(h: std::thread::JoinHandle<std::io::Result<Vec<u8>>>) {
    let start = std::time::Instant::now();
    let grace = std::time::Duration::from_millis(50);
    while !h.is_finished() {
        let rem = grace.saturating_sub(start.elapsed());
        if rem.is_zero() { return; }
        std::thread::sleep(rem.min(std::time::Duration::from_millis(5)));
    }
    let _ = h.join();
}

fn proc_wait_drains_for(
    a: &std::thread::JoinHandle<std::io::Result<Vec<u8>>>,
    b: &std::thread::JoinHandle<std::io::Result<Vec<u8>>>,
    grace: std::time::Duration,
) -> bool {
    let start = std::time::Instant::now();
    while !(a.is_finished() && b.is_finished()) {
        let rem = grace.saturating_sub(start.elapsed());
        if rem.is_zero() { return false; }
        std::thread::sleep(rem.min(std::time::Duration::from_millis(5)));
    }
    true
}

fn proc_join_briefly(
    a: std::thread::JoinHandle<std::io::Result<Vec<u8>>>,
    b: std::thread::JoinHandle<std::io::Result<Vec<u8>>>,
    grace: std::time::Duration,
) {
    let _ = proc_wait_drains_for(&a, &b, grace);
    if a.is_finished() { let _ = a.join(); }
    if b.is_finished() { let _ = b.join(); }
}

fn proc_capture_child(
    mut child: std::process::Child,
) -> Result<Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>), u32>, Fault> {
    let out_reader = match proc_drain(child.stdout.take()) {
        Ok(h) => h,
        Err(e) => { let _ = child.kill(); let _ = child.wait(); return refused(&e); }
    };
    let err_reader = match proc_drain(child.stderr.take()) {
        Ok(h) => h,
        Err(e) => { let _ = child.kill(); let _ = child.wait(); proc_join_one(out_reader); return refused(&e); }
    };
    let status = match child.wait() {
        Ok(s) => s,
        Err(e) => {
            let _ = child.kill(); let _ = child.wait();
            proc_join_briefly(out_reader, err_reader, std::time::Duration::from_millis(50));
            return refused(&e);
        }
    };
    let stdout = match proc_finish(out_reader)? {
        Ok(b) => b,
        Err(code) => { proc_join_one(err_reader); return Ok(Err(code)); }
    };
    let stderr = match proc_finish(err_reader)? {
        Ok(b) => b,
        Err(code) => return Ok(Err(code)),
    };
    Ok(Ok((status, stdout, stderr)))
}

fn proc_exec(prog: &str, args: &[Rc<str>]) -> Result<Result<(i64, Rc<str>, Rc<str>), u32>, Fault> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(prog);
    scrub_secret_env(&mut cmd);
    let child = match cmd.args(args.iter().map(|s| &**s)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => return refused(&e),
    };
    let (status, out_bytes, err_bytes) = match proc_capture_child(child)? {
        Ok(r) => r,
        Err(code) => return Ok(Err(code)),
    };
    let (Ok(stdout), Ok(stderr)) = (String::from_utf8(out_bytes), String::from_utf8(err_bytes)) else {
        return Ok(Err(2));
    };
    Ok(Ok((i64::from(status.code().unwrap_or(-1)), Rc::from(stdout), Rc::from(stderr))))
}

fn proc_exec_ok(prog: &str, args: &[Rc<str>]) -> Result<Result<Rc<str>, u32>, Fault> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(prog);
    scrub_secret_env(&mut cmd);
    let mut child = match cmd.args(args.iter().map(|s| &**s)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() {
        Ok(c) => c,
        Err(e) => return refused(&e),
    };
    let mut out_bytes = Vec::new();
    if let Some(r) = child.stdout.take() {
        if let Err(e) = r.take(MAX_PROC_OUTPUT + 1).read_to_end(&mut out_bytes) {
            let _ = child.kill(); let _ = child.wait();
            return refused(&e);
        }
    }
    let status = match child.wait() {
        Ok(s) => s,
        Err(e) => return refused(&e),
    };
    if !status.success() || out_bytes.len() > MAX_PROC_OUTPUT as usize { return Ok(Err(3)); }
    Ok(match String::from_utf8(out_bytes) {
        Ok(stdout) => Ok(Rc::from(stdout)),
        Err(_) => Err(2),
    })
}

fn proc_pipe(p1: &str, a1: &[Rc<str>], p2: &str, a2: &[Rc<str>]) -> Result<Result<(i64, Rc<str>, Rc<str>), u32>, Fault> {
    use std::process::{Command, Stdio};
    let mut cmd1 = Command::new(p1);
    scrub_secret_env(&mut cmd1);
    let mut c1 = match cmd1.args(a1.iter().map(|s| &**s)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => return refused(&e),
    };
    let Some(c1_stdout) = c1.stdout.take() else {
        let _ = c1.kill(); let _ = c1.wait();
        return Ok(Err(3));
    };
    let err1 = match proc_drain(c1.stderr.take()) {
        Ok(h) => h,
        Err(e) => { drop(c1_stdout); let _ = c1.kill(); let _ = c1.wait(); return refused(&e); }
    };
    let mut cmd2 = Command::new(p2);
    scrub_secret_env(&mut cmd2);
    cmd2.args(a2.iter().map(|s| &**s)).stdin(Stdio::from(c1_stdout)).stdout(Stdio::piped()).stderr(Stdio::piped());
    let spawn2 = cmd2.spawn();
    drop(cmd2);
    let c2 = match spawn2 {
        Ok(c) => c,
        Err(e) => { let _ = c1.kill(); let _ = c1.wait(); proc_join_one(err1); return refused(&e); }
    };
    let (status2, out2_bytes, err2_bytes) = match proc_capture_child(c2)? {
        Ok(r) => r,
        Err(code) => { let _ = c1.kill(); let _ = c1.wait(); proc_join_one(err1); return Ok(Err(code)); }
    };
    let status1 = match c1.wait() {
        Ok(s) => s,
        Err(e) => { proc_join_one(err1); return refused(&e); }
    };
    let err1_bytes = match proc_finish(err1)? { Ok(b) => b, Err(code) => return Ok(Err(code)) };
    let (Ok(stdout2), Ok(mut stderr), Ok(err2)) = (
        String::from_utf8(out2_bytes),
        String::from_utf8(err1_bytes),
        String::from_utf8(err2_bytes),
    ) else {
        return Ok(Err(2));
    };
    stderr.push_str(&err2);
    let c1_code = i64::from(status1.code().unwrap_or(-1));
    let c2_code = i64::from(status2.code().unwrap_or(-1));
    let code = if c2_code != 0 { c2_code } else { c1_code };
    Ok(Ok((code, Rc::from(stdout2), Rc::from(stderr))))
}

fn proc_exec_timeout(timeout_ms: u64, prog: &str, args: &[Rc<str>]) -> Result<Result<(i64, Rc<str>, Rc<str>), u32>, Fault> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let mut cmd = Command::new(prog);
    scrub_secret_env(&mut cmd);
    let mut child = match cmd.args(args.iter().map(|s| &**s)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => return refused(&e),
    };
    let out_reader = match proc_drain(child.stdout.take()) {
        Ok(h) => h,
        Err(e) => { let _ = child.kill(); let _ = child.wait(); return refused(&e); }
    };
    let err_reader = match proc_drain(child.stderr.take()) {
        Ok(h) => h,
        Err(e) => { let _ = child.kill(); let _ = child.wait(); proc_join_one(out_reader); return refused(&e); }
    };
    let start = Instant::now();
    let limit = Duration::from_millis(timeout_ms);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                let rem = limit.saturating_sub(start.elapsed());
                if rem.is_zero() {
                    let _ = child.kill(); let _ = child.wait();
                    proc_join_briefly(out_reader, err_reader, Duration::from_millis(50).min(limit));
                    return Ok(Err(3));
                }
                std::thread::sleep(rem.min(Duration::from_millis(5)));
            }
            Err(e) => {
                let _ = child.kill(); let _ = child.wait();
                proc_join_briefly(out_reader, err_reader, Duration::from_millis(50).min(limit));
                return refused(&e);
            }
        }
    };
    let remaining = limit.saturating_sub(start.elapsed());
    if !proc_wait_drains_for(&out_reader, &err_reader, remaining.min(Duration::from_millis(250))) {
        return Ok(Err(3));
    }
    let out_bytes = match proc_finish(out_reader)? { Ok(b) => b, Err(code) => return Ok(Err(code)) };
    let err_bytes = match proc_finish(err_reader)? { Ok(b) => b, Err(code) => return Ok(Err(code)) };
    let (Ok(stdout), Ok(stderr)) = (String::from_utf8(out_bytes), String::from_utf8(err_bytes)) else {
        return Ok(Err(2));
    };
    Ok(Ok((i64::from(status.code().unwrap_or(-1)), Rc::from(stdout), Rc::from(stderr))))
}

fn proc_exec_with(
    prog: &str,
    args: &[Rc<str>],
    cwd: &str,
    env_pairs: &[(Rc<str>, Rc<str>)],
    stdin_data: &str,
) -> Result<Result<(i64, Rc<str>, Rc<str>), u32>, Fault> {
    proc_exec_with_secrets(prog, args, cwd, env_pairs, &[], stdin_data)
}

fn proc_exec_with_secrets(
    prog: &str,
    args: &[Rc<str>],
    cwd: &str,
    env_pairs: &[(Rc<str>, Rc<str>)],
    secret_env_pairs: &[(Rc<str>, Rc<str>)],
    stdin_data: &str,
) -> Result<Result<(i64, Rc<str>, Rc<str>), u32>, Fault> {
    use std::io::ErrorKind;
    use std::process::{Command, Stdio};
    if prog.is_empty() || prog.contains('\0') || (!cwd.is_empty() && cwd.contains('\0')) {
        return Ok(Err(1));
    }
    for (k, v) in env_pairs.iter().chain(secret_env_pairs.iter()) {
        if k.is_empty() || k.contains(['=', '\0']) || v.contains('\0') {
            return Ok(Err(1));
        }
    }
    for (k, _) in env_pairs {
        if secret_env_pairs.iter().any(|(sk, _)| &**sk == &**k) {
            return Ok(Err(1));
        }
    }
    let mut cmd = Command::new(prog);
    scrub_secret_env(&mut cmd);
    cmd.args(args.iter().map(|s| &**s));
    if !cwd.is_empty() {
        cmd.current_dir(cwd);
    }
    for (k, v) in env_pairs {
        cmd.env(&**k, &**v);
    }
    for (k, v) in secret_env_pairs {
        cmd.env(&**k, &**v);
    }
    let has_stdin = !stdin_data.is_empty();
    let mut child = match cmd
        .stdin(if has_stdin { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return refused(&e),
    };
    let out_reader = match proc_drain(child.stdout.take()) {
        Ok(h) => h,
        Err(e) => { let _ = child.kill(); let _ = child.wait(); return refused(&e); }
    };
    let err_reader = match proc_drain(child.stderr.take()) {
        Ok(h) => h,
        Err(e) => { let _ = child.kill(); let _ = child.wait(); proc_join_one(out_reader); return refused(&e); }
    };
    if has_stdin {
        if let Some(mut child_in) = child.stdin.take() {
            if let Err(e) = child_in.write_all(stdin_data.as_bytes()) {
                if e.kind() != ErrorKind::BrokenPipe {
                    drop(child_in);
                    let _ = child.kill(); let _ = child.wait();
                    proc_join_briefly(out_reader, err_reader, std::time::Duration::from_millis(50));
                    return refused(&e);
                }
            }
        }
    }
    let status = match child.wait() {
        Ok(s) => s,
        Err(e) => {
            let _ = child.kill(); let _ = child.wait();
            proc_join_briefly(out_reader, err_reader, std::time::Duration::from_millis(50));
            return refused(&e);
        }
    };
    let out_bytes = match proc_finish(out_reader)? { Ok(b) => b, Err(code) => { proc_join_one(err_reader); return Ok(Err(code)); } };
    let err_bytes = match proc_finish(err_reader)? { Ok(b) => b, Err(code) => return Ok(Err(code)) };
    let (Ok(stdout), Ok(stderr)) = (String::from_utf8(out_bytes), String::from_utf8(err_bytes)) else {
        return Ok(Err(2));
    };
    Ok(Ok((i64::from(status.code().unwrap_or(-1)), Rc::from(stdout), Rc::from(stderr))))
}
"##;

/// `json_get`: parses JSON and walks a dot-separated path.
const RUNTIME_JSON: &str = r##"
fn json_get(src: &str, path: &str) -> Result<Result<Rc<str>, u32>, Fault> {
    use std::collections::HashSet;
    use std::fmt::Write as _;
    const MAX_DEPTH: u32 = 64;
    enum Json { Null, Bool(bool), Int(i64), Big(u64), Float(f64), Str(String), Array(Vec<Json>), Object(Vec<(String, Json)>) }
    fn write_str(s: &str, out: &mut String) {
        out.push('"');
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => { let _ = write!(out, "\\u{:04x}", c as u32); }
                c => out.push(c),
            }
        }
        out.push('"');
    }
    fn write_val(v: &Json, out: &mut String) {
        match v {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(n) => { let _ = write!(out, "{n}"); }
            Json::Big(n) => { let _ = write!(out, "{n}"); }
            Json::Float(x) if x.is_finite() => { let _ = write!(out, "{x:?}"); }
            Json::Float(_) => out.push_str("null"),
            Json::Str(s) => write_str(s, out),
            Json::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 { out.push(','); }
                    write_val(item, out);
                }
                out.push(']');
            }
            Json::Object(members) => {
                out.push('{');
                for (i, (k, v)) in members.iter().enumerate() {
                    if i > 0 { out.push(','); }
                    write_str(k, out);
                    out.push(':');
                    write_val(v, out);
                }
                out.push('}');
            }
        }
    }
    struct Reader<'a> { src: &'a [u8], text: &'a str, at: usize }
    impl Reader<'_> {
        fn peek(&self) -> Option<u8> { self.src.get(self.at).copied() }
        fn space(&mut self) { while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) { self.at += 1; } }
        fn eat(&mut self, b: u8) -> bool { if self.peek() == Some(b) { self.at += 1; true } else { false } }
        fn word(&mut self, w: &str, v: Json) -> Result<Json, ()> {
            if self.text.get(self.at..).is_some_and(|t| t.starts_with(w)) { self.at += w.len(); Ok(v) } else { Err(()) }
        }
        fn value(&mut self, d: u32) -> Result<Json, ()> {
            match self.peek() {
                Some(b'n') => self.word("null", Json::Null),
                Some(b't') => self.word("true", Json::Bool(true)),
                Some(b'f') => self.word("false", Json::Bool(false)),
                Some(b'"') => self.string().map(Json::Str),
                Some(b'-' | b'0'..=b'9') => self.number(),
                Some(b'[' | b'{') if d >= MAX_DEPTH => Err(()),
                Some(b'[') => self.array(d + 1),
                Some(b'{') => self.object(d + 1),
                _ => Err(()),
            }
        }
        fn array(&mut self, d: u32) -> Result<Json, ()> {
            self.at += 1;
            let mut items = Vec::new();
            self.space();
            if self.eat(b']') { return Ok(Json::Array(items)); }
            loop {
                self.space();
                items.push(self.value(d)?);
                self.space();
                if self.eat(b']') { return Ok(Json::Array(items)); }
                if !self.eat(b',') { return Err(()); }
            }
        }
        fn object(&mut self, d: u32) -> Result<Json, ()> {
            self.at += 1;
            let mut members = Vec::new();
            let mut names = HashSet::new();
            self.space();
            if self.eat(b'}') { return Ok(Json::Object(members)); }
            loop {
                self.space();
                if self.peek() != Some(b'"') { return Err(()); }
                let name = self.string()?;
                if !names.insert(name.clone()) { return Err(()); }
                self.space();
                if !self.eat(b':') { return Err(()); }
                self.space();
                members.push((name, self.value(d)?));
                self.space();
                if self.eat(b'}') { return Ok(Json::Object(members)); }
                if !self.eat(b',') { return Err(()); }
            }
        }
        fn digits(&mut self) -> usize {
            let start = self.at;
            while matches!(self.peek(), Some(b'0'..=b'9')) { self.at += 1; }
            self.at - start
        }
        fn number(&mut self) -> Result<Json, ()> {
            let start = self.at;
            self.eat(b'-');
            let lead = self.peek();
            let whole = self.digits();
            if whole == 0 || (whole > 1 && lead == Some(b'0')) { return Err(()); }
            let mut exact = true;
            if self.eat(b'.') { exact = false; if self.digits() == 0 { return Err(()); } }
            if self.eat(b'e') || self.eat(b'E') {
                exact = false;
                let _ = self.eat(b'+') || self.eat(b'-');
                if self.digits() == 0 { return Err(()); }
            }
            let text = self.text.get(start..self.at).unwrap_or("");
            if text == "-0" { return Ok(Json::Float(-0.0)); }
            if let (true, Ok(n)) = (exact, text.parse::<i64>()) { return Ok(Json::Int(n)); }
            if let (true, Ok(n)) = (exact, text.parse::<u64>()) { return Ok(Json::Big(n)); }
            match text.parse::<f64>() { Ok(x) if x.is_finite() => Ok(Json::Float(x)), _ => Err(()) }
        }
        fn hex4(&mut self) -> Result<u32, ()> {
            let digits = self.text.get(self.at..self.at + 4).ok_or(())?;
            if !digits.bytes().all(|b| b.is_ascii_hexdigit()) { return Err(()); }
            let n = u32::from_str_radix(digits, 16).map_err(|_| ())?;
            self.at += 4;
            Ok(n)
        }
        fn escape(&mut self) -> Result<char, ()> {
            let c = match self.peek() {
                Some(b'"') => '"',
                Some(b'\\') => '\\',
                Some(b'/') => '/',
                Some(b'b') => '\u{8}',
                Some(b'f') => '\u{c}',
                Some(b'n') => '\n',
                Some(b'r') => '\r',
                Some(b't') => '\t',
                Some(b'u') => {
                    self.at += 1;
                    let first = self.hex4()?;
                    let code = if (0xD800..=0xDBFF).contains(&first) {
                        if !(self.eat(b'\\') && self.eat(b'u')) { return Err(()); }
                        let second = self.hex4()?;
                        if !(0xDC00..=0xDFFF).contains(&second) { return Err(()); }
                        0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                    } else { first };
                    return char::from_u32(code).ok_or(());
                }
                _ => return Err(()),
            };
            self.at += 1;
            Ok(c)
        }
        fn string(&mut self) -> Result<String, ()> {
            self.at += 1;
            let mut out = String::new();
            loop {
                let run = self.at;
                while self.peek().is_some_and(|b| b != b'"' && b != b'\\' && b >= 0x20) { self.at += 1; }
                out.push_str(self.text.get(run..self.at).unwrap_or(""));
                match self.peek() {
                    Some(b'"') => { self.at += 1; return Ok(out); }
                    Some(b'\\') => { self.at += 1; out.push(self.escape()?); }
                    _ => return Err(()),
                }
            }
        }
    }
    let mut r = Reader { src: src.as_bytes(), text: src, at: 0 };
    r.space();
    let Ok(root) = r.value(0) else { return Ok(Err(2)); };
    r.space();
    if r.at != r.src.len() { return Ok(Err(2)); }
    let mut cur = &root;
    let path = path.strip_prefix('.').unwrap_or(path);
    if !path.is_empty() {
        for seg in path.split('.') {
            let next = match cur {
                Json::Object(members) => members.iter().find(|(k, _)| k == seg).map(|(_, v)| v),
                Json::Array(items) => {
                    if !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit()) {
                        seg.parse::<usize>().ok().and_then(|i| items.get(i))
                    } else { None }
                }
                _ => None,
            };
            let Some(v) = next else { return Ok(Err(0)); };
            cur = v;
        }
    }
    let out = match cur {
        Json::Str(s) => s.clone(),
        other => { let mut s = String::new(); write_val(other, &mut s); s }
    };
    Ok(Ok(Rc::from(out)))
}
"##;

const RUNTIME_MATCHES: &str = r##"
/// `secret.matches`: whether the two texts are the same. Every byte of
/// `public` is compared, whatever the earlier ones gave.
fn matches(secret: &str, public: &str) -> bool {
    use std::hint::black_box;
    let (secret, public) = (secret.as_bytes(), public.as_bytes());
    let mut differ = u8::from(secret.len() != public.len());
    for (i, byte) in public.iter().enumerate() {
        let other = if secret.is_empty() { 0 } else { secret[i % secret.len()] };
        differ = black_box(differ | (byte ^ other));
    }
    black_box(differ) == 0
}
"##;

const RUNTIME_WHOLE: &str = r##"
macro_rules! whole {
    ($div:ident, $rem:ident, $t:ty) => {
        fn $div(x: $t, y: $t) -> Result<$t, Fault> {
            if y == 0 { return Err(Fault::DivideByZero); }
            x.checked_div(y).ok_or(Fault::Overflow)
        }
        fn $rem(x: $t, y: $t) -> Result<$t, Fault> {
            if y == 0 { return Err(Fault::DivideByZero); }
            x.checked_rem(y).ok_or(Fault::Overflow)
        }
    };
}
whole!(div_i64, rem_i64, i64);
whole!(div_u64, rem_u64, u64);
"##;

const RUNTIME_AT: &str = r##"
fn at(index: i128, len: usize) -> Result<usize, Fault> {
    match usize::try_from(index) {
        Ok(at) if at < len => Ok(at),
        _ => Err(Fault::Index { index, len }),
    }
}
"##;

/// Two values that are both there: no jump on x86-64, where the compiler would
/// make one of an `if`. On arm64 it makes none, and the hint makes it compare
/// twice.
const RUNTIME_CHOOSE: &str = r##"
#[inline(always)]
fn choose<T>(first: bool, a: T, b: T) -> T {
    if cfg!(target_arch = "x86_64") { return std::hint::select_unpredictable(first, a, b); }
    if first { a } else { b }
}
"##;

/// What `window::chunks` splits a vector with: the rows from `lo` to `hi` of
/// `size` elements each, if all are in `v`.
const RUNTIME_ROWS: &str = r##"
fn rows<T>(v: &[T], lo: u64, hi: u64, size: u64) -> Option<std::slice::ChunksExact<'_, T>> {
    let at = |row: u64| usize::try_from(row.checked_mul(size)?).ok();
    let size = usize::try_from(size).ok().filter(|size| *size > 0)?;
    Some(v.get(at(lo)?..at(hi.max(lo))?)?.chunks_exact(size))
}
"##;

/// The strips from number `lo` up to `hi` of `v`, of `K` elements each, if all
/// are in `v`.
const RUNTIME_STRIPS: &str = r##"
fn strips<T, const K: usize>(v: &[T], lo: u64, hi: u64) -> Option<&[[T; K]]> {
    let (lo, hi) = (usize::try_from(lo).ok()?, usize::try_from(hi).ok()?);
    v.as_chunks::<K>().0.get(lo..hi)
}
"##;

const RUNTIME_ZEROS: &str = r##"
fn zeros(n: u64) -> Result<Rc<Vec<f64>>, Fault> {
    let n = usize::try_from(n).map_err(|_| Fault::Memory)?;
    // Large, with room to spare: take pages the system has zeroed. The probe is over 32 MiB so that
    // freeing it does not make glibc serve later vectors from its heap and clear them by hand.
    if n >= 1 << 14 {
        let mut probe: Vec<f64> = Vec::new();
        let room = probe.try_reserve_exact(n.max((1 << 22) + 512)).is_ok();
        std::hint::black_box(&probe);
        drop(probe);
        if room { return Ok(Rc::new(vec![0.0; n])); }
    }
    let mut out = Vec::new();
    out.try_reserve_exact(n).map_err(|_| Fault::Memory)?;
    out.resize(n, 0.0);
    Ok(Rc::new(out))
}
"##;

const RUNTIME_FILL: &str = r##"
fn fill<T: Clone>(n: u64, v: T) -> Result<Rc<Vec<T>>, Fault> {
    let n = usize::try_from(n).map_err(|_| Fault::Memory)?;
    if std::mem::size_of::<T>() == 0 {
        Vec::<u8>::new().try_reserve_exact(n).map_err(|_| Fault::Memory)?;
    }
    let mut out = Vec::new();
    out.try_reserve_exact(n).map_err(|_| Fault::Memory)?;
    out.resize(n, v);
    Ok(Rc::new(out))
}
"##;

/// Beside `zeros` and `fill`: see `again`.
const RUNTIME_ZEROS_AGAIN: &str = r##"
fn zeros_again(v: &mut Rc<Vec<f64>>, n: u64) -> Result<(), Fault> {
    match Rc::get_mut(v) {
        // A large one is made anew: the system has pages of zeros.
        Some(old) if n < 1 << 14 && old.len() as u64 == n => old.fill(0.0),
        _ => *v = zeros(n)?,
    }
    Ok(())
}
"##;

const RUNTIME_FILL_AGAIN: &str = r##"
fn fill_again<T: Clone>(v: &mut Rc<Vec<T>>, n: u64, x: T) -> Result<(), Fault> {
    match Rc::get_mut(v) {
        Some(old) if old.len() as u64 == n => old.fill(x),
        _ => *v = fill(n, x)?,
    }
    Ok(())
}
"##;

const RUNTIME_ZIP: &str = r##"
fn zip<T: Copy>(a: &[T], b: &[T], f: impl Fn(T, T) -> Result<T, Fault>) -> Result<Rc<Vec<T>>, Fault> {
    if a.len() != b.len() { return Err(Fault::Internal("arithmetic on vectors of two lengths")); }
    let out: Result<Vec<T>, Fault> = a.iter().zip(b).map(|(x, y)| f(*x, *y)).collect();
    Ok(Rc::new(out?))
}
"##;

const RUNTIME_EACH: &str = r##"
fn each<T: Copy>(a: &[T], f: impl Fn(T) -> Result<T, Fault>) -> Result<Rc<Vec<T>>, Fault> {
    let out: Result<Vec<T>, Fault> = a.iter().map(|x| f(*x)).collect();
    Ok(Rc::new(out?))
}
"##;

const RUNTIME_WRAP: &str = r##"fn wrap(out: &mut String, text: String, wrap: bool) { if wrap { out.push('('); } out.push_str(&text); if wrap { out.push(')'); } }
"##;

const RUNTIME_QUOTED: &str = r##"
fn quoted(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_ascii_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}
"##;

/// Kept as an alias to `RUNTIME_IO` for existing error-kind coverage tests.
#[cfg(test)]
pub(super) const RUNTIME: &str = RUNTIME_IO;

/// Names that need the I/O part.
const IO: &[&str] = &[
    "rt.print(",
    "eprint(",
    "read_file(",
    "write_file(",
    "append_file(",
    "remove_file(",
    "exit_process(",
    "secret_env(",
    "public_env(",
    "cli_args(",
    "read_stdin(",
    "read_tty_secret(",
    "fs_",
    "proc_",
];

/// Names that need the filesystem part.
const FS: &[&str] = &["fs_"];

/// Names that need the process part.
const PROC: &[&str] = &["proc_"];

/// Names that need the whole-number division part.
const WHOLE: &[&str] = &["div_i64(", "rem_i64(", "div_u64(", "rem_u64("];

/// Names that need the deterministic math part.
const DET_MATH: &[&str] = &[
    "det_exp_f64(",
    "det_ln_f64(",
    "det_sin_f64(",
    "det_cos_f64(",
    "det_tanh_f64(",
    "det_atan2_f64(",
    "det_atan_f64(",
    "det_asin_f64(",
    "det_acos_f64(",
    "det_sinh_f64(",
    "det_cosh_f64(",
    "det_log2_f64(",
    "det_log10_f64(",
    "det_tan_f64(",
    "det_hypot_f64(",
    "det_expm1_f64(",
    "det_ln1p_f64(",
    "det_sigmoid_f64(",
    "det_softplus_f64(",
    "det_clamp_f64(",
    "det_lerp_f64(",
    "det_smoothstep_f64(",
    "det_min_f32(",
    "det_max_f32(",
    "det_clamp_f32(",
    "det_lerp_f32(",
    "det_fma_f32(",
    "det_smoothstep_f32(",
    "det_hypot_f32(",
    "det_exp2_f64(",
    "det_cbrt_f64(",
    "det_erf_f64(",
    "det_gelu_f64(",
    "det_silu_f64(",
    "det_sign_f64(",
    "det_relu_f64(",
    "det_relu_f32(",
    "det_pow_f64(",
    "det_min_f64(",
    "det_max_f64(",
];

/// Demand-driven pure string and integer parsing helpers.
const RUNTIME_STR: &str = r##"
fn ruchy_str_split(s: &str, sep: &str) -> Rc<Vec<Rc<str>>> {
    let parts: Vec<Rc<str>> = if sep.is_empty() {
        s.chars()
            .map(|c| {
                let mut buf = [0u8; 4];
                Rc::from(&*c.encode_utf8(&mut buf))
            })
            .collect()
    } else {
        s.split(sep).map(Rc::from).collect()
    };
    Rc::new(parts)
}

fn ruchy_str_lines(s: &str) -> Rc<Vec<Rc<str>>> {
    Rc::new(s.lines().map(Rc::from).collect())
}

fn ruchy_str_join(sep: &str, xs: &[Rc<str>]) -> Rc<str> {
    let mut out = String::new();
    for (i, item) in xs.iter().enumerate() {
        if i > 0 {
            out.push_str(sep);
        }
        out.push_str(item);
    }
    Rc::from(out)
}

fn ruchy_str_trim(s: &str) -> Rc<str> {
    Rc::from(s.trim())
}

fn ruchy_str_contains(s: &str, needle: &str) -> bool {
    s.contains(needle)
}

fn ruchy_str_starts_with(s: &str, prefix: &str) -> bool {
    s.starts_with(prefix)
}

fn ruchy_str_ends_with(s: &str, suffix: &str) -> bool {
    s.ends_with(suffix)
}

fn ruchy_str_replace(s: &str, from: &str, to: &str) -> Rc<str> {
    Rc::from(s.replace(from, to))
}

fn ruchy_str_slice(s: &str, start: u64, end: u64) -> Rc<str> {
    if start >= end {
        return Rc::from("");
    }
    let Ok(start) = <usize as std::convert::TryFrom<u64>>::try_from(start) else {
        return Rc::from("");
    };
    let end = <usize as std::convert::TryFrom<u64>>::try_from(end).unwrap_or(usize::MAX);
    let mut byte_start = None;
    let mut byte_end = s.len();
    for (ci, (bi, _)) in s.char_indices().enumerate() {
        if ci == start {
            byte_start = Some(bi);
        }
        if ci == end {
            byte_end = bi;
            break;
        }
    }
    match byte_start {
        Some(bs) => Rc::from(&s[bs..byte_end]),
        None => Rc::from(""),
    }
}

fn ruchy_str_parse_int(s: &str) -> Result<Result<i64, u32>, Fault> {
    Ok(match s.parse::<i64>() {
        Ok(n) => Ok(n),
        Err(_) => Err(2),
    })
}

fn ruchy_str_int_to_str(n: i64) -> Rc<str> {
    Rc::from(n.to_string())
}

fn ruchy_str_nat_to_str(n: u64) -> Rc<str> {
    Rc::from(n.to_string())
}

fn ruchy_str_path_join(a: &str, b: &str) -> Rc<str> {
    if b.is_empty() {
        return Rc::from(a);
    }
    if a.is_empty() || b.starts_with('/') {
        return Rc::from(b);
    }
    let trimmed = a.trim_end_matches('/');
    if trimmed.is_empty() {
        Rc::from(format!("/{b}"))
    } else {
        Rc::from(format!("{trimmed}/{b}"))
    }
}

fn ruchy_str_path_dirname(s: &str) -> Rc<str> {
    if s.is_empty() {
        return Rc::from("");
    }
    let trimmed = s.trim_end_matches('/');
    if trimmed.is_empty() {
        return Rc::from("/");
    }
    match trimmed.rfind('/') {
        None => Rc::from("."),
        Some(0) => Rc::from("/"),
        Some(idx) => {
            let parent = trimmed[..idx].trim_end_matches('/');
            Rc::from(if parent.is_empty() { "/" } else { parent })
        }
    }
}

fn ruchy_str_path_basename(s: &str) -> Rc<str> {
    if s.is_empty() {
        return Rc::from("");
    }
    let trimmed = s.trim_end_matches('/');
    if trimmed.is_empty() {
        return Rc::from("/");
    }
    match trimmed.rfind('/') {
        None => Rc::from(trimmed),
        Some(idx) => Rc::from(&trimmed[idx + 1..]),
    }
}

fn ruchy_str_path_ext(s: &str) -> Rc<str> {
    let base = ruchy_str_path_basename(s);
    if base.is_empty() || &*base == "/" || &*base == "." || &*base == ".." {
        return Rc::from("");
    }
    match base.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < base.len() => Rc::from(&base[dot + 1..]),
        _ => Rc::from(""),
    }
}

fn ruchy_str_match_glob(text: &str, pattern: &str) -> bool {
    fn class_match(pat: &[char], start: usize, ch: char) -> Option<(bool, usize)> {
        let mut j = start + 1;
        let negate = matches!(pat.get(j), Some('!' | '^'));
        if negate { j += 1; }
        let first = j;
        let mut matched = false;
        while j < pat.len() {
            if pat[j] == ']' && j > first {
                return Some((if negate { !matched } else { matched }, j + 1));
            }
            let lo = pat[j];
            if j + 2 < pat.len() && pat[j + 1] == '-' && pat[j + 2] != ']' {
                if lo <= ch && ch <= pat[j + 2] { matched = true; }
                j += 3;
            } else {
                if lo == ch { matched = true; }
                j += 1;
            }
        }
        None
    }
    fn atom_match(pat: &[char], pi: usize, ch: char) -> Option<usize> {
        match pat[pi] {
            '?' => Some(pi + 1),
            '\\' => if pi + 1 < pat.len() { (pat[pi + 1] == ch).then_some(pi + 2) } else { ('\\' == ch).then_some(pi + 1) },
            '[' => match class_match(pat, pi, ch) {
                Some((true, next)) => Some(next),
                Some((false, _)) => None,
                None => ('[' == ch).then_some(pi + 1),
            },
            lit => (lit == ch).then_some(pi + 1),
        }
    }
    let t: Vec<char> = text.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let mut star_p: Option<usize> = None;
    let mut star_t: usize = 0;
    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            star_p = Some(pi);
            star_t = ti;
            pi += 1;
        } else if pi < p.len() {
            if let Some(next_pi) = atom_match(&p, pi, t[ti]) {
                pi = next_pi;
                ti += 1;
            } else if let Some(sp) = star_p {
                star_t += 1;
                ti = star_t;
                pi = sp + 1;
            } else {
                return false;
            }
        } else if let Some(sp) = star_p {
            star_t += 1;
            ti = star_t;
            pi = sp + 1;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' { pi += 1; }
    pi == p.len()
}
"##;

const STR: &[&str] = &["ruchy_str_"];

const RUNTIME_TIME_HASH: &str = r##"
static RUCHY_TH_MONO: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn ruchy_th_err(e: &std::io::Error) -> Result<u32, Box<Fault>> {
    match e.kind() {
        std::io::ErrorKind::NotFound => Ok(0),
        std::io::ErrorKind::PermissionDenied => Ok(1),
        std::io::ErrorKind::InvalidData => Ok(2),
        std::io::ErrorKind::OutOfMemory => Err(Box::new(Fault::Memory)),
        _ => Ok(3),
    }
}

fn ruchy_th_now_epoch_ms() -> Result<Result<u64, u32>, Box<Fault>> {
    let Ok(dur) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else {
        return Ok(Err(3));
    };
    let ms = dur.as_millis();
    if ms > u64::MAX as u128 { return Ok(Err(3)); }
    Ok(Ok(ms as u64))
}

fn ruchy_th_now_utc_iso() -> Result<Result<Rc<str>, u32>, Box<Fault>> {
    let Ok(dur) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else {
        return Ok(Err(3));
    };
    let secs = dur.as_secs();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (hour, min, sec) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    Ok(Ok(Rc::from(format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z"))))
}

fn ruchy_th_now_monotonic_ms() -> Result<Result<u64, u32>, Box<Fault>> {
    let start = RUCHY_TH_MONO.get_or_init(std::time::Instant::now);
    let ms = start.elapsed().as_millis();
    if ms > u64::MAX as u128 { return Ok(Err(3)); }
    Ok(Ok(ms as u64))
}

fn ruchy_th_sleep_ms(ms: u64) -> Result<Result<(), u32>, Box<Fault>> {
    if ms > 86_400_000 { return Ok(Err(1)); }
    std::thread::sleep(std::time::Duration::from_millis(ms));
    Ok(Ok(()))
}

struct RuchyThSha256 { h: [u32; 8], buf: [u8; 64], buf_len: usize, total_len: u64 }

impl RuchyThSha256 {
    fn new() -> Self {
        Self {
            h: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19],
            buf: [0u8; 64], buf_len: 0, total_len: 0,
        }
    }
    fn compress(h: &mut [u32; 8], block: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
            0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
            0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
            0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
            0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
            0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
            0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
        ];
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes([block[4*i], block[4*i+1], block[4*i+2], block[4*i+3]]); }
        for i in 16..64 {
            let s0 = w[i-15].rotate_right(7) ^ w[i-15].rotate_right(18) ^ (w[i-15] >> 3);
            let s1 = w[i-2].rotate_right(17) ^ w[i-2].rotate_right(19) ^ (w[i-2] >> 10);
            w[i] = w[i-16].wrapping_add(s0).wrapping_add(w[i-7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(t1); d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        let delta = [a, b, c, d, e, f, g, hh];
        for i in 0..8 { h[i] = h[i].wrapping_add(delta[i]); }
    }
    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 { let b = self.buf; Self::compress(&mut self.h, &b); self.buf_len = 0; }
        }
        while data.len() >= 64 {
            let mut b = [0u8; 64]; b.copy_from_slice(&data[..64]);
            Self::compress(&mut self.h, &b); data = &data[64..];
        }
        if !data.is_empty() { self.buf[..data.len()].copy_from_slice(data); self.buf_len = data.len(); }
    }
    fn finish_hex(mut self) -> Rc<str> {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80; self.buf_len += 1;
        if self.buf_len > 56 { self.buf[self.buf_len..64].fill(0); let b = self.buf; Self::compress(&mut self.h, &b); self.buf_len = 0; }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let b = self.buf; Self::compress(&mut self.h, &b);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(64);
        for word in self.h { for byte in word.to_be_bytes() { out.push(HEX[(byte >> 4) as usize] as char); out.push(HEX[(byte & 0x0f) as usize] as char); } }
        Rc::from(out)
    }
}

fn ruchy_th_sha256_str(s: &str) -> Rc<str> {
    let mut h = RuchyThSha256::new();
    h.update(s.as_bytes());
    h.finish_hex()
}

fn ruchy_th_sha256_file(path: &str) -> Result<Result<Rc<str>, u32>, Box<Fault>> {
    if path.is_empty() || path.as_bytes().contains(&0) { return Ok(Err(1)); }
    let meta = match std::fs::metadata(path) { Ok(m) => m, Err(e) => return Ok(Err(ruchy_th_err(&e)?)) };
    if !meta.file_type().is_file() { return Ok(Err(1)); }
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
    { std::os::unix::fs::OpenOptionsExt::custom_flags(&mut opts, 0o4000); }
    #[cfg(target_os = "macos")]
    { std::os::unix::fs::OpenOptionsExt::custom_flags(&mut opts, 0x0004); }
    let mut f = match opts.open(path) { Ok(f) => f, Err(e) => return Ok(Err(ruchy_th_err(&e)?)) };
    let fmeta = match f.metadata() { Ok(m) => m, Err(e) => return Ok(Err(ruchy_th_err(&e)?)) };
    if !fmeta.file_type().is_file() { return Ok(Err(1)); }
    let mut h = RuchyThSha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        match std::io::Read::read(&mut f, &mut buf) {
            Ok(0) => break,
            Ok(n) => h.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Ok(Err(ruchy_th_err(&e)?)),
        }
    }
    Ok(Ok(h.finish_hex()))
}
"##;

const TIME_HASH: &[&str] = &["ruchy_th_"];

/// The parts of the runtime in the order they are written, each with the
/// names that need it.
const PARTS: &[(&[&str], &str)] = &[
    (IO, RUNTIME_IO),
    (STR, RUNTIME_STR),
    (TIME_HASH, RUNTIME_TIME_HASH),
    (FS, RUNTIME_FS),
    (PROC, RUNTIME_PROC),
    (&["json_get("], RUNTIME_JSON),
    (&["matches("], RUNTIME_MATCHES),
    (&["Held<"], super::held::RUNTIME_HELD),
    (WHOLE, RUNTIME_WHOLE),
    (&["at("], RUNTIME_AT),
    (&["choose("], RUNTIME_CHOOSE),
    (&["rows("], RUNTIME_ROWS),
    (&["strips::<"], RUNTIME_STRIPS),
    (&["zeros(", "zeros_again("], RUNTIME_ZEROS),
    (&["fill(", "fill_again("], RUNTIME_FILL),
    (&["zeros_again("], RUNTIME_ZEROS_AGAIN),
    (&["fill_again("], RUNTIME_FILL_AGAIN),
    (&["zip("], RUNTIME_ZIP),
    (&["each("], RUNTIME_EACH),
    (&["wrap("], RUNTIME_WRAP),
    (&["quoted("], RUNTIME_QUOTED),
];

pub(super) fn assemble_runtime(body: &str, kernels: &str) -> String {
    let has = |names: &[&str]| names.iter().any(|name| body.contains(name));
    let aprender = !kernels.is_empty();
    let need_io = has(IO);
    let need_str = has(STR);
    let mut rt = String::new();
    if aprender || has(&["at(", "rows(", "zeros", "fill", "try_from("]) {
        rt.push_str("use std::convert::TryFrom;\n");
    }
    if aprender
        || need_io
        || need_str
        || has(TIME_HASH)
        || has(&["zeros", "fill", "zip(", "each(", "Rc<", "Rc::", "Held<"])
    {
        rt.push_str("use std::rc::Rc;\n");
    }
    rt.push_str(RUNTIME_CORE);
    if need_io {
        rt.push_str(RUNTIME_IO);
    }
    if need_str {
        rt.push_str(RUNTIME_STR);
    }
    for (names, part) in &PARTS[2..] {
        if has(names) {
            rt.push_str(part);
        }
    }
    if has(DET_MATH) {
        rt.push_str(crate::det_math::RUNTIME_DET_MATH);
    }
    rt.push_str(kernels);
    rt
}

#[cfg(test)]
mod tests {
    use super::{assemble_runtime, DET_MATH, PARTS};
    use crate::rust::kernels;

    /// All parts at once: a program may use any of them together.
    #[test]
    fn no_two_parts_define_the_same_name() {
        let mut body = kernels::TEXTS.concat();
        for names in PARTS.iter().map(|(names, _)| *names).chain([DET_MATH]) {
            body.push_str(&names.join(" "));
        }
        let all = assemble_runtime(&body, &kernels::needed(&body));
        let mut names: Vec<&str> = all
            .lines()
            .filter_map(|line| {
                let (word, rest) = line.split_once(' ')?;
                let defines = ["fn", "type", "const", "static", "struct", "enum", "trait"];
                let end = |c: char| !c.is_ascii_alphanumeric() && c != '_';
                defines.contains(&word).then(|| rest.split(end).next())?
            })
            .collect();
        assert!(names.len() > 100, "{}", names.len());
        names.sort_unstable();
        let twice: Vec<_> = names.windows(2).filter(|w| w[0] == w[1]).collect();
        assert!(twice.is_empty(), "{twice:?}");
    }
}
