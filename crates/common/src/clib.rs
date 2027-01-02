//! Stand-ins for the C library calls of `common/` that `rmpv_misc::clib`
//! does not have: the `printf` calls that write into a caller's buffer, and
//! `qsort`.
//!
//! [`opt_bytes`] stands for no call: it reads a `char *` that may be NULL.

use rmpv_misc::cprintf::{self, CArg, PrintfError};

/// `INT_MAX`.
pub const INT_MAX: i64 = 0x7fff_ffff;

/// The string as a view.
#[must_use]
pub fn opt_bytes(s: &Option<Vec<u8>>) -> Option<&[u8]> {
    match s {
        Some(s) => Some(&s[..]),
        None => None,
    }
}

/// `strnlen(s, maxlen)`. `s` has room for `maxlen` bytes.
#[must_use]
pub fn strnlen(s: &[u8], maxlen: usize) -> usize {
    let mut len = 0;
    while len < maxlen && s[len] != 0 {
        len += 1;
    }
    len
}

/// `vsnprintf(buf, size, fmt, args)`: writes at most `size` bytes with the
/// NUL, and returns the length of the whole text. `buf` has room for `size`
/// bytes.
///
/// # Errors
///
/// [`PrintfError::Failed`] where glibc returns -1, and the port's refusals
/// of what it does not model; see [`cprintf`]. `buf` is then as it was.
/// glibc may have written the text before the failure; no format of mpv
/// fails unless its text is longer than `INT_MAX`.
pub fn vsnprintf(
    buf: &mut [u8],
    size: usize,
    fmt: &[u8],
    args: &[CArg<'_>],
) -> Result<i32, PrintfError> {
    let text = cprintf::vsnprintf(fmt, args)?;
    copy_cut(buf, size, &text);
    Ok(text.len() as i32)
}

/// Writes `text` to `buf`, cut so that it fits in `size` bytes with the NUL
/// after it. Writes nothing if `size` is 0.
fn copy_cut(buf: &mut [u8], size: usize, text: &[u8]) {
    if size == 0 {
        return;
    }
    let mut n = 0;
    while n < text.len() && n < size - 1 {
        buf[n] = text[n];
        n += 1;
    }
    buf[n] = 0;
}

/// The comparison function of a [`qsort`], with the objects it reads.
///
/// The elements that mpv sorts are pointers, which are numbers here, so the
/// implementor is the table that holds what the numbers name.
pub trait Compar<T> {
    /// `compar(a, b)`.
    fn compar(&self, a: T, b: T) -> i32;
}

/// `qsort(base, nmemb, size, compar)` of glibc 2.39 (`stdlib/qsort.c`), for
/// elements of 32 bytes or less.
///
/// It is a merge sort that halves the array from the top, and it calls
/// `compar` on the same pairs in the same order here. Where `compar` is no
/// order, as `cmp_unshuffle` of `playlist.c` is, C leaves the result
/// undefined, and it is this sort that decides it. An array of more than
/// 1024 bytes is sorted with a buffer from `malloc`; where that fails, glibc
/// falls back to a heap sort, which the port does not have.
pub fn qsort<T: Copy, C: Compar<T>>(base: &mut [T], compar: &C) {
    let total_elems = base.len();
    if total_elems <= 1 {
        return;
    }
    let mut tmp = Vec::new();
    while tmp.len() < total_elems {
        tmp.push(base[0]);
    }
    msort_with_tmp(compar, &mut tmp, base, 0, total_elems);
}

/// `msort_with_tmp` on the `n` elements of `b` from `start` on.
fn msort_with_tmp<T: Copy, C: Compar<T>>(
    compar: &C,
    tmp: &mut [T],
    b: &mut [T],
    start: usize,
    n: usize,
) {
    if n <= 1 {
        return;
    }
    let n1 = n / 2;
    let n2 = n - n1;
    msort_with_tmp(compar, tmp, b, start, n1);
    msort_with_tmp(compar, tmp, b, start + n1, n2);
    let merged = merge(compar, tmp, b, start, start + n1, start + n);
    copy_back(tmp, b, start, merged);
}

/// The merge of `msort_with_tmp`: writes the sorted runs `b1..mid` and
/// `mid..end` of `b` to `tmp`, without what is left of the second one, which
/// is in its place already. Returns how many elements it wrote.
fn merge<T: Copy, C: Compar<T>>(
    compar: &C,
    tmp: &mut [T],
    b: &[T],
    b1: usize,
    mid: usize,
    end: usize,
) -> usize {
    let mut b1 = b1;
    let mut b2 = mid;
    let mut out = 0;
    while b1 < mid && b2 < end {
        if compar.compar(b[b1], b[b2]) <= 0 {
            tmp[out] = b[b1];
            b1 += 1;
        } else {
            tmp[out] = b[b2];
            b2 += 1;
        }
        out += 1;
    }
    while b1 < mid {
        tmp[out] = b[b1];
        b1 += 1;
        out += 1;
    }
    out
}

/// `memcpy(b + start, tmp, n * size)`.
fn copy_back<T: Copy>(tmp: &[T], b: &mut [T], start: usize, n: usize) {
    let mut i = 0;
    while i < n {
        b[start + i] = tmp[i];
        i += 1;
    }
}
