//! Support for the differential tests of `rmpv-misc` against mpv's C.
//!
//! `ffi`, the crate `rmpv-mpv-sys`, declares mpv's functions as `libmpv.a`
//! exports them, and the `dt_*` entry points of the C shims in `shim/`. `input` generates test
//! inputs from fixed seeds. `node_wire` carries `mpv_node` trees across
//! the boundary. (Plain names, not links: without the build the modules do
//! not exist and a link would not resolve.)
//!
//! The crate is empty unless the build script found mpv's static build.

#![cfg_attr(
    not(mpv_build),
    expect(
        unused_crate_dependencies,
        reason = "without mpv's build the crate is empty, and only the tests it then lacks use the port"
    )
)]
#![cfg(mpv_build)]

pub mod host;
#[expect(
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
pub mod input;
#[expect(
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
pub mod node_wire;

// Only the integration tests call the port.
use rmpv_misc as _;
pub use rmpv_mpv_sys as ffi;
pub use rmpv_mpv_sys::{c, copy_cstr, copy_out};

/// Takes ownership of a `malloc`ed buffer from a shim and frees it.
#[must_use]
pub fn take_malloced(start: *mut u8, len: usize) -> Vec<u8> {
    let out = copy_out(start, len);
    c!(free(start.cast()));
    out
}

/// Where a view sits in the buffer it was cut from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    /// Offset of the first byte from the start of the buffer. `None` for a
    /// C view whose `start` is NULL.
    pub offset: Option<usize>,
    /// The number of bytes.
    pub len: usize,
}

/// The position of a C view within `base`.
#[must_use]
pub fn c_view(base: &[u8], v: ffi::Bstr) -> View {
    let offset = if v.start.is_null() {
        None
    } else {
        Some((v.start as usize).wrapping_sub(base.as_ptr() as usize))
    };
    View { offset, len: v.len }
}

/// The position of a Rust view within `base`.
#[must_use]
pub fn r_view(base: &[u8], v: &[u8]) -> View {
    View {
        offset: Some((v.as_ptr() as usize).wrapping_sub(base.as_ptr() as usize)),
        len: v.len(),
    }
}

/// Whether a C view and a Rust view are the same part of the buffer. A NULL
/// C view matches any empty Rust view, as the port has no NULL views.
#[must_use]
pub fn same_view(c: View, r: View) -> bool {
    c.len == r.len && (c.offset == r.offset || (c.offset.is_none() && c.len == 0))
}

/// The sign of a comparison result: all that C defines for `memcmp` and its
/// relatives.
#[must_use]
pub const fn sign(v: i32) -> i32 {
    v.signum()
}

/// How many bytes are waiting to be read from `fd` (`FIONREAD`).
///
/// # Panics
///
/// If `ioctl` fails.
#[must_use]
pub fn fd_pending(fd: std::ffi::c_int) -> i32 {
    const FIONREAD: std::ffi::c_ulong = 0x541b;
    let mut n: std::ffi::c_int = 0;
    let r = c!(ioctl(fd, FIONREAD, &raw mut n));
    assert_eq!(r, 0, "ioctl(FIONREAD) on {fd}");
    n
}

/// Whether `poll` reports `fd` readable now.
#[must_use]
pub fn fd_readable(fd: std::ffi::c_int) -> bool {
    const POLLIN: i16 = 1;
    let mut p = ffi::PollFd {
        fd,
        events: POLLIN,
        revents: 0,
    };
    let r = c!(poll(&raw mut p, 1, 0));
    r == 1 && p.revents & POLLIN != 0
}

/// Runs `f` on its own thread and fails the calling test if it has not
/// finished after `seconds`.
///
/// A hung test then fails instead of blocking the run. The hung thread is
/// left behind; the test binary exits when the test harness does.
///
/// # Panics
///
/// On the timeout, and with `f`'s panic if it panics.
#[expect(
    clippy::expect_used,
    clippy::panic,
    reason = "failing the calling test is what it is for"
)]
pub fn with_timeout<T: Send + 'static>(
    name: &str,
    seconds: u64,
    f: impl FnOnce() -> T + Send + 'static,
) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let _ = tx.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)));
        })
        .expect("spawn the test thread");
    match rx.recv_timeout(std::time::Duration::from_secs(seconds)) {
        Ok(Ok(v)) => {
            worker.join().expect("test thread");
            v
        }
        Ok(Err(panic)) => std::panic::resume_unwind(panic),
        Err(
            std::sync::mpsc::RecvTimeoutError::Timeout
            | std::sync::mpsc::RecvTimeoutError::Disconnected,
        ) => {
            panic!("{name}: no result after {seconds} s, the test hangs")
        }
    }
}
