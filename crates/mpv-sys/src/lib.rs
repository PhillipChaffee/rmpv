//! mpv's C functions, declared for the differential tests, and the few
//! operations on C pointers that those tests need.
//!
//! This is the only crate of the repository with `unsafe` code; every other
//! one forbids it. So the functions here are safe to call for the compiler
//! while the soundness of a call rests on the tests, which pass each pointer
//! as the function's documentation says. `README.md` says why.

#![expect(
    unsafe_code,
    reason = "calling C and following the pointers it returns is what the crate is for"
)]
#![expect(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "the callers forbid unsafe code, so they could not call an unsafe function; each \
              function documents what its pointer must be"
)]

mod common;
mod misc;
mod mux;
mod stream;

use std::ffi::{CStr, OsStr, c_char, c_int, c_void};
use std::mem::MaybeUninit;

pub use common::*;
pub use misc::*;
pub use mux::*;
pub use stream::*;

/// Calls a C function this crate declares.
///
/// The caller passes pointers that `Bstr::of`, a NUL-terminated buffer, a
/// local value or an earlier C call produced: each points to memory that
/// lives across the call and is as long as the length passed with it, and
/// an object of the C has not been freed.
#[macro_export]
macro_rules! c {
    ($f:ident($($a:expr),* $(,)?)) => {{
        // SAFETY: the declarations match the C prototypes, and the pointers
        // are as the documentation of this macro asks.
        unsafe { $crate::$f($($a),*) }
    }};
}

/// Copies `len` bytes out of a buffer a C function returned, which says that
/// many are readable at `start`.
///
/// # Panics
///
/// If `start` is NULL while `len` is not 0.
#[must_use]
pub fn copy_out(start: *const u8, len: usize) -> Vec<u8> {
    if len == 0 {
        return Vec::new();
    }
    assert!(!start.is_null(), "a NULL buffer of {len} bytes");
    // SAFETY: the caller got `start` and `len` from C code that says `len`
    // bytes are readable at `start`, and they stay so until the caller frees
    // the buffer after this copy.
    unsafe { std::slice::from_raw_parts(start, len) }.to_vec()
}

/// Copies a NUL-terminated string a C function returned, without the NUL.
///
/// # Panics
///
/// If `s` is NULL.
#[must_use]
pub fn copy_cstr(s: *const c_char) -> Vec<u8> {
    assert!(!s.is_null(), "a NULL string");
    // SAFETY: the caller got `s` from C code that returns a NUL-terminated
    // string, which stays valid until the caller frees it after this copy.
    unsafe { CStr::from_ptr(s) }.to_bytes().to_vec()
}

/// The `T` at the address a C callback was handed: the test gave the C a
/// pointer to it, and it outlives the C object that holds the pointer.
#[must_use]
pub const fn borrow<'a, T>(at: *const c_void) -> &'a T {
    // SAFETY: `at` came from a `T` that is alive, as documented.
    unsafe { &*at.cast::<T>() }
}

/// As [`borrow`], for a `T` that nothing else uses during the callback.
#[must_use]
pub const fn borrow_mut<'a, T>(at: *mut c_void) -> &'a mut T {
    // SAFETY: `at` came from a `T` that is alive and not otherwise used, as
    // documented.
    unsafe { &mut *at.cast::<T>() }
}

/// Takes back the box whose `Box::into_raw` the test handed to the C, which
/// is done with it.
#[must_use]
pub fn take_box<T>(at: *mut c_void) -> Box<T> {
    // SAFETY: `at` came from `Box::<T>::into_raw` and is taken back once, as
    // documented.
    unsafe { Box::from_raw(at.cast::<T>()) }
}

/// The struct that `fill`, a call of a C function, writes every field of.
pub fn filled<T>(fill: impl FnOnce(*mut T)) -> T {
    let mut value = MaybeUninit::uninit();
    fill(value.as_mut_ptr());
    // SAFETY: `fill` wrote every field, as documented.
    unsafe { value.assume_init() }
}

/// The calling thread's `errno`.
#[must_use]
pub fn errno() -> c_int {
    // SAFETY: __errno_location returns the calling thread's errno, which is
    // always valid to read.
    unsafe { *__errno_location() }
}

/// Sets the environment variable `name`, or removes it for `None`, while no
/// other thread reads or writes the environment.
pub fn set_env(name: &str, value: Option<&OsStr>) {
    // SAFETY: the caller keeps other threads away from the environment, as
    // documented.
    unsafe {
        match value {
            Some(value) => std::env::set_var(name, value),
            None => std::env::remove_var(name),
        }
    }
}

/// A C pointer that a test hands to another thread.
///
/// It names an object whose functions lock around every access, test state
/// that is only touched through atomics and mutexes, or an object that one
/// thread uses at a time; or it is an address that is never followed.
#[derive(Debug, Clone, Copy)]
pub struct Shared(pub *mut c_void);

// SAFETY: what the pointer names may be used from any thread, as documented.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

impl Shared {
    /// The pointer. A closure that calls this captures the whole struct, and
    /// not the pointer in it, which is not `Send`.
    #[must_use]
    pub const fn get(self) -> *mut c_void {
        self.0
    }
}
