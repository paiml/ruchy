//! The Lean library of `lean/Ruchy`: what the IR means, and rewrites that
//! are proven to keep it. Compiled once and kept beside the proofs.

use crate::lean::{cache_dir, hex};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Each file after all it imports.
const FILES: [(&str, &str); 19] = [
    ("Ir", include_str!("../lean/Ruchy/Ir.lean")),
    ("Rel", include_str!("../lean/Ruchy/Rel.lean")),
    ("Regs", include_str!("../lean/Ruchy/Regs.lean")),
    ("Flow", include_str!("../lean/Ruchy/Flow.lean")),
    ("Swap", include_str!("../lean/Ruchy/Swap.lean")),
    ("Kept", include_str!("../lean/Ruchy/Kept.lean")),
    ("Local", include_str!("../lean/Ruchy/Local.lean")),
    ("Lists", include_str!("../lean/Ruchy/Lists.lean")),
    ("Place", include_str!("../lean/Ruchy/Place.lean")),
    ("Jam", include_str!("../lean/Ruchy/Jam.lean")),
    ("Rounds", include_str!("../lean/Ruchy/Rounds.lean")),
    ("Edit", include_str!("../lean/Ruchy/Edit.lean")),
    ("Same", include_str!("../lean/Ruchy/Same.lean")),
    ("Grow", include_str!("../lean/Ruchy/Grow.lean")),
    ("Whole", include_str!("../lean/Ruchy/Whole.lean")),
    ("Inline", include_str!("../lean/Ruchy/Inline.lean")),
    ("Guard", include_str!("../lean/Ruchy/Guard.lean")),
    ("Recipe", include_str!("../lean/Ruchy/Recipe.lean")),
    ("Prims", include_str!("../lean/Ruchy/Prims.lean")),
];

/// The digest of the library's text and of the release of Lean.
pub(crate) fn key() -> String {
    let mut all = crate::vc::LEAN_VERSION.to_string();
    for (name, text) in FILES {
        all += &format!("\0{name}\0{text}");
    }
    hex(all.as_bytes())
}

/// The compiled library.
pub(crate) struct Library {
    pub path: PathBuf,
    /// It is not kept: nothing is, when the cache is off.
    passing: bool,
}

impl Drop for Library {
    fn drop(&mut self) {
        if self.passing {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

/// The library, compiled by `lean` if it is not there yet.
pub(crate) fn library(lean: &OsStr) -> Result<Library, String> {
    // One thread compiles it, the others wait and find it.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let kept = cache_dir().map(|dir| dir.join(format!("lib-{}", key())));
    if let Some(path) = kept.clone().filter(|path| path.is_dir()) {
        return Ok(Library {
            path,
            passing: false,
        });
    }
    crate::lean::is_pinned(lean)?;
    let made = Library {
        path: crate::temp::folder("leanlib")?,
        passing: true,
    };
    compile(lean, &made.path)?;
    // Beside its place first: only a whole library gets its name.
    if let Some(path) = kept {
        let part = path.with_extension(format!("{}.tmp", std::process::id()));
        if copy(&made.path, &part).is_ok() && std::fs::rename(&part, &path).is_ok() {
            return Ok(Library {
                path,
                passing: false,
            });
        }
        let _ = std::fs::remove_dir_all(&part);
    }
    Ok(made)
}

fn compile(lean: &OsStr, dir: &Path) -> Result<(), String> {
    let at = |e: std::io::Error| format!("{}: {e}", dir.display());
    std::fs::create_dir(dir.join("Ruchy")).map_err(at)?;
    for (name, text) in FILES {
        let file = format!("Ruchy/{name}.lean");
        std::fs::write(dir.join(&file), text).map_err(at)?;
        let out = Command::new(lean)
            .args(["-o", &format!("Ruchy/{name}.olean"), &file])
            .current_dir(dir)
            .env("LEAN_PATH", dir)
            .stdin(Stdio::null())
            .output()
            .map_err(at)?;
        if !out.status.success() {
            let said = String::from_utf8_lossy(&out.stdout).into_owned();
            let said: String = said.chars().take(2000).collect();
            return Err(format!("Lean refuses {file} of its library:\n{said}"));
        }
    }
    Ok(())
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to.join("Ruchy"))?;
    for (name, _) in FILES {
        let file = format!("Ruchy/{name}.olean");
        std::fs::copy(from.join(&file), to.join(&file))?;
    }
    Ok(())
}
