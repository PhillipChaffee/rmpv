//! libavformat as the port's stand-in for it: [`install`] makes the
//! library `libmpv.a` is linked with what `rmpv_stream::avio` calls, so
//! that both sides of a test use the same one.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::Arc;

use rmpv_misc_difftest::ffi::{Shared, borrow};
use rmpv_misc_difftest::input::cstring;
use rmpv_misc_difftest::{c, copy_cstr};
use rmpv_stream::av_common::{AvDictionary, AvDictionaryEntry};
use rmpv_stream::real::avlib::{self, AvFormat, Avio, InterruptCb};

/// The C's `get_safe_protocols`.
#[must_use]
pub fn c_get_safe_protocols() -> Vec<Vec<u8>> {
    take_list(c!(dt_get_safe_protocols()))
}

/// The C's `get_unsafe_protocols`.
#[must_use]
pub fn c_get_unsafe_protocols() -> Vec<Vec<u8>> {
    take_list(c!(dt_get_unsafe_protocols()))
}

/// The C's `normalize_url`.
#[must_use]
pub fn c_normalize_url(filename: &[u8]) -> Vec<u8> {
    let c_filename = cstring(filename);
    let p = c!(dt_normalize_url(c_filename.as_ptr().cast()));
    let out = copy_cstr(p);
    c!(free(p.cast()));
    out
}

/// The C's `mp_setup_av_network_options` on a dictionary that holds
/// `before`: the entries after the call. `global` and `log` are the C's.
#[must_use]
#[expect(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "test helper, always passed a pointer the C side of the test made"
)]
pub fn c_setup_av_network_options(
    before: &[(Vec<u8>, Vec<u8>)],
    target_fmt: Option<&[u8]>,
    global: *mut c_void,
    log: *mut c_void,
) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut dict = to_av_dict(before);
    let c_fmt = target_fmt.map(cstring);
    c!(dt_setup_av_network_options(
        &raw mut dict,
        c_fmt
            .as_ref()
            .map_or(std::ptr::null(), |f| f.as_ptr().cast()),
        global,
        log
    ));
    let out = dict_entries(dict);
    c!(dt_av_dict_free(dict));
    out
}

/// The C's `mp_avdict_print_unset` on a dictionary that holds `pairs`.
#[expect(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "test helper, always passed a pointer the C side of the test made"
)]
pub fn c_avdict_print_unset(log: *mut c_void, msgl: c_int, pairs: &[(Vec<u8>, Vec<u8>)]) {
    let dict = to_av_dict(pairs);
    c!(mp_avdict_print_unset(log, msgl, dict));
    c!(dt_av_dict_free(dict));
}

/// The C's `stream_control` with the argument `cmd` takes of
/// `STREAM_CTRL_AVSEEK`, `STREAM_CTRL_HAS_AVSEEK` and
/// `STREAM_CTRL_GET_METADATA`: the result, and the tags of the last.
#[must_use]
#[expect(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "test helper, always passed a pointer the C side of the test made"
)]
pub fn c_lavf_control(
    s: *mut c_void,
    cmd: c_int,
    stream_index: c_int,
    timestamp: i64,
    flags: c_int,
) -> (c_int, Option<crate::network::Tags>) {
    let mut tags: *mut c_void = null_mut();
    let ret = c!(dt_lavf_control(
        s,
        cmd,
        stream_index,
        timestamp,
        flags,
        &raw mut tags
    ));
    (ret, crate::network::take_tags(tags))
}

/// Copies and frees a list `dt_join` of the shim made.
fn take_list(block: *mut c_char) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut at = block;
    loop {
        let s = copy_cstr(at);
        if s.is_empty() {
            break;
        }
        // Past the string just read and its NUL is the next one, or the empty
        // string that ends the list.
        at = at.wrapping_add(s.len() + 1);
        out.push(s);
    }
    c!(free(block.cast()));
    out
}

/// The entries of an `AVDictionary` of libavutil, in its order.
#[must_use]
#[expect(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "test helper, always passed a pointer the C side of the test made"
)]
pub fn dict_entries(dict: *const c_void) -> Vec<(Vec<u8>, Vec<u8>)> {
    (0..c!(dt_av_dict_count(dict)))
        .map(|n| {
            (
                copy_cstr(c!(dt_av_dict_entry(dict, n, 0))),
                copy_cstr(c!(dt_av_dict_entry(dict, n, 1))),
            )
        })
        .collect()
}

/// What libavutil's `av_dict_set(.., 0)` makes of `pairs`, set in order.
#[must_use]
pub fn dict_of(pairs: &[(Vec<u8>, Vec<u8>)]) -> Vec<(Vec<u8>, Vec<u8>)> {
    let dict = to_av_dict(pairs);
    let out = dict_entries(dict);
    c!(dt_av_dict_free(dict));
    out
}

fn to_av_dict(pairs: &[(Vec<u8>, Vec<u8>)]) -> *mut c_void {
    let strings: Vec<Vec<u8>> = pairs
        .iter()
        .flat_map(|(k, v)| [cstring(k), cstring(v)])
        .collect();
    let pointers: Vec<*const c_char> = strings.iter().map(|s| s.as_ptr().cast()).collect();
    c!(dt_av_dict(pointers.as_ptr(), pairs.len() as c_int))
}

extern "C" fn interrupt(opaque: *mut c_void) -> c_int {
    // `Library::open2` passes a pointer to the callback it boxed, and the
    // context that calls this owns the box until it is closed.
    let cb = borrow::<InterruptCb>(opaque);
    c_int::from(cb())
}

/// An `AVIOContext` of libavformat and the callback it interrupts with.
struct Context {
    /// libavformat does not tie a context to the thread that opened it, and
    /// the port uses one from one thread at a time.
    avio: Shared,
    _int_cb: Box<InterruptCb>,
}

impl Avio for Context {
    fn read_partial(&mut self, buf: &mut [u8]) -> i32 {
        c!(dt_avio_read_partial(
            self.avio.get(),
            buf.as_mut_ptr(),
            buf.len() as c_int
        ))
    }

    fn write(&mut self, buf: &[u8]) {
        c!(dt_avio_write(
            self.avio.get(),
            buf.as_ptr(),
            buf.len() as c_int
        ));
    }

    fn flush(&mut self) {
        c!(dt_avio_flush(self.avio.get()));
    }

    fn error(&self) -> i32 {
        c!(dt_avio_error(self.avio.get()))
    }

    fn seek(&mut self, offset: i64, whence: i32) -> i64 {
        c!(dt_avio_seek(self.avio.get(), offset, whence))
    }

    fn size(&mut self) -> i64 {
        c!(dt_avio_size(self.avio.get()))
    }

    fn close(self: Box<Self>) -> i32 {
        c!(dt_avio_close(self.avio.get()))
    }

    fn seek_time(&mut self, stream_index: i32, timestamp: i64, flags: i32) -> i64 {
        c!(dt_avio_seek_time(
            self.avio.get(),
            stream_index,
            timestamp,
            flags
        ))
    }

    fn has_av_class(&self) -> bool {
        c!(dt_avio_has_av_class(self.avio.get())) != 0
    }

    fn opt_get(&mut self, name: &[u8]) -> (i32, Vec<u8>) {
        let name = cstring(name);
        let mut out: *mut c_char = null_mut();
        let r = c!(dt_av_opt_get(
            self.avio.get(),
            name.as_ptr().cast(),
            &raw mut out
        ));
        if out.is_null() {
            return (r, Vec::new());
        }
        let val = copy_cstr(out);
        c!(free(out.cast()));
        (r, val)
    }

    fn opt_set(&mut self, name: &[u8], val: &[u8]) -> i32 {
        let (name, val) = (cstring(name), cstring(val));
        c!(dt_av_opt_set(
            self.avio.get(),
            name.as_ptr().cast(),
            val.as_ptr().cast()
        ))
    }

    fn seekable(&self) -> i32 {
        c!(dt_avio_seekable(self.avio.get()))
    }

    fn has_read_seek(&self) -> bool {
        c!(dt_avio_has_read_seek(self.avio.get())) != 0
    }

    fn protocol_name(&mut self) -> Option<Vec<u8>> {
        let name = c!(dt_avio_protocol_name(self.avio.get()));
        (!name.is_null()).then(|| copy_cstr(name))
    }
}

/// The libavformat the test binary is linked with.
#[derive(Debug)]
struct Library;

impl AvFormat for Library {
    fn protocols(&self) -> Vec<Vec<u8>> {
        take_list(c!(dt_av_protocols()))
    }

    fn demuxers(&self) -> Vec<Vec<u8>> {
        take_list(c!(dt_av_demuxers()))
    }

    fn open2(
        &self,
        url: &[u8],
        flags: i32,
        int_cb: InterruptCb,
        dict: &mut AvDictionary,
    ) -> Result<Box<dyn Avio>, i32> {
        let pairs: Vec<(Vec<u8>, Vec<u8>)> = dict
            .elems
            .iter()
            .map(|e| (e.key.clone(), e.value.clone()))
            .collect();
        let mut av_dict = to_av_dict(&pairs);
        let url = cstring(url);
        let mut int_cb = Box::new(int_cb);
        let mut avio: *mut c_void = null_mut();
        let r = c!(dt_avio_open2(
            &raw mut avio,
            url.as_ptr().cast(),
            flags,
            interrupt,
            (&raw mut *int_cb).cast(),
            &raw mut av_dict
        ));
        dict.elems = dict_entries(av_dict)
            .into_iter()
            .map(|(key, value)| AvDictionaryEntry { key, value })
            .collect();
        c!(dt_av_dict_free(av_dict));
        if r < 0 {
            return Err(r);
        }
        Ok(Box::new(Context {
            avio: Shared(avio),
            _int_cb: int_cb,
        }))
    }
}

/// Makes libavformat the library of the port, for the whole process.
pub fn install() {
    avlib::install(Some(Arc::new(Library)));
}
