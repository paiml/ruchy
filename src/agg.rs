//! `#[repr(C)]` refcounted backing block for `Value::Agg`.
//!
//! Replaces the legacy runtime `Rc`/`Vec` layout probe in `jit::exe::shape()`
//! with compile-time `#[repr(C)]` + `core::mem::offset_of!` guarantees (M9
//! v5.5.0). Verified under Miri (`cargo +nightly miri test --lib agg`).
#![allow(unsafe_code)]

use crate::value::{Items, Value};
use std::alloc::{alloc, dealloc, handle_alloc_error, Layout};
use std::cell::Cell;
use std::mem::{align_of, size_of, ManuallyDrop};
use std::ops::Deref;
use std::ptr::{null_mut, NonNull};

/// `#[repr(C)]` header read directly by JIT machine code at compile-time
/// `core::mem::offset_of!` offsets (`strong`, `weak`, `ptr`, `len`).
/// The values are where `ptr` says: right after the header in a block
/// of at most `SMALL`, whose `cap` is `BLOCK` and how many it has room
/// for, or in the memory of a `Vec`. Aligned as a value also where a word
/// has 4 bytes, so that nothing lies between the header and the values.
#[repr(C, align(8))]
pub(crate) struct AggInner {
    pub strong: Cell<usize>,
    pub weak: Cell<usize>,
    pub ptr: *mut Value,
    pub len: usize,
    pub cap: usize,
}

/// The most values a block holds right after its header. A longer list
/// stays in the `Vec` it was made in.
const SMALL: usize = 8;

/// Set in the `cap` of a block with its values after its header. No `Vec`
/// has room for as many values.
const BLOCK: usize = 1 << (usize::BITS - 1);

/// The bytes of a block of `n` values: the header, then the values.
fn block(n: usize) -> Layout {
    let bytes = size_of::<AggInner>() + n * size_of::<Value>();
    const { assert!(align_of::<AggInner>() == align_of::<Value>()) };
    Layout::from_size_align(bytes, align_of::<AggInner>()).expect("a few hundred bytes")
}

/// The blocks freed, for the next value of as many parts: a program
/// that makes a record at every turn of a loop uses the same block each
/// time. `free[n]` is the first of those with room for `n` values, and
/// the `ptr` of each is the next. They are given back when the thread
/// ends.
struct Pool {
    free: [Cell<*mut AggInner>; SMALL + 1],
}

thread_local! {
    static POOL: Pool = const { Pool { free: [const { Cell::new(null_mut()) }; SMALL + 1] } };
}

impl Pool {
    fn take(&self, n: usize) -> Option<NonNull<AggInner>> {
        let first = NonNull::new(self.free[n].get())?;
        // SAFETY: a block in the pool is whole and nothing else has it;
        // `give` wrote its header.
        self.free[n].set(unsafe { (*first.as_ptr()).ptr }.cast());
        Some(first)
    }

    fn give(&self, n: usize, inner: NonNull<AggInner>) {
        // SAFETY: the caller owns the block, which has a header.
        unsafe { (*inner.as_ptr()).ptr = self.free[n].get().cast() };
        self.free[n].set(inner.as_ptr());
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        for n in 0..=SMALL {
            while let Some(inner) = self.take(n) {
                // SAFETY: `AggRc::of` made the block with this layout.
                unsafe { dealloc(inner.as_ptr().cast(), block(n)) };
            }
        }
    }
}

/// One-word `#[repr(transparent)]` reference-counted aggregate (`Vec` / tuple /
/// record) with guaranteed `#[repr(C)]` heap layout.
#[repr(transparent)]
pub(crate) struct AggRc {
    inner: NonNull<AggInner>,
}

impl AggRc {
    pub(crate) fn new(items: Vec<Value>) -> Self {
        let mut v = ManuallyDrop::new(items);
        let boxed = Box::new(AggInner {
            strong: Cell::new(1),
            weak: Cell::new(1),
            ptr: v.as_mut_ptr(),
            len: v.len(),
            cap: v.capacity(),
        });
        // SAFETY: `Box::into_raw` is always non-null.
        let inner = unsafe { NonNull::new_unchecked(Box::into_raw(boxed)) };
        Self { inner }
    }

    /// A block with what `each` makes of every item of `from`, in order.
    #[inline]
    pub(crate) fn of<T>(from: &[T], mut each: impl FnMut(&T) -> Value) -> Self {
        let n = from.len();
        if n > SMALL {
            return Self::new(from.iter().map(each).collect());
        }
        let kept = POOL.try_with(|pool| pool.take(n)).ok().flatten();
        let inner = kept.unwrap_or_else(|| {
            // SAFETY: the layout has at least the bytes of the header.
            let made = unsafe { alloc(block(n)) };
            NonNull::new(made.cast()).unwrap_or_else(|| handle_alloc_error(block(n)))
        });
        // SAFETY: the block is ours and has room for the header and,
        // right after it, for `n` values. `each` may stop the program
        // with a panic: the block is then lost, and nothing reads it.
        unsafe {
            let ptr = inner.as_ptr().add(1).cast::<Value>();
            for (at, item) in from.iter().enumerate() {
                ptr.add(at).write(each(item));
            }
            inner.as_ptr().write(AggInner {
                strong: Cell::new(1),
                weak: Cell::new(1),
                ptr,
                len: n,
                cap: n | BLOCK,
            });
        }
        Self { inner }
    }

    /// Whether the values are in the block of the header.
    fn small(&self) -> bool {
        self.header().cap & BLOCK != 0
    }

    #[inline]
    fn header(&self) -> &AggInner {
        // SAFETY: `self.inner` is alive while `strong >= 1`.
        unsafe { self.inner.as_ref() }
    }

    #[cfg(test)]
    pub(crate) fn set_weak_for_test(&self, w: usize) {
        self.header().weak.set(w);
    }

    #[inline]
    pub(crate) fn strong_count(&self) -> usize {
        self.header().strong.get()
    }

    #[inline]
    pub(crate) fn as_slice(&self) -> &[Value] {
        let h = self.header();
        // SAFETY: `h.ptr` and `h.len` come from a valid `Vec<Value>`, or
        // are the values `of` wrote in the block.
        unsafe { std::slice::from_raw_parts(h.ptr, h.len) }
    }

    pub(crate) fn make_mut_slice(&mut self) -> &mut [Value] {
        if self.strong_count() != 1 {
            *self = Self::of(self.as_slice(), Value::clone);
        }
        // SAFETY: `strong == 1` guarantees exclusive access to `AggInner` and its elements.
        let h = unsafe { self.inner.as_mut() };
        unsafe { std::slice::from_raw_parts_mut(h.ptr, h.len) }
    }

    /// Moves the values out to `work` when nothing else refers to the
    /// block, which is then empty: `Items` frees them there without
    /// recursion.
    pub(crate) fn empty_into(&mut self, work: &mut Vec<Value>) {
        if self.strong_count() != 1 {
            return;
        }
        // SAFETY: `strong == 1` guarantees unique ownership.
        let h = unsafe { self.inner.as_mut() };
        let len = std::mem::replace(&mut h.len, 0);
        for at in 0..len {
            // SAFETY: the value is whole, and with `len` 0 the block no
            // longer has it: it is read once.
            work.push(unsafe { h.ptr.add(at).read() });
        }
    }
}

impl Deref for AggRc {
    type Target = [Value];
    #[inline]
    fn deref(&self) -> &[Value] {
        self.as_slice()
    }
}

impl Clone for AggRc {
    #[inline]
    fn clone(&self) -> Self {
        let h = self.header();
        let c = h.strong.get();
        let next = c.checked_add(1).expect("AggRc strong count overflow");
        h.strong.set(next);
        Self { inner: self.inner }
    }
}

impl Drop for AggRc {
    fn drop(&mut self) {
        let h = self.header();
        let c = h.strong.get();
        if c > 1 {
            h.strong.set(c - 1);
            return;
        }
        if self.small() {
            if self.iter().any(Value::holds_alone) {
                let mut work = Vec::new();
                self.empty_into(&mut work);
                drop(Items(work));
            }
            let h = self.header();
            let (n, inner) = (h.cap & !BLOCK, self.inner);
            // SAFETY: we own the block. Its values, if any are left, are
            // dropped once here, and none of them is the last to refer
            // to a block with values in it, so nothing recurses.
            unsafe { std::ptr::slice_from_raw_parts_mut(h.ptr, h.len).drop_in_place() };
            if POOL.try_with(|pool| pool.give(n, inner)).is_err() {
                // SAFETY: `of` made the block with this layout, and the
                // thread is ending.
                unsafe { dealloc(inner.as_ptr().cast(), block(n)) };
            }
            return;
        }
        // SAFETY: `strong == 1`, we own `Box<AggInner>` and its `Vec<Value>`.
        let boxed = unsafe { Box::from_raw(self.inner.as_ptr()) };
        let items = unsafe { Vec::from_raw_parts(boxed.ptr, boxed.len, boxed.cap) };
        drop(Items(items));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repr_c_offsets_and_cow_are_miri_clean() {
        assert_eq!(std::mem::size_of::<AggRc>(), std::mem::size_of::<usize>());
        let a = AggRc::new(vec![Value::Int(10), Value::Int(20), Value::Int(30)]);
        assert_eq!(a.strong_count(), 1);
        assert_eq!(a.len(), 3);
        let mut b = a.clone();
        assert_eq!(a.strong_count(), 2);
        assert_eq!(b.strong_count(), 2);
        b.make_mut_slice()[1] = Value::Int(99);
        assert_eq!(a.strong_count(), 1);
        assert_eq!(b.strong_count(), 1);
        assert!(matches!(a[1], Value::Int(20)));
        assert!(matches!(b[1], Value::Int(99)));
    }

    /// Blocks of every size up to the largest and one past it, freed in
    /// both orders and made again, with values that count references.
    #[test]
    fn blocks_are_used_again_and_every_value_is_dropped_once() {
        let text: std::rc::Rc<str> = std::rc::Rc::from("kept");
        for _ in 0..3 {
            for n in 0..=SMALL + 1 {
                let from: Vec<usize> = (0..n).collect();
                let made = |i: &usize| match i % 3 {
                    0 => Value::Str(text.clone()),
                    1 => Value::Int(*i as i64),
                    _ => Value::Agg(AggRc::of(&[1i64, 2], |i| Value::Int(*i))),
                };
                let mut first = AggRc::of(&from, made);
                let second = AggRc::of(&from, made);
                assert_eq!((first.len(), second.len()), (n, n));
                assert_eq!(first.small(), n <= SMALL);
                assert!(!AggRc::new(Vec::with_capacity(n)).small());
                let shared = first.clone();
                if n > 1 {
                    first.make_mut_slice()[1] = Value::Int(-7);
                    assert!(matches!(first[1], Value::Int(-7)));
                    assert!(matches!(shared[1], Value::Int(1)));
                }
                drop(first);
                drop(second);
                drop(shared);
                assert_eq!(std::rc::Rc::strong_count(&text), 1);
            }
        }
    }

    /// A thread that ends gives its blocks back, also those freed by a
    /// value that outlives the pool.
    #[test]
    fn a_thread_may_end_with_blocks_in_the_pool() {
        thread_local!(static LAST: Cell<Option<AggRc>> = const { Cell::new(None) });
        let ran = std::thread::spawn(|| {
            LAST.set(Some(AggRc::of(&[1i64, 2], |i| Value::Int(*i))));
            drop(AggRc::of(&[3i64], |i| Value::Int(*i)));
        });
        assert!(ran.join().is_ok());
    }

    #[test]
    fn value_variant_repr_c_layout_is_miri_clean() {
        assert_eq!(std::mem::size_of::<Value>(), 24);
        let v = Value::Variant(42, AggRc::new(vec![Value::Int(7), Value::Int(9)]));
        let ptr = &v as *const Value as *const u8;
        // SAFETY: `Value` is `#[repr(C, u64)]`; discriminant at +0 (u64), u32 tag at +8, AggRc at +16.
        unsafe {
            assert_eq!(*(ptr as *const u64), 7);
            assert_eq!(*(ptr.add(8) as *const u32), 42);
            let agg_ptr = *(ptr.add(16) as *const *const AggInner);
            assert_eq!((*agg_ptr).len, 2);
            assert!(matches!(*(*agg_ptr).ptr, Value::Int(7)));
            assert!(matches!(*(*agg_ptr).ptr.add(1), Value::Int(9)));
        }
    }
}
