//! Port of mpv's `common/common.c`.
//!
//! `misc/` calls four of its functions, so they are ported in
//! `rmpv_misc::common`, and this module passes them on. That module also has
//! an `mp_append_escaped_string` for the one way `misc/` calls it; the
//! function here is the whole one.

use rmpv_misc::bstr::{bstr_cut, bstr_splice, bstr_xappend, bstr_xappend_asprintf, bstr0};
use rmpv_misc::clib::{cstr_at as at, double_eq};
pub use rmpv_misc::common::{
    mp_append_utf8_bstr, mp_log2, mp_parse_escape, mp_round_next_power_of_2,
};
use rmpv_misc::cprintf::{CArg, PrintfError};
use rmpv_misc::ctype::mp_isalnum;

use crate::avutil::av_gcd;
use crate::cdouble::{
    double_abs, double_add, double_from_i64, double_lrint, double_lt, double_mul, double_sub,
    double_to_i64,
};
use crate::clib::{strnlen, vsnprintf};
use crate::host::Host;

/// `MP_NOPTS_VALUE`, which is `-0x1p+63`.
pub const MP_NOPTS_VALUE: u64 = 0xc3e0_0000_0000_0000;

/// `MP_PTS_OR_DEF(a, def)` of `common.h`.
fn mp_pts_or_def(a: u64, def: u64) -> u64 {
    if double_eq(a, MP_NOPTS_VALUE) { def } else { a }
}

/// `MP_PTS_MIN(a, b)` of `common.h`.
#[must_use]
pub fn mp_pts_min(a: u64, b: u64) -> u64 {
    let (x, y) = (mp_pts_or_def(a, b), mp_pts_or_def(b, a));
    if double_lt(y, x) { y } else { x }
}

/// `MP_PTS_MAX(a, b)` of `common.h`.
#[must_use]
pub fn mp_pts_max(a: u64, b: u64) -> u64 {
    let (x, y) = (mp_pts_or_def(a, b), mp_pts_or_def(b, a));
    if double_lt(y, x) { x } else { y }
}

/// `MP_ADD_PTS(a, b)` of `common.h`.
#[must_use]
pub fn mp_add_pts(a: u64, b: u64) -> u64 {
    if double_eq(a, MP_NOPTS_VALUE) {
        a
    } else {
        double_add(a, b)
    }
}

/// `mpv_version` of `common/version.c`, at the pinned commit. A test compares
/// it with the C.
pub const MPV_VERSION: &[u8] = b"mpv v0.42.0-dev-gd11ffba25";

/// `0x1p63`.
const TWO_POW_63: u64 = 0x43e0_0000_0000_0000;
/// `1000.0`.
const THOUSAND: u64 = 0x408f_4000_0000_0000;

/// `appendf`: the format and its arguments, appended to `res`. The formats
/// of this file fail only on a text longer than `INT_MAX`.
fn appendf(res: &mut Vec<u8>, fmt: &[u8], args: &[CArg<'_>]) {
    let _ = bstr_xappend_asprintf(res, fmt, args);
}

/// The parts of a time that `mp_format_time_fmt` prints.
struct TimeParts<'a> {
    sign: &'a [u8],
    h: i64,
    m: i64,
    tm: i64,
    s: i64,
    itime: i64,
    ms: i32,
    time: u64,
}

/// The `switch` of `mp_format_time_fmt` on the letter `c` after a `%`:
/// whether the letter is one it knows.
fn append_time_part(res: &mut Vec<u8>, c: u8, t: &TimeParts<'_>) -> bool {
    match c {
        b'h' => appendf(res, b"%s%lld", &[CArg::Str(Some(t.sign)), CArg::Long(t.h)]),
        b'H' => appendf(
            res,
            b"%s%02lld",
            &[CArg::Str(Some(t.sign)), CArg::Long(t.h)],
        ),
        b'm' => appendf(res, b"%s%lld", &[CArg::Str(Some(t.sign)), CArg::Long(t.tm)]),
        b'M' => appendf(res, b"%02lld", &[CArg::Long(t.m)]),
        b's' => appendf(
            res,
            b"%s%lld",
            &[CArg::Str(Some(t.sign)), CArg::Long(t.itime)],
        ),
        b'S' => appendf(res, b"%02lld", &[CArg::Long(t.s)]),
        b'T' => appendf(res, b"%03d", &[CArg::Int(t.ms)]),
        b'f' => appendf(res, b"%f", &[CArg::Double(t.time)]),
        b'%' => appendf(res, b"%s", &[CArg::Str(Some(b"%"))]),
        _ => return false,
    }
    true
}

/// `mp_format_time_fmt`. `time` is the bits of the C's `double`; `None`
/// where the C returns NULL, for a letter it does not know.
///
/// mpv is built with `-fno-signed-zeros`, and the compiler makes
/// `time < 0 ? -time : time` into `fabs(time)`. So `%f` prints 0.000000 for
/// -0.0, where the C standard asks for -0.000000. The port does as the
/// build.
#[must_use]
pub fn mp_format_time_fmt(fmt: &[u8], time: u64) -> Option<Vec<u8>> {
    if double_eq(time, MP_NOPTS_VALUE) || !double_lt(double_abs(time), TWO_POW_63) {
        return Some(b"unknown".to_vec());
    }
    let sign: &[u8] = if double_lt(time, 0) { b"-" } else { &[] };
    let time = double_abs(time);
    let mut itime = double_to_i64(time);
    let rest = double_sub(time, double_from_i64(itime));
    let mut ms = double_lrint(double_mul(rest, THOUSAND)) as i32;
    if ms >= 1000 {
        ms -= 1000;
        itime += 1;
    }
    let mut s = itime;
    let tm = s / 60;
    let h = s / 3600;
    s -= h * 3600;
    let m = s / 60;
    s -= m * 60;
    let t = TimeParts {
        sign,
        h,
        m,
        tm,
        s,
        itime,
        ms,
        time,
    };
    let mut res = Vec::new();
    let mut i = 0;
    while at(fmt, i) != 0 {
        if at(fmt, i) == b'%' {
            i += 1;
            if !append_time_part(&mut res, at(fmt, i), &t) {
                return None;
            }
        } else {
            appendf(&mut res, b"%c", &[CArg::Int(at(fmt, i) as i8 as i32)]);
        }
        i += 1;
    }
    Some(res)
}

/// `mp_format_time`. `time` is the bits of the C's `double`.
#[must_use]
pub fn mp_format_time(time: u64, fractions: bool) -> Option<Vec<u8>> {
    if fractions {
        mp_format_time_fmt(b"%H:%M:%S.%T", time)
    } else {
        mp_format_time_fmt(b"%H:%M:%S", time)
    }
}

/// `mp_format_double`. `val` is the bits of the C's `double`.
///
/// # Panics
///
/// Where the text is longer than `INT_MAX`, which a `precision` near it
/// gives: the C then writes through NULL.
#[must_use]
pub fn mp_format_double(
    val: u64,
    precision: i32,
    plus_sign: bool,
    percent_sign: bool,
    trim: bool,
) -> Vec<u8> {
    let mut s = Vec::new();
    let args = [CArg::Int(precision), CArg::Double(val)];
    if plus_sign {
        let _ = bstr_xappend_asprintf(&mut s, b"%+.*f", &args);
    } else {
        let _ = bstr_xappend_asprintf(&mut s, b"%.*f", &args);
    }
    assert!(!s.is_empty());
    let mut len = s.len();
    if trim {
        let mut pos = len - 1;
        while pos != 0 && s[pos] == b'0' {
            len -= 1;
            pos -= 1;
        }
        if s[pos] == b'.' {
            len -= 1;
        }
    }
    let mut str = Vec::new();
    bstr_xappend(&mut str, &s[..len]);
    if percent_sign {
        bstr_xappend(&mut str, b"%");
    }
    str
}

/// `struct mp_rect`.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct MpRect {
    /// `x0`.
    pub x0: i32,
    /// `y0`.
    pub y0: i32,
    /// `x1`.
    pub x1: i32,
    /// `y1`.
    pub y1: i32,
}

/// `MPMIN(a, b)`.
fn min(a: i32, b: i32) -> i32 {
    if a > b { b } else { a }
}

/// `MPMAX(a, b)`.
fn max(a: i32, b: i32) -> i32 {
    if a > b { a } else { b }
}

/// `mp_rect_union`.
pub fn mp_rect_union(rc: &mut MpRect, rc2: &MpRect) {
    rc.x0 = min(rc.x0, rc2.x0);
    rc.y0 = min(rc.y0, rc2.y0);
    rc.x1 = max(rc.x1, rc2.x1);
    rc.y1 = max(rc.y1, rc2.y1);
}

/// `mp_rect_contains`.
#[must_use]
pub fn mp_rect_contains(rc: &MpRect, x: i32, y: i32) -> bool {
    rc.x0 <= x && x < rc.x1 && rc.y0 <= y && y < rc.y1
}

/// `mp_rect_intersection`: returns false if the result is empty.
pub fn mp_rect_intersection(rc: &mut MpRect, rc2: &MpRect) -> bool {
    rc.x0 = max(rc.x0, rc2.x0);
    rc.y0 = max(rc.y0, rc2.y0);
    rc.x1 = min(rc.x1, rc2.x1);
    rc.y1 = min(rc.y1, rc2.y1);

    rc.x1 > rc.x0 && rc.y1 > rc.y0
}

/// `mp_rect_equals`.
#[must_use]
pub fn mp_rect_equals(rc1: &MpRect, rc2: &MpRect) -> bool {
    rc1.x0 == rc2.x0 && rc1.y0 == rc2.y0 && rc1.x1 == rc2.x1 && rc1.y1 == rc2.y1
}

/// `mp_rect_rotate`.
pub fn mp_rect_rotate(rc: &mut MpRect, w: i32, h: i32, rotation: i32) {
    let mut rotation = rotation % 360;

    if rotation >= 180 {
        rotation -= 180;
        *rc = MpRect {
            x0: rc.x1,
            y0: rc.y1,
            x1: rc.x0,
            y1: rc.y0,
        };
    }

    if rotation == 90 {
        *rc = MpRect {
            x0: rc.y1,
            y0: rc.x0,
            x1: rc.y0,
            y1: rc.x1,
        };
    }

    if rc.x1 < rc.x0 {
        rc.x0 = w - rc.x0;
        rc.x1 = w - rc.x1;
    }

    if rc.y1 < rc.y0 {
        rc.y0 = h - rc.y0;
        rc.y1 = h - rc.y1;
    }
}

/// `mp_rect_subtract`: the parts of `rc1` outside `rc2` go to the front of
/// `res`, and their number is returned.
pub fn mp_rect_subtract(rc1: &MpRect, rc2: &MpRect, res: &mut [MpRect; 4]) -> i32 {
    let mut rc = *rc1;
    if !mp_rect_intersection(&mut rc, rc2) {
        return 0;
    }

    let mut cnt = 0;
    if rc1.y0 < rc.y0 {
        res[cnt] = MpRect {
            x0: rc1.x0,
            y0: rc1.y0,
            x1: rc1.x1,
            y1: rc.y0,
        };
        cnt += 1;
    }
    if rc1.x0 < rc.x0 {
        res[cnt] = MpRect {
            x0: rc1.x0,
            y0: rc.y0,
            x1: rc.x0,
            y1: rc.y1,
        };
        cnt += 1;
    }
    if rc1.x1 > rc.x1 {
        res[cnt] = MpRect {
            x0: rc.x1,
            y0: rc.y0,
            x1: rc1.x1,
            y1: rc.y1,
        };
        cnt += 1;
    }
    if rc1.y1 > rc.y1 {
        res[cnt] = MpRect {
            x0: rc1.x0,
            y0: rc.y1,
            x1: rc1.x1,
            y1: rc1.y1,
        };
        cnt += 1;
    }
    cnt as i32
}

/// The condition of the `mp_assert` in `mp_snprintf_cat`.
fn ends_inside(len: usize, size: usize) -> bool {
    size == 0 || len < size
}

/// `mp_snprintf_cat`. `str` has room for `size` bytes and holds a C string.
///
/// # Errors
///
/// As [`vsnprintf`].
///
/// # Panics
///
/// Where `str` has no NUL in its `size` bytes, as the C's `mp_assert`.
pub fn mp_snprintf_cat(
    str: &mut [u8],
    size: usize,
    format: &[u8],
    args: &[CArg<'_>],
) -> Result<i32, PrintfError> {
    let len = strnlen(str, size);
    assert!(ends_inside(len, size));
    vsnprintf(&mut str[len..], size - len, format, args)
}

/// What a C `bstr *dst` holds after `mp_append_escaped_string_noalloc`: the
/// three things its `start` can point to.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub enum BstrDst<'a> {
    /// `start` is NULL.
    Null,
    /// A part of the string that was read.
    View(&'a [u8]),
    /// A buffer of its own.
    Owned(Vec<u8>),
}

/// `mp_append_escaped_string_noalloc`: unescapes `src` up to its first `"`
/// or its end, and appends the text to `dst`.
///
/// `dst` is `None` for a `bstr` whose `start` is NULL. Returns the C's
/// result, `*dst` and `*src`.
///
/// If `dst` is `None` and there is nothing to unescape, the new `dst` is a
/// part of `src`. On a broken escape `src` stays as it was, and `dst` has
/// the text before the escape.
#[must_use]
pub fn mp_append_escaped_string_noalloc(
    dst: Option<Vec<u8>>,
    src: &[u8],
) -> (bool, BstrDst<'_>, &[u8]) {
    let (was_null, mut buf) = match dst {
        Some(v) => (false, v),
        None => (true, Vec::new()),
    };
    let mut t = src;
    let mut cur = 0;
    let mut ok = true;
    let mut done = false;
    // The C returns from inside this loop. Aeneas does not translate a loop
    // that returns a borrowed value, so the loop only finds where to stop.
    while !done {
        if cur >= t.len() || t[cur] == b'"' {
            done = true;
        } else if t[cur] == b'\\' {
            let (good, rest) = append_to_escape(&mut buf, t, cur as i32);
            t = rest;
            cur = 0;
            ok = good;
            done = !good;
        } else {
            cur += 1;
        }
    }
    // Appending nothing leaves a NULL `start` as it is.
    let null = was_null && buf.is_empty();
    if !ok {
        return (false, owned_or_null(null, buf), src);
    }
    let rest = bstr_cut(t, cur as i32);
    let t = bstr_splice(t, 0, cur as i32);
    if null {
        return (true, BstrDst::View(t), rest);
    }
    bstr_xappend(&mut buf, t);
    (true, BstrDst::Owned(buf), rest)
}

/// The case of a backslash at `cur` in the loop of
/// [`mp_append_escaped_string_noalloc`]: appends the text before it and what
/// the escape stands for. Returns whether the escape is good, and the rest.
fn append_to_escape<'a>(buf: &mut Vec<u8>, t: &'a [u8], cur: i32) -> (bool, &'a [u8]) {
    bstr_xappend(buf, bstr_splice(t, 0, cur));
    mp_parse_escape(buf, bstr_cut(t, cur + 1))
}

/// `buf`, or NULL.
fn owned_or_null<'a>(null: bool, buf: Vec<u8>) -> BstrDst<'a> {
    if null {
        BstrDst::Null
    } else {
        BstrDst::Owned(buf)
    }
}

/// `mp_append_escaped_string`: as [`mp_append_escaped_string_noalloc`], with
/// the same result.
///
/// Its comment in mpv promises that `dst` is never a part of `src`, but the
/// C compares `dst->start` with `src->start` after `src` has moved past the
/// text. The two are equal only where the text is empty, so a text without
/// escapes stays a part of `src`. The port returns what the C does.
#[must_use]
pub fn mp_append_escaped_string(dst: Option<Vec<u8>>, src: &[u8]) -> (bool, BstrDst<'_>, &[u8]) {
    let (ok, dst, rest) = mp_append_escaped_string_noalloc(dst, src);
    if !ok {
        return (false, dst, rest);
    }
    let dst = match dst {
        // A copy of an empty text is NULL: bstr_xappend appends nothing.
        BstrDst::View(v) if v.is_empty() => BstrDst::Null,
        other => other,
    };
    (true, dst, rest)
}

/// `mp_strerror_buf`. `buf` has room for `buf_size` bytes.
pub fn mp_strerror_buf<H: Host>(h: &mut H, buf: &mut [u8], buf_size: usize, errnum: i32) {
    // AVERROR(errnum)
    h.av_strerror(-errnum, buf, buf_size);
}

/// `mp_tag_str_buf`. `buf` has room for `buf_size` bytes.
pub fn mp_tag_str_buf(buf: &mut [u8], buf_size: usize, tag: u32) {
    if buf_size < 1 {
        return;
    }
    buf[0] = 0;
    let mut n = 0;
    while n < 4 {
        let val = ((tag >> (n * 8)) & 0xff) as u8;
        let arg = [CArg::Int(val as i32)];
        if mp_isalnum(val) || val == b'_' || val == b' ' {
            let _ = mp_snprintf_cat(buf, buf_size, b"%c", &arg);
        } else {
            let _ = mp_snprintf_cat(buf, buf_size, b"[%d]", &arg);
        }
        n += 1;
    }
}

/// `mp_tprintf_buf`. `buf` has room for `buf_size` bytes. The C drops the
/// result of `vsnprintf` and returns `buf`.
///
/// # Errors
///
/// As [`vsnprintf`].
pub fn mp_tprintf_buf(
    buf: &mut [u8],
    buf_size: usize,
    format: &[u8],
    args: &[CArg<'_>],
) -> Result<(), PrintfError> {
    vsnprintf(buf, buf_size, format, args)?;
    Ok(())
}

/// `mp_dup_str_array`. Both lists come without the NULL at their end, and
/// the empty one is NULL.
#[must_use]
pub fn mp_dup_str_array(s: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut r = Vec::new();
    let mut n = 0;
    while n < s.len() {
        r.push(bstr0(&s[n]).to_vec());
        n += 1;
    }
    r
}

/// `mp_lcm`.
///
/// # Panics
///
/// Where `x` or `y` is 0, as the C's `mp_assert`.
#[must_use]
pub fn mp_lcm(x: i32, y: i32) -> i32 {
    assert!(x != 0 && y != 0);
    (x as i64 * (y as i64 / av_gcd(x as i64, y as i64))) as i32
}

/// `mp_gcd`.
#[must_use]
pub fn mp_gcd(x: i64, y: i64) -> i64 {
    av_gcd(x, y)
}
