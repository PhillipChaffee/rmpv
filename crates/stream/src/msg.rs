//! The types and constants of mpv's `common/msg.h` that `stream/` uses.
//!
//! The functions of the logger are methods of [`crate::host::Host`];
//! [`crate::real`] implements them.

/// `MSGL_FATAL`.
pub const MSGL_FATAL: i32 = 0;
/// `MSGL_ERR`.
pub const MSGL_ERR: i32 = 1;
/// `MSGL_WARN`.
pub const MSGL_WARN: i32 = 2;
/// `MSGL_INFO`.
pub const MSGL_INFO: i32 = 3;
/// `MSGL_V`.
pub const MSGL_V: i32 = 5;
/// `MSGL_DEBUG`.
pub const MSGL_DEBUG: i32 = 6;
/// `MSGL_TRACE`.
pub const MSGL_TRACE: i32 = 7;
/// `MSGL_MAX`.
pub const MSGL_MAX: i32 = 8;

/// `struct mp_log *`: a named place messages come from.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MpLog {
    /// `mp_null_log`, or a child of it: every message is dropped.
    pub null: bool,
    /// `prefix`: empty stands for NULL.
    pub prefix: Vec<u8>,
    /// `verbose_prefix`, the name messages are reported under.
    pub verbose_prefix: Vec<u8>,
    /// The highest level let through (`mp_msg_set_max_level`).
    pub max_level: i32,
}
