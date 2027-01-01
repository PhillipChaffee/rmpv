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

    // common/playlist.c. A playlist, an entry and a list of parameters are
    // opaque to the tests.
    pub fn mp_file_url_to_filename(talloc_ctx: *mut c_void, url: Bstr) -> *mut c_char;
    pub fn playlist_entry_new(filename: *const c_char) -> *mut c_void;
    pub fn playlist_entry_add_param(e: *mut c_void, name: Bstr, value: Bstr);
    pub fn playlist_entry_add_params(e: *mut c_void, params: *const [Bstr; 2], num_params: c_int);
    pub fn playlist_set_params(pl: *mut c_void, params: *const [Bstr; 2], num_params: c_int);
    pub fn playlist_insert_at(pl: *mut c_void, add: *mut c_void, at: *mut c_void);
    pub fn playlist_entry_unref(e: *mut c_void);
    pub fn playlist_remove(pl: *mut c_void, entry: *mut c_void);
    pub fn playlist_clear(pl: *mut c_void);
    pub fn playlist_clear_except_current(pl: *mut c_void);
    pub fn playlist_move(pl: *mut c_void, entry: *mut c_void, at: *mut c_void);
    pub fn playlist_append_file(pl: *mut c_void, filename: *const c_char);
    pub fn playlist_populate_playlist_path(pl: *mut c_void, path: *const c_char);
    pub fn playlist_shuffle(pl: *mut c_void);
    pub fn playlist_unshuffle(pl: *mut c_void);
    pub fn playlist_get_first(pl: *mut c_void) -> *mut c_void;
    pub fn playlist_get_last(pl: *mut c_void) -> *mut c_void;
    pub fn playlist_get_next(pl: *mut c_void, direction: c_int) -> *mut c_void;
    pub fn playlist_entry_get_rel(e: *mut c_void, direction: c_int) -> *mut c_void;
    pub fn playlist_get_first_in_next_playlist(
        pl: *mut c_void,
        direction: c_int,
    ) -> *mut c_void;
    pub fn playlist_get_first_in_same_playlist(
        entry: *mut c_void,
        current_playlist_path: *const c_char,
    ) -> *mut c_void;
    pub fn playlist_set_stream_flags(pl: *mut c_void, flags: c_int);
    pub fn playlist_transfer_entries_to(
        pl: *mut c_void,
        dst_index: c_int,
        source_pl: *mut c_void,
    ) -> i64;
    pub fn playlist_transfer_entries(pl: *mut c_void, source_pl: *mut c_void) -> i64;
    pub fn playlist_append_entries(pl: *mut c_void, source_pl: *mut c_void) -> i64;
    pub fn playlist_entry_to_index(pl: *mut c_void, e: *mut c_void) -> c_int;
    pub fn playlist_entry_count(pl: *mut c_void) -> c_int;
    pub fn playlist_entry_from_index(pl: *mut c_void, index: c_int) -> *mut c_void;
    pub fn playlist_set_current(pl: *mut c_void);

    // common/stats.c, and what it calls of options/m_option.c. A base is in
    // its `struct mpv_global`, and a context is opaque.
    pub fn stats_global_init(global: *mut c_void);
    pub fn stats_ctx_create(
        ta_parent: *mut c_void,
        global: *mut c_void,
        prefix: *const c_char,
    ) -> *mut c_void;
    pub fn stats_value(ctx: *mut c_void, name: *const c_char, val: f64);
    pub fn stats_size_value(ctx: *mut c_void, name: *const c_char, val: f64);
    pub fn stats_time_start(ctx: *mut c_void, name: *const c_char);
    pub fn stats_time_end(ctx: *mut c_void, name: *const c_char);
    pub fn stats_event(ctx: *mut c_void, name: *const c_char);
    pub fn stats_register_thread_cputime(ctx: *mut c_void, name: *const c_char);
    pub fn stats_unregister_thread(ctx: *mut c_void, name: *const c_char);
    pub fn format_file_size(size: i64) -> *mut c_char;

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

    // common-difftest/shim/static_playlist.c
    pub fn dt_playlist_update_indexes(pl: *mut c_void, start: c_int, end: c_int);
    pub fn dt_cmp_unshuffle(a: *mut c_void, b: *mut c_void) -> c_int;

    // common-difftest/shim/playlist_shim.c
    pub fn dt_world_new() -> *mut c_void;
    pub fn dt_world_free(w: *mut c_void);
    pub fn dt_world_add_entry(w: *mut c_void, e: *mut c_void);
    pub fn dt_world_add_list(w: *mut c_void, pl: *mut c_void);
    pub fn dt_world_entry(w: *mut c_void, n: c_int) -> *mut c_void;
    pub fn dt_world_list(w: *mut c_void, n: c_int) -> *mut c_void;
    pub fn dt_world_entry_number(w: *mut c_void, e: *const c_void) -> c_int;
    pub fn dt_world_raw_entry(
        w: *mut c_void,
        pl: *mut c_void,
        pl_index: c_int,
        id: u64,
        filename: *const c_char,
        playlist_path: *const c_char,
        title: *const c_char,
        original_index: c_int,
        reserved: c_int,
        stream_flags: c_int,
        bits: c_int,
    );
    pub fn dt_world_set_list(
        pl: *mut c_void,
        current: *mut c_void,
        bits: c_int,
        playlist_dir: *const c_char,
        id_alloc: u64,
    );
    pub fn dt_world_set_entries(w: *mut c_void, pl: *mut c_void, numbers: *const c_int);
    pub fn dt_playlist_new() -> *mut c_void;
    pub fn dt_world_dump(w: *mut c_void, len: *mut usize) -> *mut u8;
    pub fn dt_script_demuxer(kind: c_int, playlist: *mut c_void, filetype: *const c_char);
    pub fn dt_script_end() -> *mut c_void;
    pub fn dt_playlist_parse_file(
        file: *const c_char,
        cancel: *mut c_void,
        log: *mut c_void,
    ) -> *mut c_void;
    pub fn dt_fix_rand_seed(words: *const u64);
    pub fn dt_world_set_current(pl: *mut c_void, current: *mut c_void);
    pub fn dt_playlist_dies(
        op: c_int,
        pl: *mut c_void,
        source: *mut c_void,
        a: *mut c_void,
        b: *mut c_void,
        n: c_int,
    ) -> bool;

    // common-difftest/shim/qsort_shim.c
    pub fn dt_qsort(
        base: *mut usize,
        n: usize,
        table: *const c_int,
        kinds: usize,
        calls: *mut i64,
    ) -> usize;

    // common-difftest/shim/static_stats.c
    pub fn dt_stats_global_new(log: *mut c_void) -> *mut c_void;
    pub fn dt_stats_lock_expected(global: *mut c_void);
    pub fn dt_stats_set_base(global: *mut c_void, active: bool, last_time: i64);
    pub fn dt_stats_raw_entry(
        ctx: *mut c_void,
        name: *const c_char,
        val_type: c_int,
        val_d: f64,
        v: *const i64,
    );
    pub fn dt_stats_find_entry(ctx: *mut c_void, name: *const c_char) -> c_int;
    pub fn dt_stats_cmp_entry(a: *mut c_void, i: c_int, b: *mut c_void, j: c_int) -> c_int;
    pub fn dt_stats_static_value(
        ctx: *mut c_void,
        name: *const c_char,
        val: f64,
        val_type: c_int,
    );
    pub fn dt_stats_register_thread(ctx: *mut c_void, name: *const c_char, val_type: c_int);
    pub fn dt_stats_add_stat(
        ctx: *mut c_void,
        index: c_int,
        count: c_int,
        suffix: *const c_char,
        num_val: f64,
        text: *mut c_char,
        len: *mut usize,
    ) -> *mut u8;
    pub fn dt_stats_query(global: *mut c_void, len: *mut usize) -> *mut u8;
    pub fn dt_stats_dump(
        global: *mut c_void,
        ctxs: *const *mut c_void,
        num: c_int,
        len: *mut usize,
    ) -> *mut u8;
    pub fn dt_thread_cpu_time_ns() -> i64;
    pub fn dt_stats_dies(
        op: c_int,
        global: *mut c_void,
        ctx: *mut c_void,
        name: *const c_char,
    ) -> bool;

    // common-difftest/shim/stats_shim.c
    pub fn dt_stats_script(answers: *const i64, num: usize);
    pub fn dt_stats_script_end() -> usize;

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
