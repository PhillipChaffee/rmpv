//! The types and constants of mpv's `common/msg.h` that the ported files
//! use.
//!
//! `mp_msg` itself is a method of [`crate::host::Host`], so a file that
//! logs does not depend on how the logger keeps its state.

/// `MSGL_FATAL`.
pub const MSGL_FATAL: i32 = 0;
/// `MSGL_ERR`.
pub const MSGL_ERR: i32 = 1;
/// `MSGL_WARN`.
pub const MSGL_WARN: i32 = 2;
/// `MSGL_INFO`.
pub const MSGL_INFO: i32 = 3;
/// `MSGL_STATUS`.
pub const MSGL_STATUS: i32 = 4;
/// `MSGL_V`.
pub const MSGL_V: i32 = 5;
/// `MSGL_DEBUG`.
pub const MSGL_DEBUG: i32 = 6;
/// `MSGL_TRACE`.
pub const MSGL_TRACE: i32 = 7;
/// `MSGL_STATS`.
pub const MSGL_STATS: i32 = 8;
/// `MSGL_MAX`.
pub const MSGL_MAX: i32 = MSGL_STATS;

/// `struct mp_log *`: the number of a log in the table of the host.
///
/// A number and not the struct, because every part of mpv keeps such a
/// pointer while the logger changes what it points to. Two equal numbers
/// are two equal pointers.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct MpLog {
    /// The number.
    pub id: u64,
}
