//! Memory that holds machine code, and the call into it. The only
//! `unsafe` code of the crate is here.
//!
//! What makes the call sound is not checked here: the bytes are trusted
//! to be what `jit` assembles. That code keeps to these rules, and its
//! tests check them on every template:
//!
//! - it starts at a place `jit` recorded as the start of an instruction;
//! - it reads and writes only the registers it is given: the frame of
//!   the function it starts in, and past it the frames of the calls it
//!   makes, each checked against the end of the room before it is
//!   written;
//! - it writes a register of a frame only after it has seen that the
//!   register holds a value without a reference count. A register past
//!   the frames in use holds one always: the caller of `run` keeps that
//!   (`vm`), and machine code that returns from a frame leaves it so;
//! - it leaves every register it writes holding a whole `Value`;
//! - it calls only code of the same mapping, never deeper than the
//!   number of calls it is given, and uses the stack for the return
//!   addresses of those calls alone;
//! - it writes a record only for a call in progress and one for the
//!   call that stopped, so never more than that number plus one;
//! - it changes only registers the System V ABI lets a callee change,
//!   and returns.
#![allow(unsafe_code)]

use crate::value::Value;
use std::ffi::c_void;

extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64)
        -> *mut c_void;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
}

const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const PROT_EXEC: i32 = 4;
const MAP_PRIVATE: i32 = 2;
const MAP_ANONYMOUS: i32 = 0x20;

/// A call that machine code had in progress when it handed the run
/// back: the function, the instruction it goes on from, and the register
/// that takes the result of the call it waits for.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub(crate) struct Rec {
    pub func: u32,
    pub pc: u32,
    pub dst: u32,
}

/// What machine code is given besides the frame, in `r8`. The layout is
/// fixed for the templates of `jit`.
#[repr(C)]
struct Ctx {
    /// The end of the registers machine code may use.
    limit: *const Value,
    /// The calls machine code may still have in progress at once.
    calls: u64,
    /// Where the next record goes.
    next: *mut Rec,
}

/// `rax` and `rdx` as machine code leaves them.
#[repr(C)]
struct Pair {
    rax: u64,
    rdx: u64,
}

/// Machine code in memory that can run and cannot be written.
pub(super) struct Exe {
    start: *mut u8,
    len: usize,
}

impl Exe {
    /// `None` when the host gives no memory for code. `code` starts with
    /// `mov r8, rdx; jmp rsi`.
    pub(super) fn new(code: &[u8]) -> Option<Exe> {
        if code.is_empty() {
            return None;
        }
        let len = code.len();
        // SAFETY: a new private mapping at an address the kernel picks
        // touches no memory in use.
        let start = unsafe {
            mmap(
                std::ptr::null_mut(),
                len,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        if start as isize == -1 || start.is_null() {
            return None;
        }
        let exe = Exe {
            start: start.cast(),
            len,
        };
        // SAFETY: the mapping is `len` bytes, writable, and nothing else
        // refers to it; `code` is `len` bytes and cannot overlap it.
        unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), exe.start, len) };
        // SAFETY: the mapping is ours. From here it is never writable.
        let fixed = unsafe { mprotect(start, len, PROT_READ | PROT_EXEC) };
        (fixed == 0).then_some(exe)
    }

    /// Runs the code at byte `at`. `room` starts with the frame of the
    /// function the code belongs to; the rest is for the frames of the
    /// calls it makes, at most `calls` in progress at once and never
    /// more than `recs` has room to record. Gives `rax`, `rdx` and the
    /// number of records written. `None`, and nothing runs, when `at` is
    /// outside the code.
    pub(super) fn run(
        &self,
        at: usize,
        room: &mut [Value],
        calls: usize,
        recs: &mut [Rec],
    ) -> Option<(u64, u64, usize)> {
        if at >= self.len {
            return None;
        }
        let room = room.as_mut_ptr_range();
        let first = recs.as_mut_ptr();
        let mut ctx = Ctx {
            limit: room.end,
            // A record for each call in progress and one for the call
            // that stopped.
            calls: calls.min(recs.len().saturating_sub(1)) as u64,
            next: first,
        };
        // SAFETY: `at` is inside the mapping.
        let target = unsafe { self.start.add(at) };
        // SAFETY: the mapping starts with `mov r8, rdx; jmp rsi`, so
        // this is a function of this type, which leaves its result in
        // `rax` and `rdx`.
        let enter: extern "sysv64" fn(*mut Value, *const u8, *mut Ctx) -> Pair =
            unsafe { std::mem::transmute(self.start) };
        let Pair { rax, rdx } = enter(room.start, target, &mut ctx);
        let written = (ctx.next as usize).wrapping_sub(first as usize);
        Some((rax, rdx, written / std::mem::size_of::<Rec>()))
    }
}

impl Drop for Exe {
    fn drop(&mut self) {
        // SAFETY: the mapping is ours and nothing runs in it.
        unsafe { munmap(self.start.cast(), self.len) };
    }
}
