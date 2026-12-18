//! Memory that holds machine code, and the call into it. The only
//! `unsafe` code of the crate is here.
//!
//! What makes the call sound is not checked here: the bytes are trusted
//! to be what `jit` assembles. That code keeps to these rules, and its
//! tests check them on every template:
//!
//! - it starts at a place `jit` recorded as the start of an instruction;
//! - it reads and writes only the frame it is given, at registers below
//!   the frame's length, and writes a register only after it has seen
//!   that the register holds a value without a reference count;
//! - it leaves every register it writes holding a whole `Value`;
//! - it calls nothing, uses no stack, changes only registers the System
//!   V ABI lets a callee change, and returns.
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

/// Machine code in memory that can run and cannot be written.
pub(super) struct Exe {
    start: *mut u8,
    len: usize,
}

impl Exe {
    /// `None` when the host gives no memory for code. `code` starts with
    /// `jmp rsi`.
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

    /// Runs the code at byte `at` on `frame` and gives what it returns.
    /// `None`, and nothing runs, when `at` is outside the code.
    pub(super) fn run(&self, at: usize, frame: &mut [Value]) -> Option<u32> {
        if at >= self.len {
            return None;
        }
        // SAFETY: `at` is inside the mapping.
        let target = unsafe { self.start.add(at) };
        // SAFETY: the mapping starts with `jmp rsi`, so this is a
        // function of this type.
        let enter: extern "sysv64" fn(*mut Value, *const u8) -> u32 =
            unsafe { std::mem::transmute(self.start) };
        Some(enter(frame.as_mut_ptr(), target))
    }
}

impl Drop for Exe {
    fn drop(&mut self) {
        // SAFETY: the mapping is ours and nothing runs in it.
        unsafe { munmap(self.start.cast(), self.len) };
    }
}
