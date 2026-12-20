//! `#[repr(C)]` refcounted backing block for `Value::Agg`.
//!
//! Replaces the legacy runtime `Rc`/`Vec` layout probe in `jit::exe::shape()`
//! with compile-time `#[repr(C)]` + `core::mem::offset_of!` guarantees (M9
//! v5.5.0). Verified under Miri (`cargo +nightly miri test --lib agg`).
#![allow(unsafe_code)]

use crate::value::{Items, Value};
use std::cell::Cell;
use std::mem::ManuallyDrop;
use std::ops::Deref;
use std::ptr::NonNull;

/// `#[repr(C)]` header read directly by JIT machine code at compile-time
/// `core::mem::offset_of!` offsets (`strong`, `weak`, `ptr`, `len`).
#[repr(C)]
pub(crate) struct AggInner {
    pub strong: Cell<usize>,
    pub weak: Cell<usize>,
    pub ptr: *mut Value,
    pub len: usize,
    pub cap: usize,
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
        // SAFETY: `h.ptr` and `h.len` come from a valid `Vec<Value>`.
        unsafe { std::slice::from_raw_parts(h.ptr, h.len) }
    }

    pub(crate) fn make_mut_slice(&mut self) -> &mut [Value] {
        if self.strong_count() != 1 {
            let cloned = self.as_slice().to_vec();
            *self = Self::new(cloned);
        }
        // SAFETY: `strong == 1` guarantees exclusive access to `AggInner` and its elements.
        let h = unsafe { self.inner.as_mut() };
        unsafe { std::slice::from_raw_parts_mut(h.ptr, h.len) }
    }

    /// Takes the owned `Vec<Value>` out when uniquely owned (`strong == 1`),
    /// leaving an empty slice so iterative drop frees children without recursion.
    pub(crate) fn take_if_unique(&mut self) -> Option<Vec<Value>> {
        if self.strong_count() != 1 {
            return None;
        }
        // SAFETY: `strong == 1` guarantees unique ownership.
        let h = unsafe { self.inner.as_mut() };
        if h.len == 0 {
            return None;
        }
        let v = unsafe { Vec::from_raw_parts(h.ptr, h.len, h.cap) };
        let mut empty = ManuallyDrop::new(Vec::<Value>::new());
        h.ptr = empty.as_mut_ptr();
        h.len = 0;
        h.cap = 0;
        Some(v)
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
