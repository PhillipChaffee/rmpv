//! Port of mpv's `common/codecs.c`: lists of decoders and the choice among
//! them.

use rmpv_misc::bstr::{bstr_equals0, bstr_split_tok, bstr0, bstrdup0};
use rmpv_misc::clib::strcmp;
use rmpv_misc::cprintf::CArg;

use crate::host::Host;
use crate::msg::{MSGL_WARN, MpLog};

/// `struct mp_decoder_entry`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MpDecoderEntry {
    /// `codec`, the name of the codec.
    pub codec: Vec<u8>,
    /// `decoder`, the name of the decoder.
    pub decoder: Vec<u8>,
    /// `desc`, the description, which `mp_add_lavc_decoders` leaves NULL
    /// for a codec without a long name.
    pub desc: Option<Vec<u8>>,
}

/// `struct mp_decoder_list`. `num_entries` is the length of the list.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MpDecoderList {
    /// `entries`.
    pub entries: Vec<MpDecoderEntry>,
}

/// `talloc_zero(NULL, struct mp_decoder_list)`: no entries.
#[must_use]
pub fn mp_decoder_list_new() -> MpDecoderList {
    MpDecoderList {
        entries: Vec::new(),
    }
}

/// `mp_add_decoder`. The C also takes NULL for `codec` and `decoder`, but
/// then every other function that reads the entry crashes.
pub fn mp_add_decoder(list: &mut MpDecoderList, codec: &[u8], decoder: &[u8], desc: Option<&[u8]>) {
    let entry = MpDecoderEntry {
        codec: bstrdup0(bstr0(codec)),
        decoder: bstrdup0(bstr0(decoder)),
        desc: match desc {
            Some(d) => Some(bstrdup0(bstr0(d))),
            None => None,
        },
    };
    list.entries.push(entry);
}

/// `add_new`. Despite the C's comment, it does not look for the entry in
/// the list.
pub fn add_new(to: &mut MpDecoderList, entry: Option<&MpDecoderEntry>, codec: Option<&[u8]>) {
    let entry = match entry {
        Some(e) => e,
        None => return,
    };
    let mismatch = match codec {
        Some(c) => strcmp(&entry.codec, c) != 0,
        None => false,
    };
    if mismatch {
        return;
    }
    let desc = match &entry.desc {
        Some(d) => Some(&d[..]),
        None => None,
    };
    mp_add_decoder(to, &entry.codec, &entry.decoder, desc);
}

/// `mp_select_decoders`. An empty `selection` stands for NULL too, which
/// `bstr0` makes the same.
pub fn mp_select_decoders<H: Host>(
    h: &mut H,
    log: MpLog,
    all: &MpDecoderList,
    codec: Option<&[u8]>,
    selection: &[u8],
) -> MpDecoderList {
    let mut list = mp_decoder_list_new();
    let codec = codec_or_unknown(codec);
    let mut stop = false;
    let mut sel = bstr0(selection);
    while !stop && !sel.is_empty() {
        let (_, entry, rest) = bstr_split_tok(sel, b",");
        sel = rest;
        stop = select_entry(h, log, &mut list, all, entry, &codec);
    }
    if !stop {
        let mut n = 0;
        while n < all.entries.len() {
            add_new(&mut list, Some(&all.entries[n]), Some(&codec));
            n += 1;
        }
    }
    list
}

/// The body of the first loop of [`mp_select_decoders`]: whether the C jumps
/// to `done`.
fn select_entry<H: Host>(
    h: &mut H,
    log: MpLog,
    list: &mut MpDecoderList,
    all: &MpDecoderList,
    entry: &[u8],
    codec: &[u8],
) -> bool {
    if bstr_equals0(entry, b"-") {
        h.mp_msg(log, MSGL_WARN, b"Excluding codecs is deprecated.\n", &[]);
        return true;
    }
    add_named(list, all, entry, codec);
    false
}

/// `codec ? codec : "unknown"`. A copy, because Aeneas does not join a
/// parameter with a constant.
fn codec_or_unknown(codec: Option<&[u8]>) -> Vec<u8> {
    match codec {
        Some(c) => c.to_vec(),
        None => b"unknown".to_vec(),
    }
}

/// The inner loop of [`select_entry`]: adds the decoders of `all`
/// that have the name `entry`.
fn add_named(list: &mut MpDecoderList, all: &MpDecoderList, entry: &[u8], codec: &[u8]) {
    let mut n = 0;
    while n < all.entries.len() {
        if bstr_equals0(entry, &all.entries[n].decoder) {
            add_new(list, Some(&all.entries[n]), Some(codec));
        }
        n += 1;
    }
}

/// `mp_append_decoders`.
pub fn mp_append_decoders(list: &mut MpDecoderList, a: &MpDecoderList) {
    let mut n = 0;
    while n < a.entries.len() {
        add_new(list, Some(&a.entries[n]), None);
        n += 1;
    }
}

/// `mp_print_decoders`.
pub fn mp_print_decoders<H: Host>(
    h: &mut H,
    log: MpLog,
    msgl: i32,
    header: &[u8],
    list: &MpDecoderList,
) {
    h.mp_msg(log, msgl, b"%s\n", &[CArg::Str(Some(header))]);
    let mut n = 0;
    while n < list.entries.len() {
        print_entry(h, log, msgl, &list.entries[n]);
        n += 1;
    }
    if list.entries.is_empty() {
        h.mp_msg(log, msgl, b"    (no decoders)\n", &[]);
    }
}

/// The body of the loop of [`mp_print_decoders`].
fn print_entry<H: Host>(h: &mut H, log: MpLog, msgl: i32, entry: &MpDecoderEntry) {
    h.mp_msg(log, msgl, b"    %s", &[CArg::Str(Some(&entry.decoder))]);
    if strcmp(&entry.decoder, &entry.codec) != 0 {
        h.mp_msg(log, msgl, b" (%s)", &[CArg::Str(Some(&entry.codec))]);
    }
    let desc = match &entry.desc {
        Some(d) => Some(&d[..]),
        None => None,
    };
    h.mp_msg(log, msgl, b" - %s\n", &[CArg::Str(desc)]);
}
