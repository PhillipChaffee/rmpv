//! What `common/` uses of `options/m_option.c` that is plain computation.

use rmpv_misc::bstr::bstr_xappend_asprintf;
use rmpv_misc::cprintf::CArg;

use crate::cdouble::{double_div, double_from_i64};

/// `1024.0`.
const KIB: u64 = 0x4090_0000_0000_0000;
/// `1024.0 * 1024.0`.
const MIB: u64 = 0x4130_0000_0000_0000;
/// `1024.0 * 1024.0 * 1024.0`.
const GIB: u64 = 0x41d0_0000_0000_0000;
/// `1024.0 * 1024.0 * 1024.0 * 1024.0`.
const TIB: u64 = 0x4270_0000_0000_0000;

/// `talloc_asprintf(NULL, fmt, d)` for one `double`.
fn asprintf_double(fmt: &[u8], d: u64) -> Vec<u8> {
    let mut s = Vec::new();
    let _ = bstr_xappend_asprintf(&mut s, fmt, &[CArg::Double(d)]);
    s
}

/// `format_file_size`.
#[must_use]
pub fn format_file_size(size: i64) -> Vec<u8> {
    let s = double_from_i64(size);
    if size < 1024 {
        return asprintf_double(b"%.0f B", s);
    }
    if size < 1024 * 1024 {
        return asprintf_double(b"%.3f KiB", double_div(s, KIB));
    }
    if size < 1024 * 1024 * 1024 {
        return asprintf_double(b"%.3f MiB", double_div(s, MIB));
    }
    if size < 1024 * 1024 * 1024 * 1024 {
        return asprintf_double(b"%.3f GiB", double_div(s, GIB));
    }
    asprintf_double(b"%.3f TiB", double_div(s, TIB))
}
