//! The part of `common/msg.c` that `mp_msg` runs: formatting, removing
//! control characters, and writing to the buffers and the terminal.

use rmpv_misc::bstr::{
    bstr_eatstart0, bstr_getline, bstr_parse_utf8_code_length, bstr_xappend,
    bstr_xappend_vasprintf, bstr0,
};
use rmpv_misc::cprintf::CArg;

use super::{
    MSGL_STATS, MSGL_STATUS, MpLog, MpLogRoot, append_terminal_line, is_status_output, mp_msg_test,
    prepare_prefix, set_msg_color, set_term_color, term_msg_fileno, term_msg_fp,
    test_terminal_level, write_msg_to_buffers,
};
use crate::host::MsgHost;

/// `TERM_MSG_0`.
const TERM_MSG_0: &[u8] = b"\xC2\x92t0";

/// `dump_stats`.
pub fn dump_stats<H: MsgHost>(h: &mut H, root: &MpLogRoot, lev: i32, text: &[u8]) {
    if lev == MSGL_STATS && root.stats_file.id != 0 {
        let now = h.mp_time_ns();
        h.fprintf(
            root.stats_file,
            b"%ld %.*s\n",
            &[
                CArg::Long(now),
                CArg::Int(text.len() as i32),
                CArg::Str(Some(text)),
            ],
        );
    }
}

/// The number of lines of the terminal that `line_w` columns take, rounded
/// up.
fn lines_of(line_w: i32, term_w: i32) -> i32 {
    (line_w + term_w - 1) / term_w
}

/// What `write_term_msg` knows about its message before it splits it.
struct TermLine {
    print_term: bool,
    term_w: i32,
}

/// `clip && term_w ? term_w : INT_MAX`, the width a line is cut to.
fn clip_width(clip: bool, term_w: i32) -> i32 {
    if clip && term_w != 0 {
        term_w
    } else {
        i32::MAX
    }
}

/// The body of the loop of `write_term_msg` for a whole line: how many lines
/// of the terminal it takes.
fn write_line<H: MsgHost>(
    h: &mut H,
    root: &mut MpLogRoot,
    log: MpLog,
    lev: i32,
    line: &[u8],
    term: &TermLine,
    term_msg_tmp: &mut Vec<u8>,
) -> i32 {
    let (clip, line) = bstr_eatstart0(line, TERM_MSG_0);
    let mut lines = 0;
    if term.print_term {
        let width = clip_width(clip, term.term_w);
        let line_w = append_terminal_line(h, root, log, lev, line, term_msg_tmp, width);
        lines = if line_w == 0 || term.term_w == 0 {
            1
        } else {
            lines_of(line_w, term.term_w)
        };
    }
    write_msg_to_buffers(h, root, log, lev, line);
    lines
}

/// The part of `write_term_msg` for the last line of a status message, which
/// has no newline: how many lines of the terminal it takes.
fn write_status_rest<H: MsgHost>(
    h: &mut H,
    root: &mut MpLogRoot,
    log: MpLog,
    rest: &[u8],
    term: &TermLine,
    term_msg_tmp: &mut Vec<u8>,
) -> i32 {
    let (clip, rest) = bstr_eatstart0(rest, TERM_MSG_0);
    let mut line_w = 0;
    if !rest.is_empty() && term.print_term {
        let width = clip_width(clip, term.term_w);
        line_w = append_terminal_line(h, root, log, MSGL_STATUS, rest, term_msg_tmp, width);
    }
    if term.term_w != 0 {
        return lines_of(line_w, term.term_w);
    }
    if rest.is_empty() { 0 } else { 1 }
}

/// `write_term_msg`. The C's `text` and `out` are fields of the root, which
/// the callers take out first.
///
/// # Panics
///
/// Where the C fails `mp_assert`, which no input reaches: the text after a
/// line without a newline is empty.
pub fn write_term_msg<H: MsgHost>(
    h: &mut H,
    root: &mut MpLogRoot,
    log: MpLog,
    lev: i32,
    text: &[u8],
    out: &mut Vec<u8>,
) {
    let fileno = term_msg_fileno(root, lev) as usize;
    let mut term = TermLine {
        print_term: test_terminal_level(h, root, log, lev),
        term_w: 0,
    };
    if term.print_term && root.isatty[fileno] {
        let (term_w, _) = h.terminal_get_size();
        term.term_w = term_w;
    }
    *out = Vec::new();
    let mut tmp = Vec::new();
    let mut term_msg_lines = 0;
    let mut pos = 0;
    let mut partial = false;
    while !partial && pos < text.len() {
        let (line, rest) = bstr_getline(&text[pos..]);
        if line[line.len() - 1] == b'\n' {
            term_msg_lines += write_line(h, root, log, lev, line, &term, &mut tmp);
            pos += line.len();
        } else {
            assert!(rest.is_empty());
            partial = true;
        }
    }
    let rest = &text[pos..];
    if lev == MSGL_STATUS {
        term_msg_lines += write_status_rest(h, root, log, rest, &term, &mut tmp);
    } else {
        bstr_xappend(&mut root.logs[log.id as usize].partial[lev as usize], rest);
    }
    if term.print_term {
        finish_term_msg(root, lev, term_msg_lines, &mut tmp, out);
    }
    root.term_msg_tmp = tmp;
}

/// The end of `write_term_msg`: puts what clears the status line, the color
/// and the lines together.
fn finish_term_msg(
    root: &mut MpLogRoot,
    lev: i32,
    term_msg_lines: i32,
    tmp: &mut Vec<u8>,
    out: &mut Vec<u8>,
) {
    if tmp.is_empty() && lev != MSGL_STATUS {
        return;
    }
    prepare_prefix(root, out, lev, term_msg_lines);
    if root.color[term_msg_fileno(root, lev) as usize] && !tmp.is_empty() {
        set_msg_color(out, lev);
        set_term_color(tmp, -1);
    }
    bstr_xappend(out, tmp);
}

/// `mp_msg_sanitize`.
pub fn mp_msg_sanitize(text: &mut [u8], allow_sgr: bool) {
    let mut i = 0;
    while i < text.len() {
        let skip = if allow_sgr && starts_escape(text, i) {
            sanitize_escape(text, i)
        } else {
            sanitize_char(text, i)
        };
        i += skip;
    }
}

/// Whether an escape sequence starts at `i` and has room for its end.
fn starts_escape(text: &[u8], i: usize) -> bool {
    text[i] == 0x1b && i + 2 < text.len() && text[i + 1] == b'['
}

/// The length of the SGR sequence at `i`, or 0 if it is another one.
fn sgr_len(text: &[u8], i: usize) -> usize {
    let mut j = i + 2;
    while j < text.len() {
        let c = text[j];
        if c == b'm' {
            return j + 1 - i;
        }
        if !((c >= b'0' && c <= b'9') || c == b';' || c == b':') {
            return 0;
        }
        j += 1;
    }
    0
}

/// The part of the loop of `mp_msg_sanitize` for an escape sequence: how many
/// bytes are done.
fn sanitize_escape(text: &mut [u8], i: usize) -> usize {
    let len = sgr_len(text, i);
    if len == 0 {
        text[i] = b'?';
        return 1;
    }
    len
}

/// The part of the loop of `mp_msg_sanitize` for anything else: how many
/// bytes are done.
fn sanitize_char(text: &mut [u8], i: usize) -> usize {
    let ch = text[i];
    let len = bstr_parse_utf8_code_length(ch);
    if len == 1 {
        if ch == 0x7f || (ch < 0x20 && ch != b'\t' && ch != b'\n' && ch != b'\r') {
            text[i] = b'?';
        }
        return 1;
    }
    if ch == 0xc2 && i + 1 < text.len() && text[i + 1] & 0xc0 == 0x80 {
        let c1 = text[i + 1];
        if c1 <= 0x9f && c1 != 0x91 && c1 != 0x92 {
            text[i] = b'?';
            text[i + 1] = b'?';
        }
        return 2;
    }
    if len >= 2 && ch >= 0xc2 && continued(text, i, len as usize) {
        return len as usize;
    }
    if ch <= 0x9f {
        text[i] = b'?';
    }
    1
}

/// Whether the `len - 1` bytes after `i` are there and continue a UTF-8
/// sequence.
fn continued(text: &[u8], i: usize, len: usize) -> bool {
    if i + len > text.len() {
        return false;
    }
    let mut n = 1;
    while n < len {
        if text[i + n] & 0xc0 != 0x80 {
            return false;
        }
        n += 1;
    }
    true
}

/// `utf8_tail_start`.
#[must_use]
pub fn utf8_tail_start(s: &[u8]) -> usize {
    let mut n = 1;
    while n <= 4 && n <= s.len() {
        let ch = s[s.len() - n];
        if ch & 0xc0 != 0x80 {
            return if ch >= 0xc0 { s.len() - n } else { s.len() };
        }
        n += 1;
    }
    s.len()
}

/// `mp_msg_va`, with the variadic arguments in `args`.
///
/// Where the C's `printf` fails, the port's does, or refuses what it does not
/// model; see [`rmpv_misc::cprintf`].
///
/// # Panics
///
/// With a negative `lev` that the log lets pass. The C then writes outside
/// `partial`.
pub fn mp_msg_va<H: MsgHost>(h: &mut H, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
    if !mp_msg_test(h, log, lev) {
        return;
    }
    let mut root = h.root_lock();
    let text = format_msg(&mut root, log, lev, format, args);
    put_msg(h, &mut root, log, lev, &text);
    root.buffer = text;
    h.root_unlock(root);
}

/// The part of `mp_msg_va` that remembers the last status message.
fn keep_status(root: &mut MpLogRoot, log: MpLog, text: &[u8]) {
    root.status_log = log;
    root.status_line = text.to_vec();
}

/// The second half of `mp_msg_va`: where the message goes by its level.
fn put_msg<H: MsgHost>(h: &mut H, root: &mut MpLogRoot, log: MpLog, lev: i32, text: &[u8]) {
    if lev == MSGL_STATUS {
        keep_status(root, log, text);
    }
    if lev == MSGL_STATS {
        dump_stats(h, root, lev, text);
    } else if lev != MSGL_STATUS || test_terminal_level(h, root, log, lev) {
        write_msg(h, root, log, lev, text);
    }
}

/// The first half of `mp_msg_va`: the unfinished line of the log and the new
/// text, without control characters. The C makes it in `root->buffer`.
fn format_msg(
    root: &mut MpLogRoot,
    log: MpLog,
    lev: i32,
    format: &[u8],
    args: &[CArg<'_>],
) -> Vec<u8> {
    let mut buffer = core::mem::replace(
        &mut root.logs[log.id as usize].partial[lev as usize],
        Vec::new(),
    );
    let sanitized = utf8_tail_start(&buffer);
    let failed = append_args(&mut buffer, format, args);
    append_format_error(&mut buffer, format, failed);
    mp_msg_sanitize(&mut buffer[sanitized..], true);
    buffer
}

/// `bstr_xappend_vasprintf(root, buffer, format, va) < 0`. A `match`, because
/// the Lean library has no body for `is_err`, which would be an axiom.
fn append_args(buffer: &mut Vec<u8>, format: &[u8], args: &[CArg<'_>]) -> bool {
    match bstr_xappend_vasprintf(buffer, format, args) {
        Ok(_) => false,
        Err(_) => true,
    }
}

/// What `mp_msg_va` writes where `printf` `failed`. Aeneas does not take the
/// `if` next to the arguments of the message.
fn append_format_error(buffer: &mut Vec<u8>, format: &[u8], failed: bool) {
    if failed {
        bstr_xappend(buffer, b"format error: ");
        bstr_xappend(buffer, bstr0(format));
    }
}

/// The part of `mp_msg_va` that writes the message to the buffers and the
/// terminal, and after it the status line that it replaced.
fn write_msg<H: MsgHost>(h: &mut H, root: &mut MpLogRoot, log: MpLog, lev: i32, text: &[u8]) {
    let mut term_msg = Vec::new();
    write_term_msg(h, root, log, lev, text, &mut term_msg);
    let stream = term_msg_fp(root, lev);
    if !term_msg.is_empty() {
        let mut term_status_msg = Vec::new();
        if restores_status(h, root, lev) {
            let status_line = core::mem::replace(&mut root.status_line, Vec::new());
            let status_log = root.status_log;
            write_term_msg(
                h,
                root,
                status_log,
                MSGL_STATUS,
                &status_line,
                &mut term_status_msg,
            );
            root.status_line = status_line;
        }
        h.terminal_lock_output();
        h.fwrite(&term_msg, stream);
        if !term_status_msg.is_empty() {
            h.fwrite(&term_status_msg, stream);
        }
        h.fflush(stream);
        h.terminal_unlock_output();
        root.term_status_msg = term_status_msg;
    }
    root.term_msg = term_msg;
}

/// Whether `mp_msg_va` prints the last status message again.
fn restores_status<H: MsgHost>(h: &mut H, root: &MpLogRoot, lev: i32) -> bool {
    if lev == MSGL_STATUS || root.status_line.is_empty() || root.status_log.id == 0 {
        return false;
    }
    is_status_output(root, lev) && test_terminal_level(h, root, root.status_log, MSGL_STATUS)
}
