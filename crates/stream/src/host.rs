//! What `stream/` calls outside itself.
//!
//! That is mpv's logger, `mp_cancel`, the options and protocol list of
//! `struct mpv_global`, a libmpv client's callbacks, the system calls,
//! libavformat, the two operations on a `double` of `stream_lavf.c`, and
//! `talloc_free` of a stream.
//!
//! Each is a method of [`Host`], named after the C function or field it
//! stands for. A function of the port that reaches one takes the host as
//! its first parameter, `h: &mut H`, before the parameters of the C
//! function. Aeneas translates the trait to a structure with one field per
//! method and such a function to one that takes an instance of it, so the
//! translation of the port names no code outside `stream/` and has no
//! axiom for it. [`crate::real::RealHost`] is the implementation the
//! program runs.

use rmpv_misc::cprintf::CArg;

use crate::av_common::AvDictionary;
use crate::avio::AvioContext;
use crate::cancel::Cancel;
use crate::client::{OpenRo, StreamCbInfo};
use crate::global::MpvGlobal;
use crate::msg::MpLog;
use crate::network::MpNetworkOpts;
use crate::stream_h::{Stream, StreamOpts};

/// The world outside `stream/`. Every method may change it.
pub trait Host {
    /// `mp_msg(log, lev, format, ...)`, with the variadic arguments in
    /// `args`.
    fn mp_msg(&mut self, log: &MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]);
    /// `mp_log_new(talloc_ctx, parent, name)`.
    fn mp_log_new(&mut self, parent: &MpLog, name: &[u8]) -> MpLog;
    /// `mp_msg_set_max_level(log, lev)`.
    fn mp_msg_set_max_level(&mut self, log: &mut MpLog, lev: i32);
    /// `mp_null_log`.
    fn mp_null_log(&mut self) -> MpLog;

    /// `mp_cancel_test(c)`.
    fn mp_cancel_test(&mut self, c: &Cancel) -> bool;
    /// `mp_cancel_new(talloc_ctx)`.
    fn mp_cancel_new(&mut self) -> Cancel;
    /// `mp_cancel_new(p)`, then `mp_cancel_set_parent(new, parent)` and
    /// `mp_cancel_set_cb(new, info.cancel_fn, info.cookie)`, as `open_cb`
    /// of `stream_cb.c` chains them. Without a `cancel_fn` no callback is
    /// set.
    fn mp_cancel_new_child(&mut self, parent: &Cancel, info: &StreamCbInfo) -> Cancel;
    /// `mp_cancel_set_parent(slave, parent)`.
    fn mp_cancel_set_parent(&mut self, slave: &Cancel, parent: &Cancel);
    /// `mp_cancel_get_fd(c)`.
    fn mp_cancel_get_fd(&mut self, c: &Cancel) -> i32;
    /// `mp_cancel_wait(c, timeout)`, with the timeout in milliseconds where
    /// the C has a `double` of seconds.
    fn mp_cancel_wait(&mut self, c: &Cancel, timeout_ms: i32) -> bool;

    /// `global->log`.
    fn global_log(&mut self, g: &MpvGlobal) -> MpLog;
    /// `mp_get_config_group(.., global, &stream_conf)`.
    fn get_stream_opts(&mut self, g: &MpvGlobal) -> StreamOpts;
    /// `access_references` of `mp_get_config_group(.., global, &demux_conf)`.
    fn get_access_references(&mut self, g: &MpvGlobal) -> bool;
    /// `meta_cp` of `mp_get_config_group(.., global, &demux_conf)`.
    fn get_meta_cp(&mut self, g: &MpvGlobal) -> Vec<u8>;
    /// `mp_get_config_group(.., global, &mp_network_conf)`.
    fn get_network_opts(&mut self, g: &MpvGlobal) -> MpNetworkOpts;
    /// `avopts` of `mp_get_config_group(.., global, &stream_lavf_conf)`,
    /// without the NULL at its end.
    fn get_stream_lavf_avopts(&mut self, g: &MpvGlobal) -> Vec<Vec<u8>>;
    /// `mp_get_user_path(talloc_ctx, global, path)` on a `path` that is not
    /// NULL.
    fn mp_get_user_path(&mut self, g: &MpvGlobal, path: &[u8]) -> Vec<u8>;
    /// `mp_streamcb_lookup(global, protocol, &user_data, &open_fn)`: the
    /// open function and its user data, `None` where the C returns false.
    fn mp_streamcb_lookup(&mut self, g: &MpvGlobal, protocol: &[u8]) -> Option<OpenRo>;

    /// `open_fn(user_data, uri, &info)` on a zeroed `info`: the result and
    /// `info`.
    fn open_ro_fn(&mut self, open: &OpenRo, uri: &[u8]) -> (i32, StreamCbInfo);
    /// `info.read_fn(info.cookie, buf, nbytes)`, where `buf` is the
    /// `nbytes` bytes the callback may write.
    fn read_fn(&mut self, info: &StreamCbInfo, buf: &mut [u8]) -> i64;
    /// `info.seek_fn(info.cookie, offset)`.
    fn seek_fn(&mut self, info: &StreamCbInfo, offset: i64) -> i64;
    /// `info.size_fn(info.cookie)`.
    fn size_fn(&mut self, info: &StreamCbInfo) -> i64;
    /// `info.close_fn(info.cookie)`.
    fn close_fn(&mut self, info: &StreamCbInfo);

    /// `open(path, flags, mode)` on the C string `path`: the descriptor or
    /// -1, and `errno` after a failed call.
    fn open(&mut self, path: &[u8], flags: i32, mode: u32) -> (i32, i32);
    /// `read(fd, buffer, len)`, with the result as the `int` the C stores it
    /// in. `buffer` has room for `len` bytes.
    fn read(&mut self, fd: i32, buffer: &mut [u8], len: i32) -> i32;
    /// `write(fd, buffer, len)`, with the result as an `int`.
    fn write(&mut self, fd: i32, buffer: &[u8], len: i32) -> i32;
    /// `lseek(fd, offset, SEEK_SET)`.
    fn lseek_set(&mut self, fd: i32, offset: i64) -> i64;
    /// `lseek(fd, 0, SEEK_END)`.
    fn lseek_end(&mut self, fd: i32) -> i64;
    /// `close(fd)`, whose result the C ignores.
    fn close(&mut self, fd: i32);
    /// `fstat(fd, &st)`: whether it returned 0, `st.st_mode` and
    /// `st.st_size`.
    fn fstat(&mut self, fd: i32) -> (bool, u32, i64);
    /// `fcntl(fd, F_GETFD)`.
    fn fcntl_getfd(&mut self, fd: i32) -> i32;
    /// `fcntl(fd, F_GETFL)`.
    fn fcntl_getfl(&mut self, fd: i32) -> i32;
    /// `fcntl(fd, F_SETFL, val)`, whose result the C ignores.
    fn fcntl_setfl(&mut self, fd: i32, val: i32);
    /// The `poll` of `fill_buffer` in `stream_file.c`: waits until `fd` or,
    /// if it is not negative, `c` is readable, and returns whether `c` is.
    fn poll_in(&mut self, fd: i32, c: i32) -> bool;
    /// `fstatfs(fd, &fs)`: whether it returned 0, and `fs.f_type`.
    fn fstatfs_type(&mut self, fd: i32) -> (bool, i64);
    /// `getenv(name)`.
    fn getenv(&mut self, name: &[u8]) -> Option<Vec<u8>>;
    /// `mp_strerror(errnum)`.
    fn mp_strerror(&mut self, errnum: i32) -> Vec<u8>;

    /// `mp_get_lavf_protocols()`, without the NULL at the end of the list.
    fn mp_get_lavf_protocols(&mut self) -> Vec<Vec<u8>>;
    /// `mp_get_lavf_demuxers()`, without the NULL at the end of the list.
    fn mp_get_lavf_demuxers(&mut self) -> Vec<Vec<u8>>;
    /// `avio_open2(&s, url, flags, &cb, &dict)` with a `cb` that calls
    /// `mp_cancel_test(cancel)`, as `interrupt_cb` of `stream_lavf.c` does:
    /// the result and `s`.
    fn avio_open2(
        &mut self,
        url: &[u8],
        flags: i32,
        cancel: &Cancel,
        dict: &mut AvDictionary,
    ) -> (i32, Option<AvioContext>);
    /// `avio_read_partial(s, buf, size)`. `buf` has room for `size` bytes.
    fn avio_read_partial(&mut self, s: &AvioContext, buf: &mut [u8], size: i32) -> i32;
    /// `avio_write(s, buf, size)`.
    fn avio_write(&mut self, s: &AvioContext, buf: &[u8], size: i32);
    /// `avio_flush(s)`.
    fn avio_flush(&mut self, s: &AvioContext);
    /// `s->error`.
    fn avio_error(&mut self, s: &AvioContext) -> i32;
    /// `avio_seek(s, offset, whence)`.
    fn avio_seek(&mut self, s: &AvioContext, offset: i64, whence: i32) -> i64;
    /// `avio_size(s)`.
    fn avio_size(&mut self, s: &AvioContext) -> i64;
    /// `avio_close(s)`.
    fn avio_close(&mut self, s: AvioContext) -> i32;
    /// `avio_seek_time(s, stream_index, timestamp, flags)`.
    fn avio_seek_time(
        &mut self,
        s: &AvioContext,
        stream_index: i32,
        timestamp: i64,
        flags: i32,
    ) -> i64;
    /// `s->av_class != NULL`.
    fn avio_has_av_class(&mut self, s: &AvioContext) -> bool;
    /// `av_opt_get(s, name, AV_OPT_SEARCH_CHILDREN, &out)` and
    /// `av_free(out)`: the string, or `None` where the result is negative.
    fn av_opt_get(&mut self, s: &AvioContext, name: &[u8]) -> Option<Vec<u8>>;
    /// `av_opt_set(s, name, val, AV_OPT_SEARCH_CHILDREN)`.
    fn av_opt_set(&mut self, s: &AvioContext, name: &[u8], val: &[u8]) -> i32;
    /// `s->seekable`.
    fn avio_seekable(&mut self, s: &AvioContext) -> i32;
    /// `s->read_seek != NULL`.
    fn avio_has_read_seek(&mut self, s: &AvioContext) -> bool;
    /// What `control` of `stream_lavf.c` computes as `proto` for
    /// `STREAM_CTRL_HAS_AVSEEK`: the name of the protocol implementation,
    /// `None` for NULL.
    fn avio_protocol_name(&mut self, s: &AvioContext) -> Option<Vec<u8>>;

    /// `x > 0` on the `double` with the bits `bits`.
    fn double_gt_zero(&mut self, bits: u64) -> bool;
    /// `(long long)(x * 1e6)` on the `double` with the bits `bits`.
    fn double_micros(&mut self, bits: u64) -> i64;

    /// `talloc_free(s)` of a stream: frees what the stream owns (its
    /// `priv`, the `mp_cancel` a backend made, the streams it wraps).
    fn talloc_free(&mut self, s: Stream);
}
