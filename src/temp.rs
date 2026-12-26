//! Folders for files that are needed for a moment.

use crate::why::why_at;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Makes a folder that nothing else has.
pub(crate) fn folder(kind: &str) -> Result<PathBuf, String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(name(kind, nanos));
    // A folder that is already there is not ours.
    std::fs::create_dir(&dir).map_err(why_at("make", &dir))?;
    Ok(dir)
}

/// The time tells runs of a reused process id apart, and the count threads
/// that ask at the same moment.
fn name(kind: &str, nanos: u128) -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    format!("ruchy-{kind}-{}-{nanos}-{count}", std::process::id())
}

#[cfg(test)]
mod tests {
    #[test]
    fn two_that_ask_at_the_same_moment_get_different_names() {
        assert_ne!(super::name("test", 7), super::name("test", 7));
    }

    #[test]
    fn a_folder_is_new_and_empty() {
        let dir = super::folder("test").expect("a folder");
        let held = std::fs::read_dir(&dir).expect("a folder").count();
        std::fs::remove_dir(&dir).expect("ours, and empty");
        assert_eq!(held, 0);
    }
}
