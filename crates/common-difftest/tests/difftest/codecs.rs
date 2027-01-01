//! `common/codecs.c`.

use std::ffi::{c_char, c_int};
use std::ptr::null;

use rmpv_common::codecs::{self as port, MpDecoderEntry, MpDecoderList};
use rmpv_common::msg::MSGL_MAX;
use rmpv_common::real::RealHost;
use rmpv_common_difftest::log::{c_messages, log_pair, port_messages};
use rmpv_common_difftest::{N, opt_cstr, run, show};
use rmpv_misc_difftest::c;
use rmpv_misc_difftest::ffi::{self, borrow};
use rmpv_misc_difftest::input::{self, Rng, cstring};

/// A name that is often equal to another, with a comma or "-" now and then.
fn name(rng: &mut Rng) -> Vec<u8> {
    match rng.below(10) {
        0 => Vec::new(),
        1 => input::text(rng, 5),
        2 => b"-".to_vec(),
        3 => b"unknown".to_vec(),
        _ => rng
            .pick(&[&b"mp3"[..], b"mp3float", b"h264", b"h264_v4l2", b"MP3"])
            .to_vec(),
    }
}

/// The pointer of an optional C string that has its NUL.
fn ptr(s: Option<&Vec<u8>>) -> *const c_char {
    s.map_or(null(), |s| s.as_ptr().cast())
}

/// The same list for both sides.
fn lists(rng: &mut Rng) -> (*mut ffi::MpDecoderList, MpDecoderList) {
    let c_list = c!(dt_decoder_list_new());
    let mut r_list = port::mp_decoder_list_new();
    for _ in 0..rng.below(6) {
        let (codec, decoder) = (cstring(&name(rng)), cstring(&name(rng)));
        let desc = (!rng.chance(6)).then(|| cstring(&input::text(rng, 8)));
        c!(mp_add_decoder(
            c_list,
            codec.as_ptr().cast(),
            decoder.as_ptr().cast(),
            ptr(desc.as_ref())
        ));
        port::mp_add_decoder(&mut r_list, &codec, &decoder, desc.as_deref());
    }
    (c_list, r_list)
}

/// A copy of the C's list.
pub(crate) fn copy(list: *const ffi::MpDecoderList) -> Vec<MpDecoderEntry> {
    let list = borrow::<ffi::MpDecoderList>(list.cast());
    (0..list.num_entries as usize)
        .map(|n| {
            let e = borrow::<ffi::MpDecoderEntry>(list.entries.wrapping_add(n).cast());
            MpDecoderEntry {
                codec: opt_cstr(e.codec).unwrap(),
                decoder: opt_cstr(e.decoder).unwrap(),
                desc: opt_cstr(e.desc),
            }
        })
        .collect()
}

pub(crate) fn free(list: *mut ffi::MpDecoderList) {
    c!(ta_free(list.cast()));
}

#[test]
fn mp_add_decoder() {
    run("mp_add_decoder", 20, N, |rng| {
        let (c_list, r_list) = lists(rng);
        assert_eq!(copy(c_list), r_list.entries);
        free(c_list);
    });
}

#[test]
fn add_new() {
    run("add_new", 21, N, |rng| {
        let (c_from, r_from) = lists(rng);
        let (c_to, mut r_to) = lists(rng);
        let codec = (!rng.chance(4)).then(|| cstring(&name(rng)));
        // One past the last entry stands for a NULL entry.
        let n = rng.below(r_from.entries.len() + 1);
        let entry = r_from.entries.get(n);
        let c_entry = if entry.is_some() {
            borrow::<ffi::MpDecoderList>(c_from.cast())
                .entries
                .wrapping_add(n)
        } else {
            std::ptr::null_mut()
        };
        c!(dt_add_new(c_to, c_entry, ptr(codec.as_ref())));
        port::add_new(&mut r_to, entry, codec.as_deref());
        assert_eq!(copy(c_to), r_to.entries);
        free(c_from);
        free(c_to);
    });
}

#[test]
fn mp_append_decoders() {
    run("mp_append_decoders", 22, N, |rng| {
        let (c_list, mut r_list) = lists(rng);
        let (c_more, r_more) = lists(rng);
        c!(mp_append_decoders(c_list, c_more));
        port::mp_append_decoders(&mut r_list, &r_more);
        assert_eq!(copy(c_list), r_list.entries);
        free(c_list);
        free(c_more);
    });
}

#[test]
fn mp_select_decoders() {
    run("mp_select_decoders", 23, N, |rng| {
        let (c_all, r_all) = lists(rng);
        let codec = (!rng.chance(6)).then(|| cstring(&name(rng)));
        let selection = (!rng.chance(8)).then(|| {
            let mut s = Vec::new();
            for _ in 0..rng.below(5) {
                s.extend(name(rng));
                if !rng.chance(8) {
                    s.push(b',');
                }
            }
            cstring(&s)
        });
        let (c_log, r_log) = log_pair(rng.next_u64());
        let mut c_list = std::ptr::null_mut();
        let c_log_lines = c_messages(|| {
            c_list = c!(mp_select_decoders(
                c_log,
                c_all,
                ptr(codec.as_ref()),
                ptr(selection.as_ref())
            ));
        });
        let mut r_list = None;
        let r_log_lines = port_messages(|| {
            r_list = Some(port::mp_select_decoders(
                &mut RealHost,
                r_log,
                &r_all,
                codec.as_deref(),
                selection.as_deref().unwrap_or_default(),
            ));
        });
        let what = show(selection.as_deref().unwrap_or_default());
        assert_eq!(copy(c_list), r_list.unwrap().entries, "{what}");
        assert_eq!(c_log_lines, r_log_lines, "{what}");
        free(c_all);
        free(c_list);
    });
}

#[test]
fn mp_print_decoders() {
    run("mp_print_decoders", 24, N, |rng| {
        let (c_list, r_list) = lists(rng);
        let header = cstring(&input::text(rng, 12));
        let level = rng.below(MSGL_MAX as usize + 1) as c_int;
        let (c_log, r_log) = log_pair(rng.next_u64());
        let want = c_messages(|| {
            c!(mp_print_decoders(
                c_log,
                level,
                header.as_ptr().cast(),
                c_list
            ));
        });
        let got = port_messages(|| {
            port::mp_print_decoders(&mut RealHost, r_log, level, &header, &r_list);
        });
        assert_eq!(want, got);
        free(c_list);
    });
}
