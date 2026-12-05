//! Port of `stream/cookies.c`: reads Netscape and Mozilla `cookies.txt`
//! files.
//!
//! The C keeps the cookies in a linked list that it builds by prepending.
//! The port keeps them in a `Vec` in file order, so the head of the C list
//! is the last element. The C logs the file name and a failed read; the port
//! does not log, and takes no `mp_log`. It takes no `mpv_global` either: the
//! C only hands it to `stream_read_file2`.

use rmpv_misc::clib::{cstr, cstr_at, strndup};
use rmpv_misc::cprintf::{CArg, vsnprintf};

/// `cookie_list_t` without its `next` pointer.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq, Default))]
pub struct CookieListType {
    /// `name`: column 5 of the line.
    pub name: Vec<u8>,
    /// `value`: column 6.
    pub value: Vec<u8>,
    /// `domain`: column 0.
    pub domain: Vec<u8>,
    /// `path`: column 2.
    pub path: Vec<u8>,
    /// `secure`: 1 if column 3 starts with `t` or `T`, else 0.
    pub secure: i32,
}

/// The largest cookie file `load_cookies_from` reads, in bytes.
const MAX_FILE_SIZE: usize = 1_000_000;

/// Whether the `char` `c` is greater than 31. `char` is signed in the pinned
/// build, so a byte from 0x80 up is negative and is not.
fn above_31(c: u8) -> bool {
    c as i8 > 31
}

/// `col_dup`: a copy of the C string `src` up to its first byte that is not
/// above 31 as a signed `char`.
#[must_use]
pub fn col_dup(src: &[u8]) -> Vec<u8> {
    let mut length = 0;
    while above_31(cstr_at(src, length)) {
        length += 1;
    }
    strndup(src, length)
}

/// The inner loop of `parse_line`: the position of the first byte at or
/// after `ptr` that is not above 31.
fn skip_column(data: &[u8], ptr: usize) -> usize {
    let mut ptr = ptr;
    while above_31(cstr_at(data, ptr)) {
        ptr += 1;
    }
    ptr
}

/// `parse_line`: finds the start of the seven columns of the line at `ptr`.
///
/// `data` is the C string that `*ptr` and the entries of `cols` point into;
/// the port has them as offsets into it. Returns the C result (1 for a line
/// with seven columns), the new `*ptr`, and `cols`, of which the C leaves
/// the entries after a failure as they were.
#[must_use]
pub fn parse_line(data: &[u8], ptr: usize, cols: [usize; 7]) -> (i32, usize, [usize; 7]) {
    let mut ptr = ptr;
    let mut cols = cols;
    cols[0] = ptr;

    let mut col = 1;
    while col < 7 {
        ptr = skip_column(data, ptr);
        if cstr_at(data, ptr) == 0 {
            return (0, ptr, cols);
        }
        ptr += 1;
        if cstr_at(data, ptr - 1) != 9 {
            return (0, ptr, cols);
        }
        cols[col] = ptr;
        col += 1;
    }

    (1, ptr, cols)
}

/// The body of `load_cookies_from` after the file is read: the cookies in
/// the C string `data`, in file order.
#[must_use]
pub fn load_cookies_from_data(data: &[u8]) -> Vec<CookieListType> {
    let mut ptr = 0;
    let mut list = Vec::new();
    while cstr_at(data, ptr) != 0 {
        let (ok, next, cols) = parse_line(data, ptr, [0; 7]);
        ptr = next;
        if ok != 0 {
            let flag = cstr_at(data, cols[3]);
            list.push(CookieListType {
                name: col_dup(&data[cols[5]..]),
                value: col_dup(&data[cols[6]..]),
                domain: col_dup(&data[cols[0]..]),
                path: col_dup(&data[cols[2]..]),
                secure: i32::from(flag == b't' || flag == b'T'),
            });
        }
    }
    list
}

/// Stand-in for `stream_read_file2(filename, ctx, flags, global, 1000000)`
/// on the path of a local file: its bytes, or `None` if it cannot be read,
/// is a directory, or is larger than `MAX_FILE_SIZE`.
///
/// The C opens `filename` through the stream layer, which also takes URLs.
/// Aeneas is told to keep this function opaque.
fn read_cookie_file(filename: &[u8]) -> Option<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt as _;
    let path = std::ffi::OsStr::from_bytes(filename);
    if std::fs::metadata(path).ok()?.is_dir() {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    if data.len() > MAX_FILE_SIZE {
        return None;
    }
    Some(data)
}

/// `load_cookies_from`: the cookies in the file `filename`, a C string, in
/// file order. Empty where the C returns NULL.
#[must_use]
pub fn load_cookies_from(filename: &[u8]) -> Vec<CookieListType> {
    match read_cookie_file(cstr(filename)) {
        Some(data) => load_cookies_from_data(&data),
        None => Vec::new(),
    }
}

static SECURE: [u8; 6] = *b"secure";
static NOT_SECURE: [u8; 0] = [];

/// The loop of `cookies_lavf`: one `Set-Cookie`-like line for each cookie,
/// from the head of the C list, which is the end of `list`.
#[must_use]
pub fn cookies_lavf_list(list: &[CookieListType]) -> Vec<u8> {
    let mut res = Vec::new();
    let mut n = list.len();
    while n > 0 {
        n -= 1;
        let cookie = &list[n];
        let secure: &[u8] = if cookie.secure != 0 {
            &SECURE
        } else {
            &NOT_SECURE
        };
        let line = vsnprintf(
            b"%s=%s; path=%s; domain=%s; %s\n",
            &[
                CArg::Str(Some(&cookie.name)),
                CArg::Str(Some(&cookie.value)),
                CArg::Str(Some(&cookie.path)),
                CArg::Str(Some(&cookie.domain)),
                CArg::Str(Some(secure)),
            ],
        );
        // `talloc_asprintf_append_buffer`. The format cannot fail.
        if let Ok(text) = line {
            res.extend_from_slice(&text);
        }
    }
    res
}

/// `cookies_lavf`: the cookies of `file` as libavformat's `cookies` option
/// expects them. `file` is a C string; empty stands for NULL too, and both
/// give the empty result.
#[must_use]
pub fn cookies_lavf(file: &[u8]) -> Vec<u8> {
    let list = if cstr_at(file, 0) != 0 {
        load_cookies_from(file)
    } else {
        Vec::new()
    };
    cookies_lavf_list(&list)
}
