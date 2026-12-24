//! Runs Lean on a module when `RUCHY_LEAN` names the Lean binary
//! (`prove`, `transpile`, `build --prove`, and `lm --self-play`); `run` never starts it.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The variable that names the Lean binary.
pub const LEAN_VAR: &str = "RUCHY_LEAN";

/// Optional directory for content-addressed Lean proof caching.
/// Set to `0` or `off` to disable caching; otherwise defaults to
/// `$XDG_CACHE_HOME/ruchy/proofs` or `$HOME/.cache/ruchy/proofs`.
pub const CACHE_VAR: &str = "RUCHY_PROOF_CACHE";

/// How long Lean may take on one file. A theorem it has not reached by
/// then is not proven.
pub const BUDGET: Duration = Duration::from_secs(120);

/// Content-addressed SHA-256 hex digest for a Lean verification input
/// scoped by `LEAN_VERSION`.
pub fn cache_key(file: &str) -> String {
    let mut input = Vec::with_capacity(crate::vc::LEAN_VERSION.len() + 1 + file.len());
    input.extend_from_slice(crate::vc::LEAN_VERSION.as_bytes());
    input.push(0);
    input.extend_from_slice(file.as_bytes());
    hex(&input)
}

/// The SHA-256 of some bytes, in hex.
pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(64);
    for b in sha256(bytes) {
        use std::fmt::Write;
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

pub(crate) fn cache_dir() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let dir = if let Some(v) = std::env::var_os(CACHE_VAR) {
        let s = v.to_string_lossy();
        if s.is_empty() || s == "0" || s.eq_ignore_ascii_case("off") {
            return None;
        }
        PathBuf::from(v)
    } else if let Some(xdg) = set("XDG_CACHE_HOME") {
        PathBuf::from(xdg).join("ruchy").join("proofs")
    } else {
        let home = PathBuf::from(set("HOME")?);
        home.join(".cache").join("ruchy").join("proofs")
    };
    // Lean runs in another folder.
    std::path::absolute(dir).ok()
}

fn read_cache(dir: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(format!("{key}.out"))).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

fn write_cache(dir: &Path, key: &str, out: &str) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    // One for each writer: two threads may come with the same key.
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = dir.join(format!("{key}.{}.{n}.tmp", std::process::id()));
    let dst = dir.join(format!("{key}.out"));
    if std::fs::write(&tmp, out).is_ok() {
        let _ = std::fs::rename(&tmp, &dst);
    }
}

/// An error unless `lean` is the version every proof here is made for.
pub(crate) fn is_pinned(lean: &std::ffi::OsStr) -> Result<(), String> {
    let said = Command::new(lean)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{LEAN_VAR}: {}: {e}", lean.to_string_lossy()))?;
    let said = String::from_utf8_lossy(&said.stdout);
    let wanted = format!("version {},", crate::vc::LEAN_VERSION);
    if !said.contains(&wanted) {
        return Err(format!(
            "{LEAN_VAR}: Lean {} is needed, and the binary says `{}`",
            crate::vc::LEAN_VERSION,
            said.trim().escape_debug()
        ));
    }
    Ok(())
}

/// What `lean` printed for the Lean source `file`, within `budget`. The
/// binary must say it is the release the statements are written for.
pub fn check(lean: &std::ffi::OsStr, file: &str, budget: Duration) -> Result<String, String> {
    check_mode(lean, file, budget, true, None)
}
/// Like `check`, for a file that imports the compiled library in `lib`.
/// The file names the library's digest, so that what is kept of it is for
/// that library.
pub(crate) fn check_with(
    lean: &std::ffi::OsStr,
    file: &str,
    budget: Duration,
    lib: &Path,
) -> Result<String, String> {
    check_mode(lean, file, budget, true, Some(lib))
}
/// Like `check`, bypassing the disk proof cache.
pub fn check_uncached(
    lean: &std::ffi::OsStr,
    file: &str,
    budget: Duration,
) -> Result<String, String> {
    check_mode(lean, file, budget, false, None)
}
fn check_mode(
    lean: &std::ffi::OsStr,
    file: &str,
    budget: Duration,
    allow_cache: bool,
    lib: Option<&Path>,
) -> Result<String, String> {
    is_pinned(lean)?;
    let key = cache_key(file);
    // Bypass the cache for sub-second budgets so timeout enforcement is always live.
    let cdir = if allow_cache && budget >= Duration::from_secs(1) {
        cache_dir()
    } else {
        None
    };
    if let Some(ref d) = cdir {
        if let Some(cached) = read_cache(d, &key) {
            return Ok(cached);
        }
    }
    let dir = crate::temp::folder("lean")?;
    let (result, completed) = check_in(lean, &dir, file, budget, lib);
    let _ = std::fs::remove_dir_all(&dir);
    if completed {
        if let (Ok(ref out), Some(ref d)) = (&result, &cdir) {
            write_cache(d, &key, out);
        }
    }
    result
}

/// The most text one Lean is given where there is more than one.
const PART: usize = 1 << 16;

/// The most of them at a time.
const MOST: usize = 8;

/// `file` in at most `most` parts of about the same length, in its order.
/// A file of `vc::file` is a list of theorems that do not name each other,
/// each with a last line that has Lean print what its proof rests on. Any
/// other file is one part.
fn split(file: &str, most: usize) -> Vec<&str> {
    const MARK: &str = "\n#print axioms ";
    let parts = match file.starts_with(crate::vc::HEAD) {
        true => file.len().div_ceil(PART).min(most).max(1),
        false => 1,
    };
    let (mut out, mut rest) = (Vec::new(), file);
    for left in (2..=parts).rev() {
        // The end of the first line with the mark after the part's share.
        let share = rest.len() / left;
        let marked = rest.get(share..).and_then(|r| r.find(MARK));
        let line = marked.map(|at| share + at + 1);
        let end = line.and_then(|at| Some(at + rest[at..].find('\n')? + 1));
        let Some((part, after)) = end.map(|at| rest.split_at(at)) else {
            break;
        };
        out.push(part);
        rest = after;
    }
    if out.is_empty() || !rest.is_empty() {
        out.push(rest);
    }
    out
}

fn check_in(
    lean: &std::ffi::OsStr,
    dir: &Path,
    file: &str,
    budget: Duration,
    lib: Option<&Path>,
) -> (Result<String, String>, bool) {
    let start = Instant::now();
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let parts = split(file, cores.min(MOST));
    let run = |(n, part): (usize, &str)| check_part(lean, (dir, lib), n, part, budget, start);
    let ran: Vec<_> = std::thread::scope(|s| {
        let parts = parts.iter().copied().enumerate();
        let started: Vec<_> = parts.map(|part| s.spawn(move || run(part))).collect();
        started.into_iter().map(|one| one.join()).collect()
    });
    let mut completed = true;
    let mut printed = String::new();
    for part in ran {
        let Ok((said, done)) = part else {
            return (Err("the thread that ran Lean ended".to_string()), false);
        };
        completed &= done;
        match said {
            Ok(said) => printed.push_str(&said),
            Err(e) => return (Err(e), false),
        }
    }
    (Ok(printed), completed)
}

/// What Lean prints for part `n` of a file, and whether it was done with it
/// by `budget` after `start`.
fn check_part(
    lean: &std::ffi::OsStr,
    (dir, lib): (&Path, Option<&Path>),
    n: usize,
    file: &str,
    budget: Duration,
    start: Instant,
) -> (Result<String, String>, bool) {
    let at = |e: std::io::Error| format!("{}: {e}", dir.display());
    let source = dir.join(format!("Obligations{n}.lean"));
    let printed = dir.join(format!("printed{n}.txt"));
    if let Err(e) = std::fs::write(&source, file).map_err(at) {
        return (Err(e), false);
    }
    // To a file: a pipe no one reads would stop Lean when it fills.
    let out = match std::fs::File::create(&printed).map_err(at) {
        Ok(f) => f,
        Err(e) => return (Err(e), false),
    };
    let mut command = Command::new(lean);
    if let Some(lib) = lib {
        command.env("LEAN_PATH", lib);
    }
    let mut child = match command
        .arg(&source)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(Stdio::null())
        .spawn()
        .map_err(at)
    {
        Ok(c) => c,
        Err(e) => return (Err(e), false),
    };
    let mut completed = false;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                // One that a signal ended, as when memory is short, is not
                // done: its answer is not kept.
                completed = status.code().is_some();
                break;
            }
            Ok(None) if start.elapsed() < budget => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                // What it printed so far still counts: each line is
                // about a theorem it finished.
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }
    let res = std::fs::read(&printed)
        .map_err(at)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    // Every file asks something: no answer means that Lean could not work,
    // as with too little memory, and says nothing of the proof.
    let answered = res.as_ref().is_ok_and(|text| !text.trim().is_empty());
    (res, completed && answered)
}

/// Minimal std-only SHA-256 (FIPS 180-4) for content-addressed proof caching.
pub(crate) fn sha256(msg: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (msg.len() as u64).wrapping_mul(8);
    let mut padded = msg.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    let mut off = 0;
    while off + 64 <= padded.len() {
        let chunk = &padded[off..off + 64];
        off += 64;
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        let delta = [a, b, c, d, e, f, g, hh];
        for i in 0..8 {
            h[i] = h[i].wrapping_add(delta[i]);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_fips_abc_vector() {
        let d = sha256(b"abc");
        let hex: String = d.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn cache_key_is_deterministic_and_sensitive() {
        let a = cache_key("theorem t : True := trivial");
        let b = cache_key("theorem t : True := trivial");
        let c = cache_key("theorem t : False := by omega");
        assert_eq!(a, b);
        assert_eq!(a.len(), 64);
        assert_ne!(a, c);
    }

    /// `n` theorems of about `long` bytes, as `vc::file` writes them.
    fn theorems(n: usize, long: usize) -> String {
        let mut file = format!("{}.\n", crate::vc::HEAD);
        for k in 0..n {
            let fact = "x".repeat(long + k);
            file += &format!("\n-- f#{k}\ntheorem ob_0_{k} {fact} := by\n  omega\n");
            file += &format!("#print axioms ob_0_{k}\n");
        }
        file
    }

    #[test]
    fn a_long_file_is_split_between_theorems() {
        let file = theorems(100, 4000);
        for most in 1..9 {
            let parts = split(&file, most);
            assert_eq!(parts.concat(), file);
            assert_eq!(parts.len(), most.min(file.len().div_ceil(PART)));
            let even = 2 * file.len() / parts.len();
            for (n, part) in parts.iter().enumerate() {
                let whole = part.matches("\ntheorem ").count() == part.matches("\n#print ").count();
                assert!(whole && part.ends_with('\n') && part.len() < even);
                assert_eq!(part.starts_with("\n-- f#"), n > 0);
            }
        }
    }

    #[test]
    fn a_short_file_or_any_other_is_one_part() {
        let short = theorems(3, 10);
        assert_eq!(split(&short, 8), [short.as_str()]);
        // Its theorems may rest on each other.
        let other = theorems(100, 4000).split_off(10);
        assert_eq!(split(&other, 8), [other.as_str()]);
        // One theorem is never cut, and nothing is left after the last.
        let long = theorems(1, 10 * PART);
        assert_eq!(split(&long, 8), [long.as_str()]);
    }
}
