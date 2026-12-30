//! The `printf` conversions `stream/` formats text with: `%s`, `%.*s` and
//! `%lld`, as glibc prints them.
//!
//! `rmpv_misc::cprintf` ports all of glibc's `printf`, and Aeneas keeps it
//! opaque for its floating point. A call of the port whose format has only
//! these conversions builds its text here instead, in code Aeneas
//! translates; the tests compare each with `cprintf::vsnprintf`.

use rmpv_misc::clib::strlen;

/// What `%.*s` prints of the C string `v` with the precision `prec`: the
/// bytes before its first NUL, at most `prec` of them. A negative `prec`
/// is no precision, which is `%s`.
#[must_use]
pub fn conv_s(v: &[u8], prec: i32) -> &[u8] {
    let mut n = strlen(v);
    if prec >= 0 && (prec as usize) < n {
        n = prec as usize;
    }
    &v[..n]
}

/// What `%lld` prints of `v`.
#[must_use]
pub fn conv_lld(v: i64) -> Vec<u8> {
    let mut u = if v < 0 {
        0_u64.wrapping_sub(v as u64)
    } else {
        v as u64
    };
    let mut digits = Vec::new();
    let mut done = false;
    while !done {
        digits.push(b'0' + (u % 10) as u8);
        u /= 10;
        if u == 0 {
            done = true;
        }
    }
    let mut out = Vec::new();
    if v < 0 {
        out.push(b'-');
    }
    let mut n = digits.len();
    while n > 0 {
        n -= 1;
        out.push(digits[n]);
    }
    out
}

/// The output of a `printf` call, built a piece at a time: the literal
/// text and the conversions in order.
#[cfg_attr(not(aeneas), derive(Debug))]
pub struct Text {
    out: Vec<u8>,
    fits: bool,
}

/// An empty output.
#[must_use]
pub fn text_new() -> Text {
    Text {
        out: Vec::new(),
        fits: true,
    }
}

/// Whether `add` more bytes after `len` keep the output at most `INT_MAX`
/// bytes long.
fn fits(len: usize, add: usize) -> bool {
    add <= i32::MAX as usize - len
}

/// Appends `piece` to the output.
pub fn put(t: &mut Text, piece: &[u8]) {
    if t.fits && fits(t.out.len(), piece.len()) {
        t.out.extend_from_slice(piece);
    } else {
        t.fits = false;
    }
}

/// The output, or `None` where it is longer than `INT_MAX`, where
/// `vsnprintf` fails with `EOVERFLOW`.
#[must_use]
pub fn done(t: Text) -> Option<Vec<u8>> {
    if t.fits { Some(t.out) } else { None }
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]
mod tests {
    use rmpv_misc::cprintf::{CArg, vsnprintf};

    use super::*;

    const STRINGS: [&[u8]; 6] = [b"", b"a", b"abc", b"ab\0cd", b"\0", b"x\xffy"];

    #[test]
    fn conv_s_prints_what_vsnprintf_prints() {
        for v in STRINGS {
            assert_eq!(
                conv_s(v, -1),
                vsnprintf(b"%s", &[CArg::Str(Some(v))]).unwrap()
            );
            for prec in [-5, -1, 0, 1, 2, 3, 10] {
                let c = vsnprintf(b"%.*s", &[CArg::Int(prec), CArg::Str(Some(v))]).unwrap();
                assert_eq!(conv_s(v, prec), c, "{v:?} {prec}");
            }
        }
    }

    #[test]
    fn conv_lld_prints_what_vsnprintf_prints() {
        for v in [
            0,
            1,
            -1,
            9,
            10,
            -10,
            12345,
            i64::MAX,
            i64::MIN,
            i64::MIN + 1,
        ] {
            let c = vsnprintf(b"%lld", &[CArg::Long(v)]).unwrap();
            assert_eq!(conv_lld(v), c, "{v}");
        }
    }

    fn join(pieces: &[&[u8]]) -> Option<Vec<u8>> {
        let mut t = text_new();
        for p in pieces {
            put(&mut t, p);
        }
        done(t)
    }

    #[test]
    fn the_output_is_the_pieces_in_order() {
        assert_eq!(join(&[b"a=", b"1", b"\n"]), Some(b"a=1\n".to_vec()));
        assert_eq!(join(&[]), Some(Vec::new()));
    }

    #[test]
    fn an_output_longer_than_int_max_is_refused() {
        let max = i32::MAX as usize;
        assert!(fits(0, max));
        assert!(fits(max - 3, 3));
        assert!(fits(max, 0));
        assert!(!fits(0, max + 1));
        assert!(!fits(max - 3, 4));
        assert!(!fits(max, 1));
        let mut t = text_new();
        t.fits = false;
        put(&mut t, b"x");
        assert_eq!(done(t), None);
    }
}
