//! The C side of `stream/cookies.c`.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::{null, null_mut};

use rmpv_misc_difftest::ffi::{Bstr, ta_free};
use rmpv_misc_difftest::input::cstring;
use rmpv_misc_difftest::{copy_cstr, copy_out};

use crate::network::Env;

unsafe extern "C" {
    // shim/static_cookies.c
    fn dt_col_dup(src: *const c_char) -> *mut c_char;
    fn dt_parse_line(data: *mut c_char, ptr: *mut usize, cols: *mut usize) -> c_int;
    fn dt_load_cookies_from(
        global: *mut c_void,
        log: *mut c_void,
        filename: *const c_char,
        count: *mut c_int,
    ) -> Bstr;

    // stream/cookies.c
    #[link_name = "cookies_lavf"]
    fn c_cookies_lavf(
        talloc_ctx: *mut c_void,
        global: *mut c_void,
        log: *mut c_void,
        file: *const c_char,
    ) -> *mut c_char;
}

/// `col_dup` on the C string `src`.
#[must_use]
pub fn col_dup(src: &[u8]) -> Vec<u8> {
    let src = cstring(src);
    let r = lc!(dt_col_dup(src.as_ptr().cast()));
    let out = copy_cstr(r);
    lc!(ta_free(r.cast()));
    out
}

/// `parse_line` on the C string `data`, with `*ptr` and `cols` as offsets
/// into it: the result, the new `*ptr` and the new `cols`.
#[must_use]
pub fn parse_line(data: &[u8], ptr: usize, cols: [usize; 7]) -> (i32, usize, [usize; 7]) {
    let mut data = cstring(data);
    let mut ptr = ptr;
    let mut cols = cols;
    let r = lc!(dt_parse_line(
        data.as_mut_ptr().cast(),
        &raw mut ptr,
        cols.as_mut_ptr()
    ));
    (r, ptr, cols)
}

/// One `cookie_list_t`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cookie {
    /// `name`.
    pub name: Vec<u8>,
    /// `value`.
    pub value: Vec<u8>,
    /// `domain`.
    pub domain: Vec<u8>,
    /// `path`.
    pub path: Vec<u8>,
    /// `secure`.
    pub secure: i32,
}

/// The C string at the front of `wire`, which is then moved past its NUL.
fn take_string(wire: &mut &[u8]) -> Vec<u8> {
    let len = wire.iter().position(|&b| b == 0).expect("a NUL");
    let s = wire[..len].to_vec();
    *wire = &wire[len + 1..];
    s
}

/// `load_cookies_from` on the C string `filename`: the list from its head.
///
/// # Panics
///
/// If the shim's output is not what `shim/static_cookies.c` describes.
#[must_use]
pub fn load_cookies_from(env: &Env, filename: &[u8]) -> Vec<Cookie> {
    let filename = cstring(filename);
    let mut count = 0;
    let r = lc!(dt_load_cookies_from(
        env.global(),
        env.log(),
        filename.as_ptr().cast(),
        &raw mut count
    ));
    let bytes = copy_out(r.start, r.len);
    lc!(ta_free(r.start.cast()));
    let mut wire = bytes.as_slice();
    let list = (0..count)
        .map(|_| {
            let cookie = Cookie {
                name: take_string(&mut wire),
                value: take_string(&mut wire),
                domain: take_string(&mut wire),
                path: take_string(&mut wire),
                secure: i32::from(wire[0]),
            };
            wire = &wire[1..];
            cookie
        })
        .collect();
    assert!(wire.is_empty());
    list
}

/// `cookies_lavf` on the C string `file`, or on NULL.
#[must_use]
pub fn cookies_lavf(env: &Env, file: Option<&[u8]>) -> Vec<u8> {
    let file = file.map(cstring);
    let r = lc!(c_cookies_lavf(
        null_mut(),
        env.global(),
        env.log(),
        file.as_ref().map_or(null(), |f| f.as_ptr().cast())
    ));
    let out = copy_cstr(r);
    lc!(ta_free(r.cast()));
    out
}
