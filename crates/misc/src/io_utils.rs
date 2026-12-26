//! Port of `misc/io_utils.c`.

use crate::bstr::bstr0;
use crate::clib::{strlen, strncmp};
use crate::host::Host;
use crate::random::{mp_rand_next, mp_rand_seed};

/// `errno` values the C sets itself.
pub const EINVAL: i32 = 22;
/// `EEXIST`: the file already exists.
pub const EEXIST: i32 = 17;

const O_RDWR: i32 = 0o2;
const O_CREAT: i32 = 0o100;
const O_EXCL: i32 = 0o200;
const O_CLOEXEC: i32 = 0o2_000_000;

/// The six characters `mp_mkostemps` writes for one random value.
///
/// This is what `snprintf(buf, 7, "%06zx", v)` leaves in the buffer: the
/// first six digits of the hexadecimal form. For a value of 2^24 or more
/// the low bits are cut off, not the high ones.
#[must_use]
pub fn mkostemps_name(v: u64) -> [u8; 6] {
    let mut digits = [b'0'; 16];
    let mut n = 0;
    let mut rest = v;
    while rest != 0 {
        let d = (rest & 15) as u8;
        digits[n] = if d < 10 { b'0' + d } else { b'a' + (d - 10) };
        rest >>= 4;
        n += 1;
    }
    let width = if n < 6 { 6 } else { n };
    let mut out = [0_u8; 6];
    let mut i = 0;
    while i < 6 {
        out[i] = digits[width - 1 - i];
        i += 1;
    }
    out
}

/// `mp_mkostemps`: makes a new file from the name pattern `template`.
///
/// Replaces the `XXXXXX` that sits `suffixlen` bytes before the end of the
/// C string `template` until a file of that name can be created, and
/// returns its descriptor, or -1 with `errno` set.
pub fn mp_mkostemps<H: Host>(h: &mut H, template: &mut [u8], suffixlen: i32, flags: i32) -> i32 {
    let len = strlen(template);
    // `6 + suffixlen` is compared as `size_t`, so a negative sum is huge.
    let need = (6_i32.wrapping_add(suffixlen)) as usize;
    let xs = [b'X', b'X', b'X', b'X', b'X', b'X'];
    if len < need || strncmp(&template[len - need..], &xs, 6) != 0 {
        h.set_errno(EINVAL);
        return -1;
    }
    let t = len - need;

    let mut s = mp_rand_seed(h, 0);
    // The C returns from inside this loop; here it ends by setting `done`,
    // because Aeneas does not translate a return from this loop.
    let mut result = -1;
    let mut done = false;
    let mut attempt: u64 = 0;
    while !done && attempt < u32::MAX as u64 {
        let name = mkostemps_name(mp_rand_next(&mut s));
        template[t..t + 6].copy_from_slice(&name);

        let res = h.open(bstr0(template), O_RDWR | O_CREAT | O_EXCL | flags, 0o600);
        if res >= 0 || h.errno() != EEXIST {
            result = res;
            done = true;
        }
        attempt += 1;
    }

    if !done {
        h.set_errno(EEXIST);
    }
    result
}

/// `mp_save_to_file`: writes `data` to a temporary file next to `filepath`
/// and renames it over `filepath`. Returns whether that worked.
pub fn mp_save_to_file<H: Host>(h: &mut H, filepath: &[u8], data: &[u8]) -> bool {
    let filepath = bstr0(filepath);
    let mut tmp = filepath.to_vec();
    tmp.extend_from_slice(&[b'X', b'X', b'X', b'X', b'X', b'X']);
    let fd = mp_mkostemps(h, &mut tmp, 0, O_CLOEXEC);
    if fd < 0 {
        return false;
    }
    let Some(fs) = h.fdopen(fd, b"wb") else {
        h.close(fd);
        h.unlink(&tmp);
        return false;
    };
    let written = if data.is_empty() {
        1
    } else {
        h.fwrite(data, fs)
    };
    let ret = h.fclose(fs);
    if written > 0 && ret == 0 {
        h.rename(&tmp, filepath) == 0
    } else {
        h.unlink(&tmp);
        false
    }
}
