//! The types and constants of mpv's `common/msg.h` that `misc/` uses.
//!
//! The logger itself is outside `misc/`: [`crate::host::Host::mp_msg`].

/// `MSGL_V`.
pub const MSGL_V: i32 = 5;

/// `struct mp_log *`: a named place messages come from.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MpLog {
    /// `prefix`: empty stands for NULL.
    pub prefix: Vec<u8>,
}
