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
//!   register holds a value without a reference count, or has taken the
//!   value there from the count of its references, or has moved that
//!   value to another register. A register past the frames in use holds
//!   a value without one always: the caller of `run` keeps that (`vm`),
//!   and machine code that returns from a frame leaves it so;
//! - it leaves every register it writes holding a whole `Value`;
//! - it copies a value with a reference count from one register to
//!   another only for a call, a return or a move. It adds one to the
//!   count for a copy, and none when it writes an unwritten value over
//!   the register it copied from. It does not add to a count that has no
//!   number after it, and takes one away only from a count above one:
//!   the last reference is let go by a helper, never by machine code;
//! - it takes the result of a call from the first register past its
//!   frame, where the callee left it, and leaves that register unwritten;
//! - it calls only code of the same mapping, never deeper than the
//!   number of calls it is given, and the two helpers below. It uses
//!   the stack for the return addresses of those calls and, around a
//!   call of a helper, for the registers of the machine it keeps;
//! - it calls a helper with the frame it runs in, the function and the
//!   instruction that frame belongs to, and the `Ctx` it was given. A
//!   helper may write any register of the room, with a drop of what
//!   was there, and leaves every register past the frames in use
//!   holding a value without a reference count unless the code that
//!   called it takes that value up or enters that frame next;
//! - it writes a record only for a call in progress and one for the
//!   call that stopped, so never more than that number plus one;
//! - past the registers it reads only the block a register refers
//!   to, at the places `shape` gives, and its elements below its
//!   length, and writes there only the count and elements. It writes an
//!   element only when the counts say nothing else refers to the vector
//!   and the element holds a value without a reference count, and it
//!   writes a whole `Value`;
//! - it changes only registers the C ABI of the machine (System V on
//!   x86-64, AAPCS64 on arm64) lets a callee change, and returns.
#![allow(unsafe_code)]

use crate::code::Program;
use crate::value::Value;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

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

/// Where machine code finds the parts of a vector, in bytes from the
/// pointer its register holds: the two counts of the references to it,
/// the pointer to its elements, and its length.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shape {
    pub strong: u8,
    pub weak: u8,
    pub ptr: u8,
    pub len: u8,
}

/// Compile-time `#[repr(C)]` layout of `AggInner` via `core::mem::offset_of!`.
/// Replaces the legacy runtime `Rc`/`Vec` layout probe (M9 v5.5.0); Miri-verified.
pub(super) const fn shape() -> Option<Shape> {
    Some(Shape {
        strong: core::mem::offset_of!(crate::agg::AggInner, strong) as u8,
        weak: core::mem::offset_of!(crate::agg::AggInner, weak) as u8,
        ptr: core::mem::offset_of!(crate::agg::AggInner, ptr) as u8,
        len: core::mem::offset_of!(crate::agg::AggInner, len) as u8,
    })
}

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

/// What machine code is given besides the frame, in `r8` or `x8`. The layout is
/// fixed for the templates of `jit`.
#[repr(C)]
struct Ctx {
    /// The end of the registers machine code may use.
    limit: *const Value,
    /// The calls machine code may still have in progress at once.
    calls: u64,
    /// Where the next record goes.
    next: *mut Rec,
    /// The program the code was made from.
    prog: *const Program,
}

/// The room a helper was called in, from the frame on, and the program.
///
/// # Safety
///
/// `frame` and `ctx` are what `Exe::run` gave machine code, or `frame`
/// is a later frame of that room.
unsafe fn given<'a>(frame: *mut Value, ctx: *const Ctx) -> (&'a Program, &'a mut [Value]) {
    // SAFETY: `ctx` is the `Ctx` of the `run` in progress, which lives
    // until machine code returns, and `prog` in it came from a
    // reference that `run` holds for as long.
    let (limit, prog) = unsafe { ((*ctx).limit, &*(*ctx).prog) };
    let len = (limit as usize).saturating_sub(frame as usize) / std::mem::size_of::<Value>();
    // SAFETY: `frame` is the start of a register of the room `run`
    // borrowed for itself and `limit` is the end of that room, so the
    // `len` registers from `frame` are inside it, all hold a `Value`,
    // and nothing else uses the room while machine code runs.
    (prog, unsafe { std::slice::from_raw_parts_mut(frame, len) })
}

/// What machine code calls for an instruction it has no code of its
/// own for: `super::step`. 0 when the instruction is done.
extern "C" fn step(frame: *mut Value, func: u32, pc: u32, ctx: *const Ctx) -> u64 {
    // SAFETY: machine code calls this with its frame and its `Ctx`.
    let (prog, room) = unsafe { given(frame, ctx) };
    u64::from(!super::step(prog, room, func, pc))
}

/// What machine code calls after a call returned a value that is not
/// a number or a `Bool`: `super::landed`.
extern "C" fn landed(frame: *mut Value, func: u32, pc: u32, ctx: *const Ctx) -> u64 {
    // SAFETY: machine code calls this with its frame and its `Ctx`.
    let (prog, room) = unsafe { given(frame, ctx) };
    if !super::landed(prog, room, func, pc) {
        // The call is over and its value has nowhere to go: nothing
        // can run on from here.
        std::process::abort();
    }
    0
}

/// Where the two helpers are, for machine code to call.
#[derive(Clone, Copy)]
pub(super) struct Helpers {
    pub step: u64,
    pub landed: u64,
}

pub(super) fn helpers() -> Helpers {
    let step: extern "C" fn(*mut Value, u32, u32, *const Ctx) -> u64 = step;
    let landed: extern "C" fn(*mut Value, u32, u32, *const Ctx) -> u64 = landed;
    Helpers {
        step: step as usize as u64,
        landed: landed as usize as u64,
    }
}

/// `rax` and `rdx`, or `x0` and `x1`, as machine code leaves them.
#[repr(C)]
struct Pair {
    rax: u64,
    rdx: u64,
}

/// Makes the processor forget what it kept of the `len` bytes at
/// `start` before code was written there: on arm64 it keeps
/// instructions apart from data, and runs what it kept.
#[cfg(target_arch = "aarch64")]
fn fresh(start: usize, len: usize) {
    use std::arch::asm;
    let ctr: u64;
    // SAFETY: reads the register that says how long a line of each
    // cache is; a program may read it, and nothing is written.
    unsafe { asm!("mrs {ctr}, ctr_el0", ctr = out(reg) ctr, options(nomem, nostack)) };
    let data = 4usize << ((ctr >> 16) & 0xF);
    let code = 4usize << (ctr & 0xF);
    let end = start + len;
    for line in (start & !(data - 1)..end).step_by(data) {
        // SAFETY: `line` is in a page of the mapping, which is
        // readable; this writes no memory the program can see.
        unsafe { asm!("dc cvau, {line}", line = in(reg) line, options(nostack)) };
    }
    // SAFETY: waits for the lines above; changes no memory.
    unsafe { asm!("dsb ish", options(nostack)) };
    for line in (start & !(code - 1)..end).step_by(code) {
        // SAFETY: as for the data lines.
        unsafe { asm!("ic ivau, {line}", line = in(reg) line, options(nostack)) };
    }
    // SAFETY: waits for the lines above, then lets no instruction
    // read before this one stay in use; changes no memory.
    unsafe { asm!("dsb ish", "isb", options(nostack)) };
}

/// Where the second code goes; the kernel picks a place for the first.
static BASE: OnceLock<usize> = OnceLock::new();
/// How many bytes below `BASE` were asked for.
static USED: AtomicUsize = AtomicUsize::new(0);

/// The address to ask for, for `len` bytes of code; 0 for one the kernel
/// picks. Each is lower than all before, so code is not put where other
/// code was a moment ago: measured on a Cortex-X925, code at an address
/// used before ran up to 4 times slower until its thread next slept.
fn place(base: Option<&usize>, used: &AtomicUsize, len: usize) -> usize {
    // Whole pages of the largest size.
    let step = len.next_multiple_of(1 << 16);
    let below = |base: &usize| base.checked_sub(used.fetch_add(step, Ordering::Relaxed) + step);
    base.and_then(below).unwrap_or(0)
}

/// The base for code after the first, which the kernel put at `start`,
/// near the top of the addresses: half way down, far from the memory of
/// threads and the libraries, which grows down from there.
fn base(start: usize) -> usize {
    (start / 2) & !0xffff
}

/// Machine code in memory that can run and cannot be written.
pub(super) struct Exe {
    start: *mut u8,
    len: usize,
}

impl Exe {
    /// `None` when the host gives no memory for code. `code` starts with
    /// the entry of `jit`: it keeps the frame and the third argument
    /// and jumps to the second.
    pub(super) fn new(code: &[u8]) -> Option<Exe> {
        if code.is_empty() {
            return None;
        }
        let len = code.len();
        let asked = place(BASE.get(), &USED, len);
        // SAFETY: a new private mapping touches no memory in use: the
        // address is a wish, and the kernel picks another if any of it
        // is taken.
        let start = unsafe {
            mmap(
                asked as *mut c_void,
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
        BASE.get_or_init(|| base(start as usize));
        let exe = Exe {
            start: start.cast(),
            len,
        };
        // SAFETY: the mapping is `len` bytes, writable, and nothing else
        // refers to it; `code` is `len` bytes and cannot overlap it.
        unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), exe.start, len) };
        // SAFETY: the mapping is ours. From here it is never writable.
        let fixed = unsafe { mprotect(start, len, PROT_READ | PROT_EXEC) };
        #[cfg(target_arch = "aarch64")]
        fresh(exe.start as usize, len);
        (fixed == 0).then_some(exe)
    }

    /// Runs the code at byte `at`. `room` starts with the frame of the
    /// function the code belongs to; the rest is for the frames of the
    /// calls it makes, at most `calls` in progress at once and never
    /// more than `recs` has room to record. Gives `rax`, `rdx` and the
    /// number of records written. `None`, and nothing runs, when `at` is
    /// outside the code. `prog` is the program the code was made from.
    pub(super) fn run(
        &self,
        prog: &Program,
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
            prog,
        };
        // SAFETY: `at` is inside the mapping.
        let target = unsafe { self.start.add(at) };
        // SAFETY: the mapping starts with the entry of `jit`, so this is
        // a function of this type, which leaves its result in the two
        // registers a `Pair` is returned in.
        let enter: extern "C" fn(*mut Value, *const u8, *mut Ctx) -> Pair =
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

#[cfg(test)]
mod tests {
    use super::{base, place, Exe};
    use std::collections::HashSet;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn each_address_asked_for_is_below_the_last() {
        assert_eq!(base(0xffff_1234_5000), 0x7fff_891a_0000);
        let used = AtomicUsize::new(0);
        let place = |len| place(Some(&0x50_0000), &used, len);
        let asked = [place(1), place(0x1_0000), place(0x1_0001), place(1)];
        assert_eq!(asked, [0x4f_0000, 0x4e_0000, 0x4c_0000, 0x4b_0000]);
        // Past the lowest address the kernel picks one.
        assert_eq!([place(0x50_0000), place(1)], [0, 0]);
        assert_eq!(super::place(None, &used, 1), 0);
    }

    /// Code is not put where code of any thread was, though that is free.
    /// The first of each thread may be at an address the kernel picked.
    #[test]
    fn code_is_not_put_where_other_code_was() {
        let starts = || -> Vec<usize> {
            let new = || Exe::new(&[0; 64]).expect("memory for code").start as usize;
            (0..64).map(|_| new()).skip(1).collect()
        };
        let threads: Vec<_> = (0..4).map(|_| std::thread::spawn(starts)).collect();
        let all = threads
            .into_iter()
            .flat_map(|t| t.join().expect("a thread"));
        let mut seen = HashSet::new();
        assert!(all.into_iter().all(|start| seen.insert(start)));
    }
}
