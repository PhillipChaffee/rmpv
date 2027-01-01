//! `common/common.c`.

use std::ffi::c_char;
use std::ptr::{null, null_mut};

use rmpv_common::common::{self as port, BstrDst, MP_NOPTS_VALUE, MpRect};
use rmpv_common::real::RealHost;
use rmpv_common_difftest::slots::Slots;
use rmpv_common_difftest::{N, opt_cstr, run, show};
use rmpv_misc::cprintf::{CArg, EOVERFLOW, PrintfError};
use rmpv_misc_difftest::ffi::{self, Bstr};
use rmpv_misc_difftest::input::{self, Rng, cstring};
use rmpv_misc_difftest::{c, c_view, copy_out, r_view, same_view};

use crate::avutil::errnum;
use crate::cdouble::double_bits;

/// A string that the C made with talloc, or `None` for NULL.
fn taken(s: *mut c_char) -> Option<Vec<u8>> {
    let copy = opt_cstr(s);
    c!(ta_free(s.cast()));
    copy
}

/// The bits of a time: whole and half milliseconds, just below a whole
/// second or hour, `MP_NOPTS_VALUE` and its neighbours, or any `double`.
fn time(rng: &mut Rng) -> u64 {
    let seconds = rng.next_u64() >> (1 + rng.below(63));
    let t = match rng.below(8) {
        0 => return double_bits(rng),
        1 => {
            return rng.pick(&[
                MP_NOPTS_VALUE,
                MP_NOPTS_VALUE - 1,
                MP_NOPTS_VALUE ^ 1 << 63,
                0x43df_ffff_ffff_ffff,
                0,
                1 << 63,
                f64::INFINITY.to_bits(),
                f64::NAN.to_bits(),
            ]);
        }
        2 => seconds as f64,
        3 => rng.below(100_000_000) as f64 / 1000.0,
        4 => (2 * rng.below(50_000_000) + 1) as f64 / 2000.0,
        5 => {
            let whole = rng.pick(&[1, 60, 3600, 360_000]) * (1 + rng.below(99));
            whole as f64 - 0.0004
        }
        _ => (seconds as f64) / 1e6,
    };
    let t = if rng.chance(3) { -t } else { t };
    t.to_bits()
        .wrapping_add(rng.below(3) as u64)
        .wrapping_sub(1)
}

#[test]
fn mp_format_time_fmt() {
    run("mp_format_time_fmt", 50, 2 * N, |rng| {
        let t = time(rng);
        let mut fmt = Vec::new();
        for _ in 0..rng.below(8) {
            if rng.chance(4) {
                fmt.extend(input::text(rng, 2));
            } else {
                fmt.push(b'%');
                fmt.push(rng.pick(b"hHmMsSTf%hHmMsSTf%x"));
            }
        }
        let fmt = cstring(&fmt);
        let want = taken(c!(mp_format_time_fmt(
            fmt.as_ptr().cast(),
            f64::from_bits(t)
        )));
        let got = port::mp_format_time_fmt(&fmt, t);
        assert_eq!(want, got, "{} of {t:#x}", show(&fmt));
    });
}

#[test]
fn mp_format_time() {
    run("mp_format_time", 51, N, |rng| {
        let t = time(rng);
        let fractions = rng.chance(2);
        let want = taken(c!(mp_format_time(f64::from_bits(t), fractions)));
        assert_eq!(want, port::mp_format_time(t, fractions), "{t:#x}");
    });
}

#[test]
fn mp_format_double() {
    run("mp_format_double", 52, N, |rng| {
        let val = if rng.chance(3) {
            time(rng)
        } else {
            double_bits(rng)
        };
        let precision = rng.pick(&[0, 0, 1, 2, 3, 6, 17, 40, 400, -1, -7]);
        let [plus, percent, trim] = [(); 3].map(|()| rng.chance(2));
        let want = taken(c!(mp_format_double(
            null_mut(),
            f64::from_bits(val),
            precision,
            plus,
            percent,
            trim
        )));
        let got = port::mp_format_double(val, precision, plus, percent, trim);
        assert_eq!(
            want,
            Some(got),
            "{val:#x} {precision} {plus} {percent} {trim}"
        );
    });
}

/// A rectangle on a small grid, sometimes with corners in any order, and
/// now and then large. The C's sums of two corners stay in an `int`.
fn rect(rng: &mut Rng) -> ffi::MpRect {
    let mut v = [(); 4].map(|()| match rng.below(16) {
        0 => rng.pick(&[-(1 << 29), 1 << 29, 1920, 1080]),
        _ => rng.below(9) as i32 - 2,
    });
    if !rng.chance(4) {
        if v[0] > v[2] {
            v.swap(0, 2);
        }
        if v[1] > v[3] {
            v.swap(1, 3);
        }
    }
    let [x0, y0, x1, y1] = v;
    ffi::MpRect { x0, y0, x1, y1 }
}

const fn to_port(r: ffi::MpRect) -> MpRect {
    let ffi::MpRect { x0, y0, x1, y1 } = r;
    MpRect { x0, y0, x1, y1 }
}

#[test]
fn mp_rect_pairs() {
    run("mp_rect_union", 53, N, |rng| {
        let (mut a, b) = (rect(rng), rect(rng));
        let mut r = to_port(a);
        c!(mp_rect_union(&raw mut a, &raw const b));
        port::mp_rect_union(&mut r, &to_port(b));
        assert_eq!(to_port(a), r);
    });
    run("mp_rect_intersection", 54, N, |rng| {
        let (mut a, b) = (rect(rng), rect(rng));
        let mut r = to_port(a);
        let want = c!(mp_rect_intersection(&raw mut a, &raw const b));
        assert_eq!(want, port::mp_rect_intersection(&mut r, &to_port(b)));
        assert_eq!(to_port(a), r);
    });
    run("mp_rect_equals", 55, N, |rng| {
        let a = rect(rng);
        let mut b = a;
        match rng.below(5) {
            0 => b.x0 += 1,
            1 => b.y0 += 1,
            2 => b.x1 += 1,
            3 => b.y1 += 1,
            _ => {}
        }
        let want = c!(mp_rect_equals(&raw const a, &raw const b));
        assert_eq!(want, port::mp_rect_equals(&to_port(a), &to_port(b)));
    });
    run("mp_rect_subtract", 56, N, |rng| {
        let (a, b) = (rect(rng), rect(rng));
        let mut c_res = [ffi::MpRect {
            x0: 7,
            y0: 7,
            x1: 7,
            y1: 7,
        }; 4];
        let mut r_res = c_res.map(to_port);
        let want = c!(mp_rect_subtract(
            &raw const a,
            &raw const b,
            c_res.as_mut_ptr()
        ));
        let got = port::mp_rect_subtract(&to_port(a), &to_port(b), &mut r_res);
        assert_eq!(want, got, "{a:?} {b:?}");
        assert_eq!(c_res.map(to_port), r_res, "{a:?} {b:?}");
    });
}

#[test]
fn mp_rect_points() {
    run("mp_rect_contains", 57, N, |rng| {
        let mut a = rect(rng);
        let (x, y) = (rng.below(9) as i32 - 2, rng.below(9) as i32 - 2);
        let want = c!(mp_rect_contains(&raw mut a, x, y));
        assert_eq!(want, port::mp_rect_contains(&to_port(a), x, y));
    });
    run("mp_rect_rotate", 58, N, |rng| {
        let mut a = rect(rng);
        let mut r = to_port(a);
        let (w, h) = (rng.below(2000) as i32, rng.below(2000) as i32);
        let rotation = rng.pick(&[0, 90, 180, 270, 360, 450, 540, -90, -180, 45, 181, 269]);
        c!(mp_rect_rotate(&raw mut a, w, h, rotation));
        port::mp_rect_rotate(&mut r, w, h, rotation);
        assert_eq!(to_port(a), r, "{rotation}");
    });
}

/// The `printf` calls that the variadic functions are tested with. The
/// engine behind them has its own tests in `rmpv-misc-difftest`.
fn with_call(rng: &mut Rng, check: impl FnOnce(&[u8], &[CArg<'_>])) {
    let text = input::text(rng, 9);
    let int = CArg::Int(rng.int());
    match rng.below(5) {
        0 => check(b"", &[]),
        1 => check(b"%s", &[CArg::Str(Some(&text))]),
        2 => check(b"%.*s|%d%%", &[CArg::Int(3), CArg::Str(Some(&text)), int]),
        3 => check(
            b"%.3f %s",
            &[CArg::Double(double_bits(rng)), CArg::Str(None)],
        ),
        _ => check(b"[%c%5d]", &[CArg::Int(0), int]),
    }
}

#[test]
fn mp_snprintf_cat() {
    run("mp_snprintf_cat", 59, N, |rng| {
        let mut c_buf = [0xaa_u8; 40];
        let size = rng.below(c_buf.len() + 1);
        if size > 0 {
            let len = rng.below(size);
            c_buf[..len].fill(b'x');
            c_buf[len] = 0;
        }
        let mut r_buf = c_buf;
        with_call(rng, |fmt, args| {
            let slots = Slots::of(args);
            let want = c!(dt_mp_snprintf_cat(
                c_buf.as_mut_ptr().cast(),
                size,
                cstring(fmt).as_ptr().cast(),
                slots.ints.as_ptr(),
                slots.dbls.as_ptr()
            ));
            let got = port::mp_snprintf_cat(&mut r_buf, size, fmt, args);
            assert_eq!(Ok(want), got, "{} in {size}", show(fmt));
        });
        assert_eq!(show(&c_buf), show(&r_buf), "{size}");
    });
}

/// Where `printf` fails, both return that it did, and the port leaves the
/// buffer alone.
#[test]
fn mp_snprintf_cat_fails() {
    let (fmt, args) = (
        b"%*s%s",
        [
            CArg::Int(i32::MAX),
            CArg::Str(Some(b"")),
            CArg::Str(Some(b"x")),
        ],
    );
    let mut c_buf = [0_u8; 8];
    let mut r_buf = *b"ab\0.....";
    let slots = Slots::of(&args);
    let want = c!(dt_mp_snprintf_cat(
        c_buf.as_mut_ptr().cast(),
        c_buf.len(),
        cstring(fmt).as_ptr().cast(),
        slots.ints.as_ptr(),
        slots.dbls.as_ptr()
    ));
    assert_eq!(want, -1);
    let got = port::mp_snprintf_cat(&mut r_buf, 8, fmt, &args);
    assert_eq!(got, Err(PrintfError::Failed(EOVERFLOW)));
    assert_eq!(&r_buf, b"ab\0.....");
}

#[test]
fn mp_tprintf_buf() {
    run("mp_tprintf_buf", 60, N, |rng| {
        let mut c_buf = [0xaa_u8; 24];
        let mut r_buf = c_buf;
        let size = rng.below(c_buf.len() + 1);
        let start = c_buf.as_mut_ptr().cast();
        with_call(rng, |fmt, args| {
            let slots = Slots::of(args);
            let ret = c!(dt_mp_tprintf_buf(
                start,
                size,
                cstring(fmt).as_ptr().cast(),
                slots.ints.as_ptr(),
                slots.dbls.as_ptr()
            ));
            assert_eq!(ret, start);
            let got = port::mp_tprintf_buf(&mut r_buf, size, fmt, args);
            assert_eq!(got, Ok(()));
        });
        assert_eq!(show(&c_buf), show(&r_buf), "{size}");
    });
}

#[test]
fn mp_append_utf8_bstr() {
    run("mp_append_utf8_bstr", 61, N, |rng| {
        // From 2^31 on, the C shifts by more than the width of the number.
        let cp = rng.next_u64() as u32 >> (1 + rng.below(31));
        let mut dst = Bstr::NULL;
        c!(mp_append_utf8_bstr(null_mut(), &raw mut dst, cp));
        let mut got = Vec::new();
        port::mp_append_utf8_bstr(&mut got, cp);
        assert_eq!(copy_out(dst.start, dst.len), got, "{cp:#x}");
        c!(ta_free(dst.start.cast()));
    });
}

/// The text after a backslash, good and broken.
fn escape(rng: &mut Rng) -> Vec<u8> {
    let known: [&[u8]; 30] = [
        b"n",
        b"\"",
        b"\\",
        b"/",
        b"b",
        b"f",
        b"r",
        b"t",
        b"e",
        b"'",
        b"x41",
        b"xff",
        b"x-1",
        b"x0",
        b"xg1",
        b"x00",
        b"u0041",
        b"u00e9",
        b"u20ac",
        b"ud83d\\ude00",
        b"ud83d\\u0041",
        b"ud83d",
        b"udc00",
        b"u-001",
        b"u 0x1",
        b"u+1f6",
        b"u12",
        b"u0000",
        b"q",
        b"",
    ];
    rng.pick(&known).to_vec()
}

#[test]
fn mp_parse_escape() {
    run("mp_parse_escape", 62, N, |rng| {
        let mut s = escape(rng);
        s.extend(input::bytes(rng, 3));
        let mut dst = Bstr::NULL;
        let mut code = Bstr::of(&s);
        let want = c!(dt_mp_parse_escape(null_mut(), &raw mut dst, &raw mut code));
        let mut r_dst = Vec::new();
        let (got, rest) = port::mp_parse_escape(&mut r_dst, &s);
        assert_eq!(want, got, "{}", show(&s));
        assert_eq!(copy_out(dst.start, dst.len), r_dst, "{}", show(&s));
        assert!(
            same_view(c_view(&s, code), r_view(&s, rest)),
            "{}",
            show(&s)
        );
        c!(ta_free(dst.start.cast()));
    });
}

/// The C function and the port behind one of the two escape functions.
type CEscaped = fn(*mut Bstr, *mut Bstr) -> bool;
type PortEscaped = for<'a> fn(Option<Vec<u8>>, &'a [u8]) -> (bool, BstrDst<'a>, &'a [u8]);

/// Compares the result, `*src`, and `*dst` with where it points to: NULL, a
/// part of the input or a buffer of its own.
fn escaped(rng: &mut Rng, c_fn: CEscaped, port_fn: PortEscaped) {
    let mut s = Vec::new();
    for _ in 0..rng.below(5) {
        if rng.chance(3) {
            s.push(b'\\');
            s.extend(escape(rng));
        } else {
            s.extend(input::bytes(rng, 3));
        }
    }
    let before = (!rng.chance(2)).then(|| input::bytes(rng, 3));
    let mut dst = Bstr::NULL;
    if let Some(b) = &before {
        // bstr_xappend allocates nothing for an empty text, and only a
        // buffer makes `start` other than NULL.
        c!(bstr_xappend(null_mut(), &raw mut dst, Bstr::of(b"?")));
        dst.len = 0;
        c!(bstr_xappend(null_mut(), &raw mut dst, Bstr::of(b)));
    }
    let mut src = Bstr::of(&s);
    let want = c_fn(&raw mut dst, &raw mut src);
    let (got, r_dst, rest) = port_fn(before, &s);
    let what = show(&s);
    assert_eq!(want, got, "{what}");
    assert_eq!(c_view(&s, src), r_view(&s, rest), "{what}");
    match r_dst {
        BstrDst::Null => assert!(dst.start.is_null() && dst.len == 0, "{what}"),
        BstrDst::View(v) => assert_eq!(c_view(&s, dst), r_view(&s, v), "{what}"),
        BstrDst::Owned(v) => {
            assert!(
                !s.as_ptr_range().contains(&dst.start.cast_const()),
                "{what}"
            );
            assert!(!dst.start.is_null(), "{what}");
            assert_eq!(copy_out(dst.start, dst.len), v, "{what}");
            c!(ta_free(dst.start.cast()));
        }
    }
}

#[test]
fn mp_append_escaped_string() {
    run("mp_append_escaped_string_noalloc", 63, N, |rng| {
        escaped(
            rng,
            |dst, src| c!(mp_append_escaped_string_noalloc(null_mut(), dst, src)),
            port::mp_append_escaped_string_noalloc,
        );
    });
    run("mp_append_escaped_string", 64, N, |rng| {
        escaped(
            rng,
            |dst, src| c!(mp_append_escaped_string(null_mut(), dst, src)),
            port::mp_append_escaped_string,
        );
    });
}

#[test]
fn mp_strerror_buf() {
    run("mp_strerror_buf", 65, N, |rng| {
        let e = -errnum(rng);
        let size = rng.pick(&[0, 1, 10, 80, 80, 80]);
        let mut c_buf = [0_u8; 80];
        let mut r_buf = [0_u8; 80];
        let start = c_buf.as_mut_ptr().cast();
        assert_eq!(c!(mp_strerror_buf(start, size, e)), start);
        port::mp_strerror_buf(&mut RealHost, &mut r_buf, size, e);
        assert_eq!(show(&c_buf), show(&r_buf), "{e}");
    });
}

#[test]
fn mp_tag_str_buf() {
    run("mp_tag_str_buf", 66, N, |rng| {
        let tag = u32::from_le_bytes([(); 4].map(|()| input::byte(rng)));
        let mut c_buf = [0xaa_u8; 24];
        let mut r_buf = c_buf;
        let size = rng.pick(&[0, 1, 2, 5, 9, 22, 22, 22, 24]);
        let start = c_buf.as_mut_ptr().cast();
        assert_eq!(c!(mp_tag_str_buf(start, size, tag)), start);
        port::mp_tag_str_buf(&mut r_buf, size, tag);
        assert_eq!(show(&c_buf), show(&r_buf), "{tag:#x} in {size}");
    });
}

#[test]
fn mp_dup_str_array() {
    run("mp_dup_str_array", 67, N, |rng| {
        let list: Vec<_> = (0..rng.below(5))
            .map(|_| cstring(&input::text(rng, 5)))
            .collect();
        let mut ends_null: Vec<*const c_char> = list.iter().map(|s| s.as_ptr().cast()).collect();
        ends_null.push(null());
        let c_list = if list.is_empty() && rng.chance(2) {
            null()
        } else {
            ends_null.as_ptr()
        };
        let copy = c!(mp_dup_str_array(null_mut(), c_list));
        let mut want = Vec::new();
        while !copy.is_null()
            && let Some(s) = opt_cstr(*ffi::borrow(copy.wrapping_add(want.len()).cast()))
        {
            want.push(s);
        }
        assert_eq!(want, port::mp_dup_str_array(&list));
        assert_eq!(copy.is_null(), list.is_empty());
        for n in 0..want.len() {
            c!(ta_free(*ffi::borrow(copy.wrapping_add(n).cast())));
        }
        c!(ta_free(copy.cast()));
    });
}

#[test]
fn mp_log2() {
    run("mp_log2, mp_round_next_power_of_2", 68, N, |rng| {
        let v = (rng.next_u64() as u32 >> rng.below(32)).wrapping_sub(rng.below(3) as u32);
        assert_eq!(c!(mp_log2(v)), port::mp_log2(v), "{v:#x}");
        let want = c!(mp_round_next_power_of_2(v));
        assert_eq!(want, port::mp_round_next_power_of_2(v), "{v:#x}");
    });
}

/// An integer with many factors of two and of three.
const fn composite(rng: &mut Rng) -> i64 {
    match rng.below(8) {
        0 => rng.pick(&[i64::MIN, i64::MIN + 1, i64::MAX, -1, 1, 0]),
        1 => rng.next_u64() as i64,
        _ => {
            let odd = 3_i64.pow(rng.below(12) as u32) * (1 + rng.below(40) as i64);
            let v = odd << rng.below(20);
            if rng.chance(4) { -v } else { v }
        }
    }
}

#[test]
fn mp_gcd() {
    run("mp_gcd", 69, N, |rng| {
        let (x, y) = (composite(rng), composite(rng));
        assert_eq!(c!(mp_gcd(x, y)), port::mp_gcd(x, y), "{x} {y}");
    });
    run("mp_lcm", 70, N, |rng| {
        let (x, y) = (composite(rng) as i32, composite(rng) as i32);
        // The C aborts on a 0 and the port panics.
        let (x, y) = (if x == 0 { 1 } else { x }, if y == 0 { -1 } else { y });
        assert_eq!(c!(mp_lcm(x, y)), port::mp_lcm(x, y), "{x} {y}");
    });
}

/// `MP_PTS_MIN`, `MP_PTS_MAX` and `MP_ADD_PTS`.
#[test]
fn mp_pts_macros() {
    run("MP_PTS_MIN, MP_PTS_MAX, MP_ADD_PTS", 121, 10 * N, |rng| {
        let mut pts = || {
            if rng.chance(4) {
                MP_NOPTS_VALUE
            } else {
                double_bits(rng)
            }
        };
        let (a, b) = (pts(), pts());
        let (x, y) = (f64::from_bits(a), f64::from_bits(b));
        assert_eq!(c!(dt_mp_pts_min(x, y)).to_bits(), port::mp_pts_min(a, b));
        assert_eq!(c!(dt_mp_pts_max(x, y)).to_bits(), port::mp_pts_max(a, b));
        // Which of two NaNs the sum takes is the compiler's choice.
        if !(x.is_nan() && y.is_nan()) {
            assert_eq!(c!(dt_mp_add_pts(x, y)).to_bits(), port::mp_add_pts(a, b));
        }
    });
}
