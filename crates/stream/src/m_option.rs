//! Stand-in for the one option parser of `options/m_option.c` that `stream/`
//! calls: `parse_byte_size`, reached through `m_option_parse` with an option
//! that has no range, no help and no validator.

use rmpv_misc::bstr::{bstrcasecmp0, bstrtoll};
use rmpv_misc::cprintf::CArg;

use crate::msg::{MSGL_ERR, MpLog, mp_msg};

/// `M_OPT_MISSING_PARAM`.
pub const M_OPT_MISSING_PARAM: i32 = -2;
/// `M_OPT_INVALID`.
pub const M_OPT_INVALID: i32 = -3;
/// `M_OPT_OUT_OF_RANGE`.
pub const M_OPT_OUT_OF_RANGE: i32 = -4;

/// The factor `parse_byte_size` gives the suffix `r`, or 0 for a suffix it
/// does not know.
fn byte_size_unit(r: &[u8]) -> i64 {
    if bstrcasecmp0(r, b"b") == 0 {
        1
    } else if bstrcasecmp0(r, b"kib") == 0 || bstrcasecmp0(r, b"k") == 0 {
        1024
    } else if bstrcasecmp0(r, b"mib") == 0 || bstrcasecmp0(r, b"m") == 0 {
        1024 * 1024
    } else if bstrcasecmp0(r, b"gib") == 0 || bstrcasecmp0(r, b"g") == 0 {
        1024 * 1024 * 1024
    } else if bstrcasecmp0(r, b"tib") == 0 || bstrcasecmp0(r, b"t") == 0 {
        1024 * 1024 * 1024 * 1024
    } else {
        0
    }
}

/// `parse_byte_size` for an option without `min` and `max`. Returns the C
/// result and `*dst`, which is `dst` unless the result is 1.
#[must_use]
pub fn parse_byte_size(log: &MpLog, name: &[u8], param: &[u8], dst: i64) -> (i32, i64) {
    if param.is_empty() {
        return (M_OPT_MISSING_PARAM, dst);
    }

    let (tmp_int, r) = bstrtoll(param, 0);
    let mut unit: i64 = 1;
    if !r.is_empty() {
        unit = byte_size_unit(r);
        if unit == 0 {
            mp_msg(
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
            mp_msg(
                log,
                MSGL_ERR,
                b"The following suffixes are also allowed: KiB, MiB, GiB, TiB, B, K, M, G, T.\n",
                &[],
            );
            return (M_OPT_INVALID, dst);
        }
    }

    if tmp_int < 0 {
        mp_msg(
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
        mp_msg(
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
