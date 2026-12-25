//! Room for the recursive passes.
//!
//! The parser bounds the height of the tree (`parse::MAX_CHAIN` and
//! `parse::MAX_DEPTH`), and the passes after it walk the tree
//! recursively. A tree of that height needs more stack than a thread
//! gets by default, so each pass runs on a thread of its own with
//! `STACK` bytes. `tests/suite/check.rs` checks the tallest trees the parser
//! gives.
//!
//! Without threads (WebAssembly) the pass runs on the caller's stack and
//! the bound is not kept; that is owed with the WebAssembly build.

/// Stack for one pass. Only the pages a pass touches are used.
#[cfg(not(target_family = "wasm"))]
const STACK: usize = 256 << 20;

/// Runs `f` with room for the tallest tree the parser gives.
pub(crate) fn deep<T: Send>(f: impl Fn() -> T + Sync) -> T {
    #[cfg(not(target_family = "wasm"))]
    return with_stack(STACK, f);
    #[cfg(target_family = "wasm")]
    f()
}

/// Runs `f` on a new thread with a stack of `bytes`. If the thread
/// cannot be started, `f` runs on the caller's stack.
#[cfg(not(target_family = "wasm"))]
fn with_stack<T: Send>(bytes: usize, f: impl Fn() -> T + Sync) -> T {
    let gave = std::sync::Mutex::new(None);
    on_thread(bytes, &|| {
        let value = f();
        *gave.lock().expect("no other thread holds it") = Some(value);
    });
    let gave = gave.into_inner().expect("a panic went to the caller");
    gave.expect("`on_thread` runs it")
}

/// `with_stack` for a function that gives nothing: with the type of the
/// result as a parameter, the code around a thread is in the binary again
/// for each type.
#[cfg(not(target_family = "wasm"))]
fn on_thread(bytes: usize, f: &(dyn Fn() + Sync)) {
    let joined = std::thread::scope(|s| {
        let started = std::thread::Builder::new()
            .stack_size(bytes)
            .spawn_scoped(s, f);
        started.ok().map(|handle| handle.join())
    });
    match joined {
        Some(Ok(())) => (),
        Some(Err(panic)) => std::panic::resume_unwind(panic),
        None => f(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How deep a plain recursion goes, to use real stack.
    fn dive(n: u64) -> u64 {
        let pad = std::hint::black_box([n; 64]);
        if n == 0 {
            return pad[0];
        }
        dive(n - 1) + std::hint::black_box(pad[63] - n + 1)
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn a_deep_recursion_has_room() {
        // About 100 MB of frames: more than any default stack.
        assert_eq!(deep(|| dive(150_000)), 150_000);
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn without_a_thread_the_caller_runs_it() {
        // No system gives a stack of this size, so no thread starts.
        assert_eq!(with_stack(usize::MAX, || dive(10)), 10);
    }

    #[test]
    #[should_panic(expected = "from inside")]
    fn a_panic_comes_back_to_the_caller() {
        deep(|| panic!("from inside"));
    }
}
