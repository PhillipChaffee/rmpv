//! libavformat as the port's stand-in for it: [`install`] makes the
//! library `libmpv.a` is linked with what `rmpv_stream::avio` calls, so
//! that both sides of a test use the same one.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::Arc;

use rmpv_misc_difftest::copy_cstr;
use rmpv_misc_difftest::input::cstring;
use rmpv_stream::av_common::{AvDictionary, AvDictionaryEntry};
use rmpv_stream::avio::{self, AvFormat, Avio, InterruptCb};

unsafe extern "C" {
    fn free(p: *mut c_void);

    // shim/lavf_shim.c
    fn dt_av_protocols() -> *mut c_char;
    fn dt_av_demuxers() -> *mut c_char;
    fn dt_av_dict(kv: *const *const c_char, n: c_int) -> *mut c_void;
    fn dt_av_dict_count(dict: *const c_void) -> c_int;
    fn dt_av_dict_entry(dict: *const c_void, n: c_int, which: c_int) -> *const c_char;
    fn dt_av_dict_free(dict: *mut c_void);
    fn dt_avio_open2(
        avio: *mut *mut c_void,
        url: *const c_char,
        flags: c_int,
        callback: extern "C" fn(*mut c_void) -> c_int,
        opaque: *mut c_void,
        dict: *mut *mut c_void,
    ) -> c_int;
    fn dt_avio_read_partial(avio: *mut c_void, buf: *mut u8, size: c_int) -> c_int;
    fn dt_avio_write(avio: *mut c_void, buf: *const u8, size: c_int);
    fn dt_avio_flush(avio: *mut c_void);
    fn dt_avio_error(avio: *mut c_void) -> c_int;
    fn dt_avio_seek(avio: *mut c_void, offset: i64, whence: c_int) -> i64;
    fn dt_avio_size(avio: *mut c_void) -> i64;
    fn dt_avio_close(avio: *mut c_void) -> c_int;
    fn dt_avio_seek_time(
        avio: *mut c_void,
        stream_index: c_int,
        timestamp: i64,
        flags: c_int,
    ) -> i64;
    fn dt_avio_has_av_class(avio: *mut c_void) -> c_int;
    fn dt_avio_seekable(avio: *mut c_void) -> c_int;
    fn dt_avio_has_read_seek(avio: *mut c_void) -> c_int;
    fn dt_av_opt_get(avio: *mut c_void, name: *const c_char, out: *mut *mut c_char) -> c_int;
    fn dt_av_opt_set(avio: *mut c_void, name: *const c_char, val: *const c_char) -> c_int;
    fn dt_avio_protocol_name(avio: *mut c_void) -> *const c_char;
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
        // SAFETY: the block holds the string just read and its NUL, and at
        // least the NUL of the empty string that ends the list after it.
        at = unsafe { at.add(s.len() + 1) };
        out.push(s);
    }
    lc!(free(block.cast()));
    out
}

/// The entries of an `AVDictionary` of libavutil, in its order.
#[must_use]
pub fn dict_entries(dict: *const c_void) -> Vec<(Vec<u8>, Vec<u8>)> {
    (0..lc!(dt_av_dict_count(dict)))
        .map(|n| {
            (
                copy_cstr(lc!(dt_av_dict_entry(dict, n, 0))),
                copy_cstr(lc!(dt_av_dict_entry(dict, n, 1))),
            )
        })
        .collect()
}

/// What libavutil's `av_dict_set(.., 0)` makes of `pairs`, set in order.
#[must_use]
pub fn dict_of(pairs: &[(Vec<u8>, Vec<u8>)]) -> Vec<(Vec<u8>, Vec<u8>)> {
    let dict = to_av_dict(pairs);
    let out = dict_entries(dict);
    lc!(dt_av_dict_free(dict));
    out
}

fn to_av_dict(pairs: &[(Vec<u8>, Vec<u8>)]) -> *mut c_void {
    let strings: Vec<Vec<u8>> = pairs
        .iter()
        .flat_map(|(k, v)| [cstring(k), cstring(v)])
        .collect();
    let pointers: Vec<*const c_char> = strings.iter().map(|s| s.as_ptr().cast()).collect();
    lc!(dt_av_dict(pointers.as_ptr(), pairs.len() as c_int))
}

extern "C" fn interrupt(opaque: *mut c_void) -> c_int {
    // SAFETY: `Library::open2` passes a pointer to the callback it boxed,
    // and the context that calls this owns the box until it is closed.
    let cb = unsafe { &*opaque.cast::<InterruptCb>() };
    c_int::from(cb())
}

/// An `AVIOContext` of libavformat and the callback it interrupts with.
struct Context {
    avio: *mut c_void,
    _int_cb: Box<InterruptCb>,
}

// SAFETY: libavformat does not tie a context to the thread that opened it;
// the port uses one from one thread at a time.
unsafe impl Send for Context {}

impl Avio for Context {
    fn read_partial(&mut self, buf: &mut [u8]) -> i32 {
        lc!(dt_avio_read_partial(
            self.avio,
            buf.as_mut_ptr(),
            buf.len() as c_int
        ))
    }

    fn write(&mut self, buf: &[u8]) {
        lc!(dt_avio_write(self.avio, buf.as_ptr(), buf.len() as c_int));
    }

    fn flush(&mut self) {
        lc!(dt_avio_flush(self.avio));
    }

    fn error(&self) -> i32 {
        lc!(dt_avio_error(self.avio))
    }

    fn seek(&mut self, offset: i64, whence: i32) -> i64 {
        lc!(dt_avio_seek(self.avio, offset, whence))
    }

    fn size(&mut self) -> i64 {
        lc!(dt_avio_size(self.avio))
    }

    fn close(self: Box<Self>) -> i32 {
        lc!(dt_avio_close(self.avio))
    }

    fn seek_time(&mut self, stream_index: i32, timestamp: i64, flags: i32) -> i64 {
        lc!(dt_avio_seek_time(self.avio, stream_index, timestamp, flags))
    }

    fn has_av_class(&self) -> bool {
        lc!(dt_avio_has_av_class(self.avio)) != 0
    }

    fn opt_get(&mut self, name: &[u8]) -> (i32, Vec<u8>) {
        let name = cstring(name);
        let mut out: *mut c_char = null_mut();
        let r = lc!(dt_av_opt_get(self.avio, name.as_ptr().cast(), &raw mut out));
        if out.is_null() {
            return (r, Vec::new());
        }
        let val = copy_cstr(out);
        lc!(free(out.cast()));
        (r, val)
    }

    fn opt_set(&mut self, name: &[u8], val: &[u8]) -> i32 {
        let (name, val) = (cstring(name), cstring(val));
        lc!(dt_av_opt_set(
            self.avio,
            name.as_ptr().cast(),
            val.as_ptr().cast()
        ))
    }

    fn seekable(&self) -> i32 {
        lc!(dt_avio_seekable(self.avio))
    }

    fn has_read_seek(&self) -> bool {
        lc!(dt_avio_has_read_seek(self.avio)) != 0
    }

    fn protocol_name(&mut self) -> Option<Vec<u8>> {
        let name = lc!(dt_avio_protocol_name(self.avio));
        (!name.is_null()).then(|| copy_cstr(name))
    }
}

/// The libavformat the test binary is linked with.
#[derive(Debug)]
struct Library;

impl AvFormat for Library {
    fn protocols(&self) -> Vec<Vec<u8>> {
        take_list(lc!(dt_av_protocols()))
    }

    fn demuxers(&self) -> Vec<Vec<u8>> {
        take_list(lc!(dt_av_demuxers()))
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
        let r = lc!(dt_avio_open2(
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
        lc!(dt_av_dict_free(av_dict));
        if r < 0 {
            return Err(r);
        }
        Ok(Box::new(Context {
            avio,
            _int_cb: int_cb,
        }))
    }
}

/// Makes libavformat the library of the port, for the whole process.
pub fn install() {
    avio::install(Some(Arc::new(Library)));
}
