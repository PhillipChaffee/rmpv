//! What `common/` uses of `stream/` that is plain computation: the file name
//! in a `file://` URL.
//!
//! `rmpv-stream` has the same functions, in `stream` and `stream_file`. This
//! crate cannot depend on that one; see `README.md`, "What stream can take
//! from here".

use rmpv_misc::bstr::{bstrcasecmp0, bstrdup0, bstrto0};
use rmpv_misc::clib::{cstr_at, strlen};
use rmpv_misc::path_utils::mp_split_proto;

/// `hex2dec`: -1 if `c` is not a hexadecimal digit.
#[must_use]
pub fn hex2dec(c: u8) -> i32 {
    if c >= b'0' && c <= b'9' {
        return (c - b'0') as i32;
    }
    if c >= b'A' && c <= b'F' {
        return 10 + (c - b'A') as i32;
    }
    if c >= b'a' && c <= b'f' {
        return 10 + (c - b'a') as i32;
    }
    -1
}

/// `mp_url_unescape_inplace`.
///
/// `url` holds a C string; the result is the C string it holds afterwards,
/// and bytes after its new end are unchanged. The terminator the C copies is written only if the slice has one.
pub fn mp_url_unescape_inplace(url: &mut [u8]) {
    let len = strlen(url) as i32;
    let mut i: i32 = 0;
    let mut o: i32 = 0;
    while i <= len {
        if cstr_at(url, i as usize) != b'%' || i > len - 3 {
            o = url_put(url, o, cstr_at(url, i as usize));
            i += 1;
        } else {
            let msd = hex2dec(cstr_at(url, (i + 1) as usize));
            let lsd = hex2dec(cstr_at(url, (i + 2) as usize));

            if msd >= 0 && lsd >= 0 {
                o = url_put(url, o, (16 * msd + lsd) as u8);
            } else {
                o = url_put(url, o, cstr_at(url, i as usize));
                o = url_put(url, o, cstr_at(url, (i + 1) as usize));
                o = url_put(url, o, cstr_at(url, (i + 2) as usize));
            }
            i += 3;
        }
    }
}

/// `url[o++] = c` of `mp_url_unescape_inplace`. Only the terminator can
/// fall outside the slice, when the slice ends where the C string does.
fn url_put(url: &mut [u8], o: i32, c: u8) -> i32 {
    if (o as usize) < url.len() {
        url[o as usize] = c;
    }
    o + 1
}

/// `mp_file_url_to_filename`: the local file name of a `file://` URL, or
/// `None` for NULL. The talloc parent is dropped.
#[must_use]
pub fn mp_file_url_to_filename(url: &[u8]) -> Option<Vec<u8>> {
    let (proto, url) = mp_split_proto(url, url);
    if bstrcasecmp0(proto, b"file") != 0 {
        return None;
    }
    let mut filename = bstrto0(url);
    mp_url_unescape_inplace(&mut filename);
    Some(bstrdup0(&filename))
}
