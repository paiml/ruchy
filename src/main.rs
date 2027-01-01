//! The `ruchy` binary. All of it is `ruchy::cli::run_os`, but for a
//! build for WebAssembly with a program packed into it by `ruchy wasm`:
//! that one runs its program, whatever its arguments.

use std::process::ExitCode;

fn main() -> ExitCode {
    // Not locked: the program runs on a thread of its own and prints
    // to stdout/stderr from there.
    let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
    #[cfg(target_arch = "wasm32")]
    if let Some((src, form)) = slot::program() {
        return ExitCode::from(ruchy::cli::run_packed(&src, form, &mut out, &mut err));
    }
    ExitCode::from(ruchy::cli::run_os(
        std::env::args_os().skip(1),
        &mut out,
        &mut err,
    ))
}

/// The block `ruchy wasm` fills (see `ruchy::wasm`).
#[cfg(target_arch = "wasm32")]
mod slot {
    use ruchy::wasm::SLOT;
    use std::sync::atomic::{AtomicU8, Ordering};

    // Atomic, so that the compiler does not take the bytes to be the
    // zeros written here: the module may come with others in their
    // place. The name is exported for `ruchy wasm` to find the block;
    // that is all the `unsafe` there is to it, and nothing here reads
    // or writes through a pointer.
    #[allow(unsafe_code)]
    #[export_name = "ruchy_program"]
    static BLOCK: [AtomicU8; SLOT] = [const { AtomicU8::new(0) }; SLOT];

    fn byte(i: usize) -> u8 {
        BLOCK.get(i).map_or(0, |b| b.load(Ordering::Relaxed))
    }

    /// The program packed into this module and its form, if there is
    /// one.
    pub fn program() -> Option<(String, u8)> {
        let (len, form) = ruchy::wasm::packed([byte(0), byte(1), byte(2), byte(3)])?;
        let text = String::from_utf8((4..4 + len).map(byte).collect()).ok()?;
        Some((text, form))
    }
}
