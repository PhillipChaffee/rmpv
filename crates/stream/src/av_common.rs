//! `AVDictionary` of libavutil as `stream_lavf.c` fills it, and the two
//! functions of `common/av_common.c` that take one.
//!
//! The dictionary is a list of entries in the order libavutil keeps them,
//! so that what the port hands to `avio_open2` can be compared with what
//! the C hands to it.

use rmpv_misc::clib::strcasecmp;
use rmpv_misc::cprintf::CArg;

use crate::host::Host;
use crate::msg::MpLog;

/// `AVDictionaryEntry`: a key and its value, both C strings.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct AvDictionaryEntry {
    /// `key`.
    pub key: Vec<u8>,
    /// `value`.
    pub value: Vec<u8>,
}

/// `AVDictionary *`: empty for NULL.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct AvDictionary {
    /// `elems`, `count` entries.
    pub elems: Vec<AvDictionaryEntry>,
}

/// The NULL dictionary.
#[must_use]
pub fn av_dict_new() -> AvDictionary {
    AvDictionary { elems: Vec::new() }
}

/// `av_dict_set(&m, key, value, 0)` with a `value` that is not NULL.
///
/// Without flags a key matches whatever its case. libavutil 58 puts the
/// last entry in the place of the one it replaces and adds the new entry
/// at the end.
pub fn av_dict_set(m: &mut AvDictionary, key: &[u8], value: &[u8]) {
    let mut found = m.elems.len();
    let mut i = 0;
    while found == m.elems.len() && i < m.elems.len() {
        if strcasecmp(&m.elems[i].key, key) == 0 {
            found = i;
        }
        i += 1;
    }
    if found < m.elems.len() {
        m.elems = without_entry(&m.elems, found);
    }
    m.elems.push(AvDictionaryEntry {
        key: key.to_vec(),
        value: value.to_vec(),
    });
}

/// `*tag = m->elems[--m->count]` of `av_dict_set`: the entries without
/// entry `found`, with the last one in its place.
fn without_entry(elems: &[AvDictionaryEntry], found: usize) -> Vec<AvDictionaryEntry> {
    let last = elems.len() - 1;
    let mut out = Vec::new();
    let mut i = 0;
    while i < last {
        let from = if i == found { last } else { i };
        out.push(AvDictionaryEntry {
            key: elems[from].key.clone(),
            value: elems[from].value.clone(),
        });
        i += 1;
    }
    out
}

/// `mp_set_avdict`. `kv` is the C list without the NULL at its end: a key,
/// its value, the next key and so on.
pub fn mp_set_avdict(dict: &mut AvDictionary, kv: &[Vec<u8>]) {
    let mut n = 0;
    while n * 2 + 1 < kv.len() {
        av_dict_set(dict, &kv[n * 2], &kv[n * 2 + 1]);
        n += 1;
    }
}

/// `mp_avdict_print_unset`.
pub fn mp_avdict_print_unset<H: Host>(h: &mut H, log: &MpLog, msgl: i32, dict: &AvDictionary) {
    let mut n = 0;
    while n < dict.elems.len() {
        h.mp_msg(
            log,
            msgl,
            b"Could not set AVOption %s='%s'\n",
            &[
                CArg::Str(Some(&dict.elems[n].key)),
                CArg::Str(Some(&dict.elems[n].value)),
            ],
        );
        n += 1;
    }
}
