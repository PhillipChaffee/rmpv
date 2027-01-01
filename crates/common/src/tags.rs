//! Port of mpv's `common/tags.c`: metadata tags, which are pairs of strings
//! whose keys are compared without regard to case.
//!
//! The C parameter `tags` is `t` here: in the Lean translation a variable
//! named like its module hides the module. A NULL `key` or `value` is the
//! empty string, which `bstr0` makes the same.

use rmpv_misc::bstr::{bstr0, bstrcasecmp0, bstrdup0, bstrto0};
use rmpv_misc::clib::{strlen, strncasecmp};
use rmpv_misc::cprintf::CArg;

use crate::avutil::{AV_DICT_IGNORE_SUFFIX, AvDictionary, av_dict_free, av_dict_get};
use crate::clib::vsnprintf;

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

/// `mp_tags_set_str`.
pub fn mp_tags_set_str(t: &mut MpTags, key: &[u8], value: &[u8]) {
    mp_tags_set_bstr(t, bstr0(key), bstr0(value));
}

/// `mp_tags_set_bstr`: replaces the value of the first key equal to `key`
/// without regard to case, or appends a new pair. Both strings are stored
/// as C strings, so each ends at its first NUL byte.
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

/// `mp_tags_remove_str`.
pub fn mp_tags_remove_str(t: &mut MpTags, key: &[u8]) {
    mp_tags_remove_bstr(t, bstr0(key));
}

/// `mp_tags_remove_bstr`. After it removes a pair, the C goes on with the
/// pair after the next one, so of two equal keys in a row one stays.
pub fn mp_tags_remove_bstr(t: &mut MpTags, key: &[u8]) {
    let mut n = 0;
    while n < t.keys.len() {
        if bstrcasecmp0(key, &t.keys[n]) == 0 {
            t.keys = remove_at(&t.keys, n);
            t.values = remove_at(&t.values, n);
        }
        n += 1;
    }
}

/// `MP_TARRAY_REMOVE_AT(list, len, at)` on a list of strings.
fn remove_at(list: &[Vec<u8>], at: usize) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < list.len() {
        if i != at {
            out.push(list[i].clone());
        }
        i += 1;
    }
    out
}

/// `mp_tags_get_str`.
#[must_use]
pub fn mp_tags_get_str<'a>(t: &'a MpTags, key: &[u8]) -> Option<&'a [u8]> {
    mp_tags_get_bstr(t, bstr0(key))
}

/// `mp_tags_get_bstr`.
#[must_use]
pub fn mp_tags_get_bstr<'a>(t: &'a MpTags, key: &[u8]) -> Option<&'a [u8]> {
    let mut n = 0;
    while n < t.keys.len() && bstrcasecmp0(key, &t.keys[n]) != 0 {
        n += 1;
    }
    if n < t.keys.len() {
        Some(&t.values[n])
    } else {
        None
    }
}

/// `mp_tags_clear`.
pub fn mp_tags_clear(t: &mut MpTags) {
    t.keys = Vec::new();
    t.values = Vec::new();
}

/// `mp_tags_dup`.
#[must_use]
pub fn mp_tags_dup(t: &MpTags) -> MpTags {
    let mut new = mp_tags_new();
    mp_tags_replace(&mut new, t);
    new
}

/// `mp_tags_replace`. The C may be called with `dst` equal to `src`, and
/// then empties it; the port cannot.
pub fn mp_tags_replace(dst: &mut MpTags, src: &MpTags) {
    mp_tags_clear(dst);
    let mut n = 0;
    while n < src.keys.len() {
        dst.keys.push(bstrdup0(bstr0(&src.keys[n])));
        dst.values.push(bstrdup0(bstr0(&src.values[n])));
        n += 1;
    }
}

/// The size of the buffer `mp_tags_filtered` builds a key in.
const SKEY_SIZE: usize = 320;

/// `mp_tags_filtered`. `list` is the C list without the NULL at its end,
/// and empty for NULL.
#[must_use]
pub fn mp_tags_filtered(t: &MpTags, list: &[Vec<u8>]) -> MpTags {
    let mut new = mp_tags_new();
    let mut n = 0;
    while n < list.len() {
        let keylen = strlen(&list[n]);
        if keylen < i32::MAX as usize {
            filter_key(&mut new, t, &list[n], keylen);
        }
        n += 1;
    }
    new
}

/// The body of the loop of [`mp_tags_filtered`]: copies the tags that the
/// entry `key` of the list names.
fn filter_key(new: &mut MpTags, t: &MpTags, key: &[u8], keylen: usize) {
    let prefix = keylen != 0 && key[keylen - 1] == b'*';
    let matchlen = if prefix {
        keylen as i32 - 1
    } else {
        keylen as i32 + 1
    };
    let mut x = 0;
    while x < t.keys.len() {
        if strncasecmp(&t.keys[x], key, matchlen as usize) == 0 {
            let skey = filtered_name(&t.keys[x], key, keylen, prefix, matchlen);
            mp_tags_set_str(new, &skey, &t.values[x]);
        }
        x += 1;
    }
}

/// The key under which [`mp_tags_filtered`] stores the tag `found`: with the
/// case of `key`, and cut to the 319 bytes that fit in the C's buffer.
fn filtered_name(
    found: &[u8],
    key: &[u8],
    keylen: usize,
    prefix: bool,
    matchlen: i32,
) -> [u8; SKEY_SIZE] {
    let mut skey = [0; SKEY_SIZE];
    let rest: &[u8] = if prefix { &found[keylen - 1..] } else { &[] };
    let _ = vsnprintf(
        &mut skey,
        SKEY_SIZE,
        b"%.*s%s",
        &[
            CArg::Int(matchlen),
            CArg::Str(Some(key)),
            CArg::Str(Some(rest)),
        ],
    );
    skey
}

/// `mp_tags_merge`.
pub fn mp_tags_merge(t: &mut MpTags, src: &MpTags) {
    let mut n = 0;
    while n < src.keys.len() {
        mp_tags_set_str(t, &src.keys[n], &src.values[n]);
        n += 1;
    }
}

/// `mp_tags_copy_from_av_dictionary`.
pub fn mp_tags_copy_from_av_dictionary(t: &mut MpTags, av_dict: &AvDictionary) {
    let mut entry = av_dict_get(av_dict, b"", None, AV_DICT_IGNORE_SUFFIX);
    while let Some(i) = entry {
        mp_tags_set_str(t, &av_dict.elems[i].key, &av_dict.elems[i].value);
        entry = av_dict_get(av_dict, b"", Some(i), AV_DICT_IGNORE_SUFFIX);
    }
}

/// `mp_tags_move_from_av_dictionary`: also frees the dictionary.
pub fn mp_tags_move_from_av_dictionary(t: &mut MpTags, av_dict_ptr: &mut AvDictionary) {
    mp_tags_copy_from_av_dictionary(t, av_dict_ptr);
    av_dict_free(av_dict_ptr);
}
