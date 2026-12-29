//! Ports of the parts of mpv's `common/tags.c` that `stream/` calls.

use rmpv_misc::bstr::{bstrcasecmp0, bstrto0};

/// `struct mp_tags`: keys and their values, in the order they were first
/// set. `num_keys` is the length of both lists. Each entry is a C string
/// without its terminator.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq, Default))]
pub struct MpTags {
    /// `keys`.
    pub keys: Vec<Vec<u8>>,
    /// `values`.
    pub values: Vec<Vec<u8>>,
}

/// `talloc_zero(NULL, struct mp_tags)`: no keys.
#[must_use]
pub fn mp_tags_new() -> MpTags {
    MpTags {
        keys: Vec::new(),
        values: Vec::new(),
    }
}

/// `mp_tags_set_bstr`: replaces the value of the first key equal to `key`
/// without regard to case, or appends a new pair. Both strings are stored
/// as C strings, so each ends at its first NUL byte.
///
/// The C parameter `tags` is `t` here: in the Lean translation a variable
/// named like its module hides the module.
pub fn mp_tags_set_bstr(t: &mut MpTags, key: &[u8], value: &[u8]) {
    let mut n = 0;
    while n < t.keys.len() {
        if bstrcasecmp0(key, &t.keys[n]) == 0 {
            t.values[n] = bstrto0(value);
            return;
        }
        n += 1;
    }
    t.keys.push(bstrto0(key));
    t.values.push(bstrto0(value));
}
