//! Stand-in for the one option parser of `options/m_option.c` that `stream/`
//! calls: `parse_byte_size`, reached through `m_option_parse` with an option
//! that has no range, no help and no validator.

use rmpv_misc::bstr::{bstrcasecmp0, bstrtoll};
use rmpv_misc::cprintf::CArg;

use crate::host::Host;
use crate::msg::{MSGL_ERR, MpLog};

/// `M_OPT_MISSING_PARAM`.
pub const M_OPT_MISSING_PARAM: i32 = -2;
/// `M_OPT_INVALID`.
pub const M_OPT_INVALID: i32 = -3;
/// `M_OPT_OUT_OF_RANGE`.
pub const M_OPT_OUT_OF_RANGE: i32 = -4;

/// Whether the suffix `r` is `long` or `short`, in any case.
fn is_unit(r: &[u8], long: &[u8], short: &[u8]) -> bool {
    bstrcasecmp0(r, long) == 0 || bstrcasecmp0(r, short) == 0
}

/// The factor `parse_byte_size` gives the suffix `r`, or 0 for a suffix it
/// does not know.
fn byte_size_unit(r: &[u8]) -> i64 {
    if bstrcasecmp0(r, b"b") == 0 {
        return 1;
    }
    if is_unit(r, b"kib", b"k") {
        return 1024;
    }
    if is_unit(r, b"mib", b"m") {
        return 1024 * 1024;
    }
    if is_unit(r, b"gib", b"g") {
        return 1024 * 1024 * 1024;
    }
    if is_unit(r, b"tib", b"t") {
        return 1024 * 1024 * 1024 * 1024;
    }
    0
}

/// `parse_byte_size` for an option without `min` and `max`. Returns the C
/// result and `*dst`, which is `dst` unless the result is 1.
#[must_use]
pub fn parse_byte_size<H: Host>(
    h: &mut H,
    log: &MpLog,
    name: &[u8],
    param: &[u8],
    dst: i64,
) -> (i32, i64) {
    if param.is_empty() {
        return (M_OPT_MISSING_PARAM, dst);
    }

    let (tmp_int, r) = bstrtoll(param, 0);
    let mut unit: i64 = 1;
    if !r.is_empty() {
        unit = byte_size_unit(r);
        if unit == 0 {
            h.mp_msg(
                log,
                MSGL_ERR,
                b"The %.*s option must be an integer: %.*s\n",
                &[
                    CArg::Int(name.len() as i32),
                    CArg::Str(Some(name)),
                    CArg::Int(param.len() as i32),
                    CArg::Str(Some(param)),
                ],
            );
            h.mp_msg(
                log,
                MSGL_ERR,
                b"The following suffixes are also allowed: KiB, MiB, GiB, TiB, B, K, M, G, T.\n",
                &[],
            );
            return (M_OPT_INVALID, dst);
        }
    }

    if tmp_int < 0 {
        h.mp_msg(
            log,
            MSGL_ERR,
            b"The %.*s option does not support negative numbers: %.*s\n",
            &[
                CArg::Int(name.len() as i32),
                CArg::Str(Some(name)),
                CArg::Int(param.len() as i32),
                CArg::Str(Some(param)),
            ],
        );
        return (M_OPT_OUT_OF_RANGE, dst);
    }

    if i64::MAX / unit < tmp_int {
        h.mp_msg(
            log,
            MSGL_ERR,
            b"The %.*s option overflows: %.*s\n",
            &[
                CArg::Int(name.len() as i32),
                CArg::Str(Some(name)),
                CArg::Int(param.len() as i32),
                CArg::Str(Some(param)),
            ],
        );
        return (M_OPT_OUT_OF_RANGE, dst);
    }

    (1, tmp_int * unit)
}
