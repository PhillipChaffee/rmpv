//! The `struct mpv_global *` of `common/global.h`.
//!
//! [`MpvGlobal`] is the number of the global. What a ported file reads from
//! it is a method of [`crate::host::Host`], as in `rmpv-stream`.

/// `struct mpv_global *`: the number of the global. Copying the number is
/// copying the C pointer.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct MpvGlobal {
    /// The number.
    pub id: u64,
}
