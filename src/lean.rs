//! Runs Lean on the theorems of a module. Only `ruchy prove` does, and
//! only when `RUCHY_LEAN` names the Lean binary: `run` never starts it.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The variable that names the Lean binary.
pub const LEAN_VAR: &str = "RUCHY_LEAN";

/// How long Lean may take on one file. A theorem it has not reached by
/// then is not proven.
pub const BUDGET: Duration = Duration::from_secs(120);

/// What `lean` printed for the Lean source `file`, within `budget`. The
/// binary must say it is the release the statements are written for.
pub fn check(lean: &std::ffi::OsStr, file: &str, budget: Duration) -> Result<String, String> {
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
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let dir = std::env::temp_dir().join(format!("ruchy-lean-{}-{nanos}", std::process::id()));
    // A directory that is already there is not ours.
    std::fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let result = check_in(lean, &dir, file, budget);
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn check_in(
    lean: &std::ffi::OsStr,
    dir: &std::path::Path,
    file: &str,
    budget: Duration,
) -> Result<String, String> {
    let at = |e: std::io::Error| format!("{}: {e}", dir.display());
    let source = dir.join("Obligations.lean");
    let printed = dir.join("printed.txt");
    std::fs::write(&source, file).map_err(at)?;
    // To a file: a pipe no one reads would stop Lean when it fills.
    let out = std::fs::File::create(&printed).map_err(at)?;
    let mut child = Command::new(lean)
        .arg(&source)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(Stdio::null())
        .spawn()
        .map_err(at)?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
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
    let bytes = std::fs::read(&printed).map_err(at)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
