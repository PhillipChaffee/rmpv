//! Stand-ins for the C library calls of `common/` that `rmpv_misc::clib`
//! does not have: the `printf` calls that write into a caller's buffer.

use rmpv_misc::cprintf::{self, CArg, PrintfError};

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
