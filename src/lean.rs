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
    let digest = sha256(&input);
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

fn cache_dir() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os(CACHE_VAR) {
        let s = v.to_string_lossy();
        if s.is_empty() || s == "0" || s.eq_ignore_ascii_case("off") {
            return None;
        }
        return Some(PathBuf::from(v));
    }
    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME") {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg).join("ruchy").join("proofs"));
        }
    }
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(|h| PathBuf::from(h).join(".cache").join("ruchy").join("proofs"))
}

fn read_cache(dir: &Path, key: &str) -> Option<String> {
    std::fs::read_to_string(dir.join(format!("{key}.out"))).ok()
}

fn write_cache(dir: &Path, key: &str, out: &str) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let tmp = dir.join(format!("{key}.{}.tmp", std::process::id()));
    let dst = dir.join(format!("{key}.out"));
    if std::fs::write(&tmp, out).is_ok() {
        let _ = std::fs::rename(&tmp, &dst);
    }
}

/// What `lean` printed for the Lean source `file`, within `budget`. The
/// binary must say it is the release the statements are written for.
pub fn check(lean: &std::ffi::OsStr, file: &str, budget: Duration) -> Result<String, String> {
    check_mode(lean, file, budget, true)
}

/// Like `check`, but always invokes Lean live (bypassing the unauthenticated disk cache).
pub fn check_uncached(
    lean: &std::ffi::OsStr,
    file: &str,
    budget: Duration,
) -> Result<String, String> {
    check_mode(lean, file, budget, false)
}

fn check_mode(
    lean: &std::ffi::OsStr,
    file: &str,
    budget: Duration,
    allow_cache: bool,
) -> Result<String, String> {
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
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let dir = std::env::temp_dir().join(format!("ruchy-lean-{}-{nanos}", std::process::id()));
    // A directory that is already there is not ours.
    std::fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (result, completed) = check_in(lean, &dir, file, budget);
    let _ = std::fs::remove_dir_all(&dir);
    if completed {
        if let (Ok(ref out), Some(ref d)) = (&result, &cdir) {
            write_cache(d, &key, out);
        }
    }
    result
}

fn check_in(
    lean: &std::ffi::OsStr,
    dir: &Path,
    file: &str,
    budget: Duration,
) -> (Result<String, String>, bool) {
    let at = |e: std::io::Error| format!("{}: {e}", dir.display());
    let source = dir.join("Obligations.lean");
    let printed = dir.join("printed.txt");
    if let Err(e) = std::fs::write(&source, file).map_err(at) {
        return (Err(e), false);
    }
    // To a file: a pipe no one reads would stop Lean when it fills.
    let out = match std::fs::File::create(&printed).map_err(at) {
        Ok(f) => f,
        Err(e) => return (Err(e), false),
    };
    let mut child = match Command::new(lean)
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
    let start = Instant::now();
    let mut completed = false;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                completed = true;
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
    (res, completed)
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
}
