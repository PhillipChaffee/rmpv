//! `av_strerror` of libavutil 58, over the C library's error texts.

/// `EINVAL`.
const EINVAL: i32 = 22;
/// `ERANGE`.
const ERANGE: i32 = 34;

/// `FFERRTAG(a, b, c, d)`.
const fn tag(a: u8, b: u8, c: u8, d: u8) -> i32 {
    -i32::from_le_bytes([a, b, c, d])
}

/// The errors of libavutil's own, in the order of its `error_entries`.
const ERROR_ENTRIES: [(i32, &str); 28] = [
    (tag(0xf8, b'B', b'S', b'F'), "Bitstream filter not found"),
    (
        tag(b'B', b'U', b'G', b'!'),
        "Internal bug, should not have happened",
    ),
    (
        tag(b'B', b'U', b'G', b' '),
        "Internal bug, should not have happened",
    ),
    (tag(b'B', b'U', b'F', b'S'), "Buffer too small"),
    (tag(0xf8, b'D', b'E', b'C'), "Decoder not found"),
    (tag(0xf8, b'D', b'E', b'M'), "Demuxer not found"),
    (tag(0xf8, b'E', b'N', b'C'), "Encoder not found"),
    (tag(b'E', b'O', b'F', b' '), "End of file"),
    (tag(b'E', b'X', b'I', b'T'), "Immediate exit requested"),
    (
        tag(b'E', b'X', b'T', b' '),
        "Generic error in an external library",
    ),
    (tag(0xf8, b'F', b'I', b'L'), "Filter not found"),
    (-0x636e_6701, "Input changed"),
    (
        tag(b'I', b'N', b'D', b'A'),
        "Invalid data found when processing input",
    ),
    (tag(0xf8, b'M', b'U', b'X'), "Muxer not found"),
    (tag(0xf8, b'O', b'P', b'T'), "Option not found"),
    (-0x636e_6702, "Output changed"),
    (
        tag(b'P', b'A', b'W', b'E'),
        "Not yet implemented in FFmpeg, patches welcome",
    ),
    (tag(0xf8, b'P', b'R', b'O'), "Protocol not found"),
    (tag(0xf8, b'S', b'T', b'R'), "Stream not found"),
    (tag(b'U', b'N', b'K', b'N'), "Unknown error occurred"),
    (-0x2bb2_afa8, "Experimental feature"),
    (-0x636e_6701 | -0x636e_6702, "Input and output changed"),
    (
        tag(0xf8, b'4', b'0', b'0'),
        "Server returned 400 Bad Request",
    ),
    (
        tag(0xf8, b'4', b'0', b'1'),
        "Server returned 401 Unauthorized (authorization failed)",
    ),
    (
        tag(0xf8, b'4', b'0', b'3'),
        "Server returned 403 Forbidden (access denied)",
    ),
    (tag(0xf8, b'4', b'0', b'4'), "Server returned 404 Not Found"),
    (
        tag(0xf8, b'4', b'X', b'X'),
        "Server returned 4XX Client Error, but not one of 40{0,1,3,4}",
    ),
    (
        tag(0xf8, b'5', b'X', b'X'),
        "Server returned 5XX Server Error reply",
    ),
];

/// Writes `text` to the first `size` bytes of `buf`, cut to fit with its
/// NUL, and nothing if `size` is 0.
fn put(buf: &mut [u8], size: usize, text: &str) {
    let Some(room) = size.checked_sub(1) else {
        return;
    };
    let text = text.bytes().take(room).chain([0]);
    for (to, from) in buf.iter_mut().zip(text) {
        *to = from;
    }
}

/// The text the C library has for `errnum`, or `None` for a number it does
/// not know.
fn strerror(errnum: i32) -> Option<String> {
    let text = std::io::Error::from_raw_os_error(errnum).to_string();
    if text.starts_with("Unknown error ") {
        return None;
    }
    let suffix = format!(" (os error {errnum})");
    Some(text.strip_suffix(&suffix).unwrap_or(&text).to_owned())
}

/// `av_strerror(errnum, errbuf, errbuf_size)`.
pub fn av_strerror(errnum: i32, errbuf: &mut [u8], errbuf_size: usize) -> i32 {
    let entry = ERROR_ENTRIES.iter().find(|(num, _)| *num == errnum);
    if let Some((_, text)) = entry {
        put(errbuf, errbuf_size, text);
        return 0;
    }
    let ret = match strerror(errnum.wrapping_neg()) {
        Some(text) if text.len() < errbuf_size => {
            put(errbuf, errbuf_size, &text);
            return 0;
        }
        Some(_) => -ERANGE,
        None => -EINVAL,
    };
    put(
        errbuf,
        errbuf_size,
        &format!("Error number {errnum} occurred"),
    );
    ret
}
