//! `common/`: mpv's functions as `libmpv.a` exports them, the functions of
//! libavutil it calls, and the entry points of the shims in
//! `../common-difftest/shim/`. What `misc/` or `stream/` needed first is
//! declared in their modules.

use std::ffi::{c_char, c_double, c_int, c_long, c_void};

use crate::misc::Bstr;

/// `struct mp_rect`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MpRect {
    /// `x0`.
    pub x0: c_int,
    /// `y0`.
    pub y0: c_int,
    /// `x1`.
    pub x1: c_int,
    /// `y1`.
    pub y1: c_int,
}

/// `struct mp_decoder_entry`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MpDecoderEntry {
    /// `codec`.
    pub codec: *const c_char,
    /// `decoder`.
    pub decoder: *const c_char,
    /// `desc`.
    pub desc: *const c_char,
}

/// `struct mp_decoder_list`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MpDecoderList {
    /// `entries`.
    pub entries: *mut MpDecoderEntry,
    /// `num_entries`.
    pub num_entries: c_int,
}

/// `AVDictionaryEntry` of libavutil.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AvDictionaryEntry {
    /// `key`.
    pub key: *const c_char,
    /// `value`.
    pub value: *const c_char,
}

#[expect(
    missing_docs,
    reason = "each declaration is the C function of the same name; the C source documents it"
)]
unsafe extern "C" {
    // common/common.c
    pub fn mp_format_time_fmt(fmt: *const c_char, time: c_double) -> *mut c_char;
    pub fn mp_format_time(time: c_double, fractions: bool) -> *mut c_char;
    pub fn mp_format_double(
        talloc_ctx: *mut c_void,
        val: c_double,
        precision: c_int,
        plus_sign: bool,
        percent_sign: bool,
        trim: bool,
    ) -> *mut c_char;
    pub fn mp_rect_union(rc: *mut MpRect, rc2: *const MpRect);
    pub fn mp_rect_contains(rc: *mut MpRect, x: c_int, y: c_int) -> bool;
    pub fn mp_rect_intersection(rc: *mut MpRect, rc2: *const MpRect) -> bool;
    pub fn mp_rect_equals(rc1: *const MpRect, rc2: *const MpRect) -> bool;
    pub fn mp_rect_rotate(rc: *mut MpRect, w: c_int, h: c_int, rotation: c_int);
    pub fn mp_rect_subtract(rc1: *const MpRect, rc2: *const MpRect, res: *mut MpRect) -> c_int;
    pub fn mp_append_escaped_string_noalloc(
        talloc_ctx: *mut c_void,
        dst: *mut Bstr,
        src: *mut Bstr,
    ) -> bool;
    pub fn mp_strerror_buf(buf: *mut c_char, buf_size: usize, errnum: c_int) -> *mut c_char;
    pub fn mp_tag_str_buf(buf: *mut c_char, buf_size: usize, tag: u32) -> *mut c_char;
    pub fn mp_dup_str_array(tctx: *mut c_void, s: *const *const c_char) -> *mut *mut c_char;
    pub fn mp_lcm(x: c_int, y: c_int) -> c_int;
    pub fn mp_gcd(x: i64, y: i64) -> i64;

    // common/codecs.c
    pub fn mp_add_decoder(
        list: *mut MpDecoderList,
        codec: *const c_char,
        decoder: *const c_char,
        desc: *const c_char,
    );
    pub fn mp_select_decoders(
        log: *mut c_void,
        all: *mut MpDecoderList,
        codec: *const c_char,
        selection: *const c_char,
    ) -> *mut MpDecoderList;
    pub fn mp_append_decoders(list: *mut MpDecoderList, a: *mut MpDecoderList);
    pub fn mp_print_decoders(
        log: *mut c_void,
        msgl: c_int,
        header: *const c_char,
        list: *mut MpDecoderList,
    );

    // common/tags.c
    pub fn mp_tags_set_str(tags: *mut c_void, key: *const c_char, value: *const c_char);
    pub fn mp_tags_set_bstr(tags: *mut c_void, key: Bstr, value: Bstr);
    pub fn mp_tags_remove_str(tags: *mut c_void, key: *const c_char);
    pub fn mp_tags_remove_bstr(tags: *mut c_void, key: Bstr);
    pub fn mp_tags_get_str(tags: *mut c_void, key: *const c_char) -> *mut c_char;
    pub fn mp_tags_get_bstr(tags: *mut c_void, key: Bstr) -> *mut c_char;
    pub fn mp_tags_clear(tags: *mut c_void);
    pub fn mp_tags_dup(tparent: *mut c_void, tags: *mut c_void) -> *mut c_void;
    pub fn mp_tags_replace(dst: *mut c_void, src: *mut c_void);
    pub fn mp_tags_filtered(
        tparent: *mut c_void,
        tags: *mut c_void,
        list: *const *const c_char,
    ) -> *mut c_void;
    pub fn mp_tags_merge(tags: *mut c_void, src: *mut c_void);
    pub fn mp_tags_copy_from_av_dictionary(tags: *mut c_void, av_dict: *mut c_void);
    pub fn mp_tags_move_from_av_dictionary(tags: *mut c_void, av_dict_ptr: *mut *mut c_void);

    // libavutil
    pub fn av_gcd(a: i64, b: i64) -> i64;
    pub fn av_strerror(errnum: c_int, errbuf: *mut c_char, errbuf_size: usize) -> c_int;
    pub fn av_dict_set(
        pm: *mut *mut c_void,
        key: *const c_char,
        value: *const c_char,
        flags: c_int,
    ) -> c_int;
    pub fn av_dict_get(
        m: *const c_void,
        key: *const c_char,
        prev: *const AvDictionaryEntry,
        flags: c_int,
    ) -> *const AvDictionaryEntry;
    pub fn av_dict_free(m: *mut *mut c_void);

    // common-difftest/shim/common_shim.c
    pub fn dt_mp_snprintf_cat(
        str: *mut c_char,
        size: usize,
        format: *const c_char,
        ints: *const c_long,
        dbls: *const c_double,
    ) -> c_int;
    pub fn dt_mp_tprintf_buf(
        buf: *mut c_char,
        buf_size: usize,
        format: *const c_char,
        ints: *const c_long,
        dbls: *const c_double,
    ) -> *mut c_char;
    pub fn dt_tags_new() -> *mut c_void;
    pub fn dt_tags_push(tags: *mut c_void, key: *const c_char, value: *const c_char);

    // common-difftest/shim/static_codecs.c
    pub fn dt_add_new(to: *mut MpDecoderList, entry: *mut MpDecoderEntry, codec: *const c_char);
    pub fn dt_decoder_list_new() -> *mut MpDecoderList;

    // common-difftest/shim/static_common.c
    pub fn dt_mp_parse_escape(talloc_ctx: *mut c_void, dst: *mut Bstr, code: *mut Bstr) -> bool;

    // common-difftest/shim/msg_shim.c
    pub fn dt_msg_record();
    pub fn dt_msg_recorded(len: *mut usize) -> *mut u8;

    // common-difftest/shim/cdouble_shim.c
    pub fn dt_double_neg(a: c_double) -> c_double;
    pub fn dt_double_abs(a: c_double) -> c_double;
    pub fn dt_double_add(a: c_double, b: c_double) -> c_double;
    pub fn dt_double_sub(a: c_double, b: c_double) -> c_double;
    pub fn dt_double_mul(a: c_double, b: c_double) -> c_double;
    pub fn dt_double_div(a: c_double, b: c_double) -> c_double;
    pub fn dt_double_lt(a: c_double, b: c_double) -> bool;
    pub fn dt_double_from_i64(v: i64) -> c_double;
    pub fn dt_double_to_i64(a: c_double) -> i64;
    pub fn dt_double_lrint(a: c_double) -> i64;
}
