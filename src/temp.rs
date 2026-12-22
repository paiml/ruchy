//! Folders for files that are needed for a moment.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Makes a folder that nothing else has. The time tells runs of a reused
/// process id apart, and the count threads that ask at the same moment.
pub(crate) fn folder(kind: &str) -> Result<PathBuf, String> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let name = format!("ruchy-{kind}-{}-{nanos}-{count}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    // A folder that is already there is not ours.
    std::fs::create_dir(&dir).map_err(|e| format!("make {}: {e}", dir.display()))?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    #[test]
    fn threads_that_ask_together_get_their_own_folders() {
        let jobs: Vec<_> = (0..8)
            .map(|_| {
                std::thread::spawn(|| {
                    (0..50)
                        .map(|_| super::folder("test").expect("a folder"))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let mut dirs: Vec<_> = jobs
            .into_iter()
            .flat_map(|j| j.join().expect("a thread"))
            .collect();
        for dir in &dirs {
            std::fs::remove_dir(dir).expect("ours, and empty");
        }
        dirs.sort();
        dirs.dedup();
        assert_eq!(dirs.len(), 400);
    }
}
