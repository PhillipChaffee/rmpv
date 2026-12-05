//! The host the program runs: [`RealHost`], which implements
//! [`crate::host::Host`] with the logger, `mp_cancel`, the global, the
//! client callbacks, the system calls and libavformat of the modules
//! below.
//!
//! What Aeneas cannot take lives here: closures, `dyn` objects, values
//! behind a lock, thread-locals and floating point. `translate.sh` excludes
//! the module; the translated port reaches it only through the trait.

pub mod avio;
pub mod avlib;
pub mod cancel;
pub mod cdouble;
pub mod client;
pub mod global;
pub mod msg;
pub mod os;
pub mod table;

use rmpv_misc::cprintf::CArg;

use crate::av_common::AvDictionary;
use crate::avio::AvioContext;
use crate::backend::Priv;
use crate::cancel::Cancel;
use crate::client::{OpenRo, StreamCbInfo};
use crate::global::MpvGlobal;
use crate::host::Host;
use crate::msg::MpLog;
use crate::network::MpNetworkOpts;
use crate::stream_h::{Stream, StreamOpts};

/// The host of the program: each method calls the function of the same
/// name in a module of [`crate::real`].
#[derive(Debug, Default, Clone, Copy)]
pub struct RealHost;

/// Frees what the `priv` of a stream owns, as `talloc_free` frees the
/// children of a stream: the callbacks and the `mp_cancel` of `stream_cb.c`,
/// the `mp_cancel` of `stream_file.c`, an `AVIOContext` that was not
/// closed, and the streams a wrapping backend holds.
fn free_priv(p: Priv) {
    match p {
        Priv::Null | Priv::Bstr(_) => {}
        Priv::Cb(p) => {
            client::info_free(p.info);
            cancel::cancel_free(p.cancel);
        }
        Priv::File(p) => cancel::cancel_free(p.cancel),
        Priv::Lavf(pb) => avio::context_free(pb),
        Priv::Slicing(p) => free_inner(p.inner),
        Priv::AesCtr(p) => free_inner(p.inner),
        Priv::Concat(p) => {
            for s in p.streams {
                free_priv(s.priv_);
            }
        }
    }
}

/// [`free_priv`] of a wrapped stream, if there is one.
fn free_inner(inner: Option<Box<Stream>>) {
    if let Some(inner) = inner {
        free_priv(inner.priv_);
    }
}

impl Host for RealHost {
    fn mp_msg(&mut self, log: &MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
        msg::mp_msg(log, lev, format, args);
    }

    fn mp_log_new(&mut self, parent: &MpLog, name: &[u8]) -> MpLog {
        msg::mp_log_new(parent, name)
    }

    fn mp_msg_set_max_level(&mut self, log: &mut MpLog, lev: i32) {
        msg::mp_msg_set_max_level(log, lev);
    }

    fn mp_null_log(&mut self) -> MpLog {
        msg::mp_null_log()
    }

    fn mp_cancel_test(&mut self, c: &Cancel) -> bool {
        cancel::mp_cancel_test(c)
    }

    fn mp_cancel_new(&mut self) -> Cancel {
        cancel::mp_cancel_new()
    }

    fn mp_cancel_new_child(&mut self, parent: &Cancel, info: &StreamCbInfo) -> Cancel {
        cancel::mp_cancel_new_child(parent, info)
    }

    fn mp_cancel_set_parent(&mut self, slave: &Cancel, parent: &Cancel) {
        cancel::mp_cancel_set_parent(slave, parent);
    }

    fn mp_cancel_get_fd(&mut self, c: &Cancel) -> i32 {
        cancel::mp_cancel_get_fd(c)
    }

    fn mp_cancel_wait(&mut self, c: &Cancel, timeout_ms: i32) -> bool {
        cancel::mp_cancel_wait(c, timeout_ms)
    }

    fn global_log(&mut self, g: &MpvGlobal) -> MpLog {
        global::global_log(g)
    }

    fn get_stream_opts(&mut self, g: &MpvGlobal) -> StreamOpts {
        global::get_stream_opts(g)
    }

    fn get_access_references(&mut self, g: &MpvGlobal) -> bool {
        global::get_access_references(g)
    }

    fn get_meta_cp(&mut self, g: &MpvGlobal) -> Vec<u8> {
        global::get_meta_cp(g)
    }

    fn get_network_opts(&mut self, g: &MpvGlobal) -> MpNetworkOpts {
        global::get_network_opts(g)
    }

    fn get_stream_lavf_avopts(&mut self, g: &MpvGlobal) -> Vec<Vec<u8>> {
        global::get_stream_lavf_avopts(g)
    }

    fn mp_get_user_path(&mut self, g: &MpvGlobal, path: &[u8]) -> Vec<u8> {
        global::mp_get_user_path(g, path)
    }

    fn mp_streamcb_lookup(&mut self, g: &MpvGlobal, protocol: &[u8]) -> Option<OpenRo> {
        global::mp_streamcb_lookup(g, protocol)
    }

    fn open_ro_fn(&mut self, open: &OpenRo, uri: &[u8]) -> (i32, StreamCbInfo) {
        client::open_ro_fn(open, uri)
    }

    fn read_fn(&mut self, info: &StreamCbInfo, buf: &mut [u8]) -> i64 {
        client::read_fn(info, buf)
    }

    fn seek_fn(&mut self, info: &StreamCbInfo, offset: i64) -> i64 {
        client::seek_fn(info, offset)
    }

    fn size_fn(&mut self, info: &StreamCbInfo) -> i64 {
        client::size_fn(info)
    }

    fn close_fn(&mut self, info: &StreamCbInfo) {
        client::close_fn(info);
    }

    fn open(&mut self, path: &[u8], flags: i32, mode: u32) -> (i32, i32) {
        os::open(path, flags, mode)
    }

    fn read(&mut self, fd: i32, buffer: &mut [u8], len: i32) -> i32 {
        os::read(fd, buffer, len)
    }

    fn write(&mut self, fd: i32, buffer: &[u8], len: i32) -> i32 {
        os::write(fd, buffer, len)
    }

    fn lseek_set(&mut self, fd: i32, offset: i64) -> i64 {
        os::lseek_set(fd, offset)
    }

    fn lseek_end(&mut self, fd: i32) -> i64 {
        os::lseek_end(fd)
    }

    fn close(&mut self, fd: i32) {
        os::close(fd);
    }

    fn fstat(&mut self, fd: i32) -> (bool, u32, i64) {
        os::fstat(fd)
    }

    fn fcntl_getfd(&mut self, fd: i32) -> i32 {
        os::fcntl_getfd(fd)
    }

    fn fcntl_getfl(&mut self, fd: i32) -> i32 {
        os::fcntl_getfl(fd)
    }

    fn fcntl_setfl(&mut self, fd: i32, val: i32) {
        os::fcntl_setfl(fd, val);
    }

    fn poll_in(&mut self, fd: i32, c: i32) -> bool {
        os::poll_in(fd, c)
    }

    fn fstatfs_type(&mut self, fd: i32) -> (bool, i64) {
        os::fstatfs_type(fd)
    }

    fn getenv(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        os::getenv(name)
    }

    fn mp_strerror(&mut self, errnum: i32) -> Vec<u8> {
        os::mp_strerror(errnum)
    }

    fn mp_get_lavf_protocols(&mut self) -> Vec<Vec<u8>> {
        avio::mp_get_lavf_protocols()
    }

    fn mp_get_lavf_demuxers(&mut self) -> Vec<Vec<u8>> {
        avio::mp_get_lavf_demuxers()
    }

    fn avio_open2(
        &mut self,
        url: &[u8],
        flags: i32,
        cancel: &Cancel,
        dict: &mut AvDictionary,
    ) -> (i32, Option<AvioContext>) {
        avio::avio_open2(url, flags, cancel, dict)
    }

    fn avio_read_partial(&mut self, s: &AvioContext, buf: &mut [u8], size: i32) -> i32 {
        avio::avio_read_partial(s, buf, size)
    }

    fn avio_write(&mut self, s: &AvioContext, buf: &[u8], size: i32) {
        avio::avio_write(s, buf, size);
    }

    fn avio_flush(&mut self, s: &AvioContext) {
        avio::avio_flush(s);
    }

    fn avio_error(&mut self, s: &AvioContext) -> i32 {
        avio::avio_error(s)
    }

    fn avio_seek(&mut self, s: &AvioContext, offset: i64, whence: i32) -> i64 {
        avio::avio_seek(s, offset, whence)
    }

    fn avio_size(&mut self, s: &AvioContext) -> i64 {
        avio::avio_size(s)
    }

    fn avio_close(&mut self, s: AvioContext) -> i32 {
        avio::avio_close(s)
    }

    fn avio_seek_time(
        &mut self,
        s: &AvioContext,
        stream_index: i32,
        timestamp: i64,
        flags: i32,
    ) -> i64 {
        avio::avio_seek_time(s, stream_index, timestamp, flags)
    }

    fn avio_has_av_class(&mut self, s: &AvioContext) -> bool {
        avio::avio_has_av_class(s)
    }

    fn av_opt_get(&mut self, s: &AvioContext, name: &[u8]) -> Option<Vec<u8>> {
        avio::av_opt_get(s, name)
    }

    fn av_opt_set(&mut self, s: &AvioContext, name: &[u8], val: &[u8]) -> i32 {
        avio::av_opt_set(s, name, val)
    }

    fn avio_seekable(&mut self, s: &AvioContext) -> i32 {
        avio::avio_seekable(s)
    }

    fn avio_has_read_seek(&mut self, s: &AvioContext) -> bool {
        avio::avio_has_read_seek(s)
    }

    fn avio_protocol_name(&mut self, s: &AvioContext) -> Option<Vec<u8>> {
        avio::avio_protocol_name(s)
    }

    fn double_gt_zero(&mut self, bits: u64) -> bool {
        cdouble::double_gt_zero(bits)
    }

    fn double_micros(&mut self, bits: u64) -> i64 {
        cdouble::double_micros(bits)
    }

    fn talloc_free(&mut self, s: Stream) {
        free_priv(s.priv_);
    }
}
