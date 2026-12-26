//! What an error of another part means here. `map_err(|e| format!("…: {e}"))`
//! costs `rustc` twice as much at each of the many places that need it.

use std::fmt::Display;
use std::path::Path;

/// `<what>: <the error>`.
pub(crate) fn why<E: Display>(what: &str) -> impl FnOnce(E) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// The same for what was done with a file: `<what> <path>: <the error>`.
pub(crate) fn why_at<'a, E: Display>(
    what: &'a str,
    path: &'a Path,
) -> impl FnOnce(E) -> String + 'a {
    move |e| format!("{what} {}: {e}", path.display())
}

/// The same for a command: a line on standard error, and exit code 1.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn exit<E: Display>(what: &str) -> impl FnOnce(E) -> (String, u8) + '_ {
    move |e| (format!("{what}: {e}\n"), 1)
}
