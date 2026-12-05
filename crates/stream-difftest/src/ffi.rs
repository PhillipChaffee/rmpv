//! mpv's stream functions and the entry points of the C shims.

use std::ffi::{c_char, c_int, c_long, c_void};

pub use rmpv_misc_difftest::ffi::Bstr;

/// `struct dt_stream_state` of `shim/dt_stream.h`: the scalar fields of a
/// `struct stream`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StreamState {
    /// `pos`.
    pub pos: i64,
    /// `total_unbuffered_read_bytes`.
    pub total_unbuffered_read_bytes: u64,
    /// `total_stream_seeks`.
    pub total_stream_seeks: u64,
    /// `eof`.
    pub eof: i32,
    /// `mode`.
    pub mode: i32,
    /// `stream_origin`.
    pub stream_origin: i32,
    /// The bit-fields, `streaming` in bit 0 and the rest in the C's order.
    pub flags: i32,
    /// Which pointers are set: `fill_buffer`, `write_buffer`, `seek`,
    /// `get_size`, `control`, `close`, `buffer`, `cancel` from bit 0.
    pub has: i32,
    /// `requested_buffer_size`.
    pub requested_buffer_size: i32,
    /// `buf_start`.
    pub buf_start: u32,
    /// `buf_cur`.
    pub buf_cur: u32,
    /// `buf_end`.
    pub buf_end: u32,
    /// `buffer_mask`.
    pub buffer_mask: u32,
}

#[expect(
    missing_docs,
    reason = "each declaration is the C function of the same name; the C source documents it"
)]
unsafe extern "C" {
    pub fn free(p: *mut c_void);

    // libc, for the tests that hand a stream a descriptor or a FIFO
    pub fn dup2(old: c_int, new: c_int) -> c_int;
    pub fn pipe(fds: *mut c_int) -> c_int;
    pub fn close(fd: c_int) -> c_int;
    pub fn mkfifo(path: *const c_char, mode: u32) -> c_int;
    pub fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    pub fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;

    // misc/thread_tools.c
    pub fn mp_cancel_new(talloc_ctx: *mut c_void) -> *mut c_void;
    pub fn mp_cancel_trigger(c: *mut c_void);
    pub fn mp_cancel_reset(c: *mut c_void);
    pub fn ta_free(p: *mut c_void);

    // shim/stream_shim.c
    pub fn dt_cb_new(
        data: *const u8,
        data_len: i64,
        reads: *const i64,
        num_reads: c_int,
        seeks: *const i64,
        num_seeks: c_int,
        open_ret: c_int,
        fns: c_int,
        size_ret: i64,
    ) -> *mut c_void;
    pub fn dt_cb_counters(cb: *mut c_void, out: *mut i64);
    pub fn dt_cb_free(cb: *mut c_void);
    pub fn dt_env_new(
        buffer_size: i64,
        load_unsafe_playlists: c_int,
        access_references: c_int,
        register_cb: c_int,
    ) -> *mut c_void;
    pub fn dt_env_set(env: *mut c_void, name: *const c_char, value: *const c_char) -> c_int;
    pub fn dt_env_set_list(
        env: *mut c_void,
        name: *const c_char,
        map: c_int,
        items: *mut *mut c_char,
        n: c_int,
    ) -> c_int;
    pub fn dt_env_global(env: *mut c_void) -> *mut c_void;
    pub fn dt_env_next_cb(env: *mut c_void, cb: *mut c_void);
    pub fn dt_env_log(
        env: *mut c_void,
        level: *mut c_int,
        prefix: *mut *mut c_char,
        text: *mut *mut c_char,
    ) -> bool;
    pub fn dt_env_log_ptr(env: *mut c_void) -> *mut c_void;
    pub fn dt_env_free(env: *mut c_void);
    pub fn dt_stream_create_with_args(
        global: *mut c_void,
        cancel: *mut c_void,
        url: *const c_char,
        flags: c_int,
        sinfo: c_int,
        special: c_int,
        data: *mut c_void,
        len: i64,
        ret: *mut *mut c_void,
    ) -> c_int;
    pub fn dt_stream_get(s: *mut c_void, o: *mut StreamState);
    pub fn dt_stream_set(s: *mut c_void, i: *const StreamState);
    pub fn dt_stream_ring(s: *mut c_void, len: *mut usize) -> *mut u8;
    pub fn dt_stream_str(s: *mut c_void, which: c_int) -> *const c_char;
    pub fn dt_call_fill_buffer(s: *mut c_void, buffer: *mut c_void, max_len: c_int) -> c_int;
    pub fn dt_call_seek(s: *mut c_void, pos: i64) -> c_int;
    pub fn dt_call_get_size(s: *mut c_void) -> i64;
    pub fn dt_stream_read_char(s: *mut c_void) -> c_int;
    pub fn dt_stream_tell(s: *mut c_void) -> i64;
    pub fn dt_stream_read_complete(s: *mut c_void, max_size: c_int, out: *mut *mut u8) -> i64;
    pub fn dt_stream_read_file2(
        filename: *const c_char,
        flags: c_int,
        global: *mut c_void,
        max_size: c_int,
        out: *mut *mut u8,
    ) -> i64;
    pub fn dt_stream_read_file(
        filename: *const c_char,
        global: *mut c_void,
        max_size: c_int,
        out: *mut *mut u8,
    ) -> i64;
    pub fn dt_stream_get_proto_list(safe_only: bool) -> *mut c_char;
    pub fn dt_stream_print_proto_list(env: *mut c_void);
    pub fn dt_mp_url_escape(s: *const c_char, ok: *const c_char) -> *mut c_char;
    pub fn dt_mp_url_unescape(url: *const c_char) -> *mut c_char;
    pub fn dt_parse_byte_size(
        env: *mut c_void,
        name: *const c_char,
        param: Bstr,
        dst: *mut i64,
    ) -> c_int;

    // shim/static_stream.c
    pub fn dt_hex2dec(c: c_char) -> c_int;
    pub fn dt_match_proto(url: *const c_char, proto: *const c_char) -> i64;
    pub fn dt_check_origin(src: c_int, new: c_int) -> c_int;
    pub fn dt_ring_copy(s: *mut c_void, dst: *mut c_void, len: c_int, pos: c_int) -> c_int;
    pub fn dt_stream_resize_buffer(s: *mut c_void, keep: c_int, new: c_int) -> bool;
    pub fn dt_stream_read_unbuffered(s: *mut c_void, buf: *mut c_void, len: c_int) -> c_int;
    pub fn dt_stream_read_more(s: *mut c_void, forward: c_int) -> bool;
    pub fn dt_stream_skip_read(s: *mut c_void, len: i64) -> bool;
    pub fn dt_stream_seek_unbuffered(s: *mut c_void, newpos: i64) -> bool;

    // shim/static_stream_concat.c and shim/static_stream_slice.c
    pub fn dt_combine_origin(cur: c_int, new: c_int) -> c_int;
    pub fn dt_concat_priv(s: *mut c_void, num_streams: *mut c_int, size: *mut i64, cur: *mut c_int);
    pub fn dt_concat_sub(s: *mut c_void, n: c_int) -> *mut c_void;
    pub fn dt_slice_priv(s: *mut c_void, slice_start: *mut i64, slice_max_end: *mut i64);
    pub fn dt_slice_inner(s: *mut c_void) -> *mut c_void;
    pub fn dt_parse_slice_range(
        log: *mut c_void,
        url: *const c_char,
        slice_start: *mut i64,
        slice_max_end: *mut i64,
        path: *mut *mut c_char,
    ) -> c_int;

    // shim/static_stream_file.c
    pub fn dt_file_priv(s: *mut c_void, fd: *mut c_int, flags: *mut c_int, orig_size: *mut i64);
    pub fn dt_file_get_size(fd: c_int, seekable: bool) -> i64;
    pub fn dt_check_stream_network(fd: c_int) -> bool;
    pub fn dt_check_stream_network_type(f_type: c_long) -> bool;
    pub fn dt_mp_file_url_to_filename(url: Bstr) -> *mut c_char;
    pub fn dt_mp_file_get_path(url: Bstr) -> *mut c_char;

    // shim/static_stream_aes_ctr.c
    pub fn dt_aes_priv(s: *mut c_void, iv: *mut u8);
    pub fn dt_aes_inner(s: *mut c_void) -> *mut c_void;
    pub fn dt_apply_keystream(
        key: *const u8,
        key_len: c_int,
        iv: *const u8,
        pos: u64,
        data: *mut u8,
        len: c_int,
    );
    pub fn dt_aes_parse_url(
        log: *mut c_void,
        url: *const c_char,
        path_in: *const c_char,
        iv: *mut u8,
        has_aes: *mut c_int,
        block: *mut u8,
        path: *mut *mut c_char,
    ) -> c_int;
    pub fn dt_av_aes(key: *const u8, key_bits: c_int, buf: *mut u8, count: c_int) -> c_int;

    // stream/stream.c, stream_memory.c and stream_concat.c in libmpv.a
    pub fn stream_read(s: *mut c_void, mem: *mut c_void, total: c_int) -> c_int;
    pub fn stream_read_partial(s: *mut c_void, buf: *mut c_void, buf_size: c_int) -> c_int;
    pub fn stream_peek(s: *mut c_void, forward_size: c_int) -> c_int;
    pub fn stream_read_peek(s: *mut c_void, buf: *mut c_void, buf_size: c_int) -> c_int;
    pub fn stream_read_char_fallback(s: *mut c_void) -> c_int;
    pub fn stream_write_buffer(s: *mut c_void, buf: *mut c_void, len: c_int) -> c_int;
    pub fn stream_seek(s: *mut c_void, pos: i64) -> bool;
    pub fn stream_seek_skip(s: *mut c_void, pos: i64) -> bool;
    pub fn stream_drop_buffers(s: *mut c_void);
    pub fn stream_rebase_position(s: *mut c_void);
    pub fn stream_get_size(s: *mut c_void) -> i64;
    pub fn stream_skip_bom(s: *mut c_void) -> c_int;
    pub fn stream_control(s: *mut c_void, cmd: c_int, arg: *mut c_void) -> c_int;
    pub fn free_stream(s: *mut c_void);
    pub fn stream_create(
        url: *const c_char,
        flags: c_int,
        c: *mut c_void,
        global: *mut c_void,
    ) -> *mut c_void;
    pub fn open_output_stream(filename: *const c_char, global: *mut c_void) -> *mut c_void;
    pub fn stream_memory_open(global: *mut c_void, data: *mut c_void, len: c_int) -> *mut c_void;
    pub fn stream_concat_open(
        global: *mut c_void,
        c: *mut c_void,
        streams: *mut *mut c_void,
        num_streams: c_int,
    ) -> *mut c_void;
    pub fn stream_has_proto(proto: *const c_char) -> bool;
    pub fn mp_url_unescape_inplace(buf: *mut c_char);
}
