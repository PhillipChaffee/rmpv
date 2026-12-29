//! The `struct mpv_global *` a stream holds (`common/global.h`).
//!
//! The global holds the root log, the options a stream reads and the
//! protocols registered with `mpv_stream_cb_add_ro`. [`MpvGlobal`] is the
//! number of the global in a table of [`crate::real`]; what `stream/` reads
//! from it are methods of [`crate::host::Host`]. Copying the number is
//! copying the C pointer.

/// `struct mpv_global *`: the number of the global.
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct MpvGlobal {
    /// The number of the global.
    pub id: u64,
}

/// A copy of the pointer.
#[must_use]
pub fn global_share(g: &MpvGlobal) -> MpvGlobal {
    MpvGlobal { id: g.id }
}
