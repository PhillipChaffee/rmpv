//! The part of `common/msg.c` about the terminal: where the status line is,
//! the colors, and how one line is put together and cut.

use rmpv_misc::bstr::{bstr_cut, bstr_eatstart0, bstr_splice, bstr_xappend};
use rmpv_misc::clib::strlen;
use rmpv_misc::codepoint_width::term_disp_width;
use rmpv_misc::cprintf::CArg;

use super::{MSGL_STATUS, MSGL_V, MpFile, MpLog, MpLogRoot, STDERR, STDOUT, appendf, max};
use crate::host::MsgHost;

/// `STDOUT_FILENO`.
pub(super) const STDOUT_FILENO: i32 = 1;
/// `STDERR_FILENO`.
pub(super) const STDERR_FILENO: i32 = 2;
/// `TERM_ESC_HIDE_CURSOR`.
const TERM_ESC_HIDE_CURSOR: &[u8] = b"\x1b[?25l";

/// `TERM_ESC_RESTORE_CURSOR`.
const TERM_ESC_RESTORE_CURSOR: &[u8] = b"\x1b[?25h";

/// `term_msg_fileno`. The C does not use `lev`.
#[must_use]
pub fn term_msg_fileno(root: &MpLogRoot, _lev: i32) -> i32 {
    if root.force_stderr {
        STDERR_FILENO
    } else {
        STDOUT_FILENO
    }
}

/// `term_msg_fp`.
#[must_use]
pub fn term_msg_fp(root: &MpLogRoot, lev: i32) -> MpFile {
    if term_msg_fileno(root, lev) == STDERR_FILENO {
        STDERR
    } else {
        STDOUT
    }
}

/// `is_status_output`. It is always true, because `term_msg_fileno` does not
/// look at the level.
#[must_use]
pub fn is_status_output(root: &MpLogRoot, lev: i32) -> bool {
    if lev == MSGL_STATUS {
        return true;
    }
    let msg_out = term_msg_fileno(root, lev);
    let status_out = term_msg_fileno(root, MSGL_STATUS);
    if msg_out != status_out && root.isatty[msg_out as usize] != root.isatty[status_out as usize] {
        return false;
    }
    true
}

/// `prepare_prefix`.
///
/// # Panics
///
/// Where the C fails `mp_assert`: with more status lines than blank lines.
pub fn prepare_prefix(root: &mut MpLogRoot, out: &mut Vec<u8>, lev: i32, term_lines: i32) {
    let new_lines = if lev == MSGL_STATUS { term_lines } else { 0 };
    *out = Vec::new();
    if !is_status_output(root, lev) {
        return;
    }
    if !root.isatty[term_msg_fileno(root, lev) as usize] {
        if root.status_lines != 0 {
            bstr_xappend(out, b"\n");
        }
        root.status_lines = new_lines;
        return;
    }
    append_cursor_state(root, out, new_lines);
    let line_skip = clear_status_line(root, out, new_lines);
    if line_skip > 0 {
        appendf(out, b"\x1b[%dA", &[CArg::Int(line_skip)]);
    } else if line_skip < 0 {
        appendf(out, b"\x1b[%dB", &[CArg::Int(-line_skip)]);
    }
    root.blank_lines = max(0, root.blank_lines - term_lines);
    root.status_lines = new_lines;
    root.blank_lines += root.status_lines;
}

/// The part of `prepare_prefix` that hides or shows the cursor.
fn append_cursor_state(root: &MpLogRoot, out: &mut Vec<u8>, new_lines: i32) {
    if new_lines != 0 && root.status_lines == 0 {
        bstr_xappend(out, TERM_ESC_HIDE_CURSOR);
    } else if new_lines == 0 && root.status_lines != 0 {
        bstr_xappend(out, TERM_ESC_RESTORE_CURSOR);
    }
}

/// The part of `prepare_prefix` that clears the status line: how many lines
/// the cursor has to go up after it.
fn clear_status_line(root: &MpLogRoot, out: &mut Vec<u8>, new_lines: i32) -> i32 {
    let mut line_skip = 0;
    if root.status_lines != 0 {
        bstr_xappend(out, b"\x1b[1K\r");
        let mut i = 1;
        while i < root.status_lines {
            bstr_xappend(out, b"\x1b[A\x1b[K");
            i += 1;
        }
        assert!(root.status_lines > 0 && root.blank_lines >= root.status_lines);
        line_skip = root.blank_lines - root.status_lines;
    }
    if new_lines != 0 {
        line_skip -= max(0, root.blank_lines - new_lines);
    }
    line_skip
}

/// `fprintf(file, TERM_ESC_RESTORE_CURSOR)`. Aeneas does not take a call
/// with a constant inside an `if`.
pub(super) fn print_restore_cursor<H: MsgHost>(h: &mut H, file: MpFile) {
    h.fprintf(file, b"\x1b[?25h", &[]);
}

/// The part of `msg_flush_status_line` that keeps the status line and goes on
/// below it.
fn leave_status_line<H: MsgHost>(h: &mut H, root: &mut MpLogRoot, fp: MpFile) {
    h.terminal_lock_output();
    if root.isatty[term_msg_fileno(root, MSGL_STATUS) as usize] {
        print_restore_cursor(h, fp);
    }
    h.fprintf(fp, b"\n", &[]);
    h.terminal_unlock_output();
    root.blank_lines = 0;
    root.status_lines = 0;
}

/// `msg_flush_status_line`.
pub fn msg_flush_status_line<H: MsgHost>(h: &mut H, root: &mut MpLogRoot, clear: bool) {
    if root.status_lines != 0 {
        let fp = term_msg_fp(root, MSGL_STATUS);
        if clear {
            let mut term_msg = Vec::new();
            prepare_prefix(root, &mut term_msg, MSGL_STATUS, 0);
            if !term_msg.is_empty() {
                h.terminal_lock_output();
                h.fprintf(
                    fp,
                    b"%.*s",
                    &[CArg::Int(term_msg.len() as i32), CArg::Str(Some(&term_msg))],
                );
                h.terminal_unlock_output();
            }
        } else {
            leave_status_line(h, root, fp);
        }
    }
    root.status_line = Vec::new();
}

/// `mp_msg_flush_status_line`.
pub fn mp_msg_flush_status_line<H: MsgHost>(h: &mut H, log: MpLog, clear: bool) {
    if log.id == 0 {
        return;
    }
    let mut root = h.root_lock();
    msg_flush_status_line(h, &mut root, clear);
    h.root_unlock(root);
}

/// `mp_msg_set_term_title`. `None` is a NULL `title`.
pub fn mp_msg_set_term_title<H: MsgHost>(h: &mut H, log: MpLog, title: Option<&[u8]>) {
    if log.id == 0 {
        return;
    }
    if let Some(title) = title {
        let root = h.root_lock();
        h.terminal_lock_output();
        h.fprintf(
            term_msg_fp(&root, MSGL_STATUS),
            b"\x1b]0;%s\x07",
            &[CArg::Str(Some(title))],
        );
        h.terminal_unlock_output();
        h.root_unlock(root);
    }
}

/// `mp_msg_has_status_line`.
pub fn mp_msg_has_status_line<H: MsgHost>(h: &mut H) -> bool {
    let root = h.root_lock();
    let r = root.status_lines > 0;
    h.root_unlock(root);
    r
}

/// `set_term_color`.
pub fn set_term_color(text: &mut Vec<u8>, c: i32) {
    if c == -1 {
        bstr_xappend(text, b"\x1b[0m");
        return;
    }
    let mut c = c;
    if c == 0 {
        c += 8;
    }
    if c == 15 {
        c -= 8;
    }
    let intensity = if c >= 8 { 9 } else { 3 };
    appendf(
        text,
        b"\x1b[%d%dm",
        &[CArg::Int(intensity), CArg::Int(c & 7)],
    );
}

/// `v_colors` of `set_msg_color`.
const V_COLORS: [i32; 8] = [9, 1, 3, -1, -1, 2, 4, 8];

/// `set_msg_color`. The table has no color for `MSGL_STATS`.
pub fn set_msg_color(text: &mut Vec<u8>, lev: i32) {
    set_term_color(text, V_COLORS[lev as usize]);
}

/// `pretty_print_module`.
pub fn pretty_print_module(root: &mut MpLogRoot, text: &mut Vec<u8>, prefix: &[u8], lev: i32) {
    let prefix_len = strlen(prefix);
    let indent = if root.module_indent as usize > prefix_len {
        root.module_indent as usize
    } else {
        prefix_len
    };
    root.module_indent = if indent < 10 { 10 } else { indent as i32 };
    let color = root.color[term_msg_fileno(root, lev) as usize];
    if color {
        set_term_color(text, module_color(prefix, prefix_len));
    }
    appendf(
        text,
        b"%*s",
        &[CArg::Int(root.module_indent), CArg::Str(Some(prefix))],
    );
    if color {
        set_term_color(text, -1);
    }
    bstr_xappend(text, b": ");
    if color {
        set_msg_color(text, lev);
    }
}

/// The color that `pretty_print_module` makes of the name of a module. The
/// C's `char` is signed.
fn module_color(prefix: &[u8], prefix_len: usize) -> i32 {
    let mut m: u32 = 0;
    let mut i = 0;
    while i < prefix_len {
        m = m.wrapping_mul(33).wrapping_add(prefix[i] as i8 as u32);
        i += 1;
    }
    (m.wrapping_add(1) % 15 + 1) as i32
}

/// `test_terminal_level`.
pub fn test_terminal_level<H: MsgHost>(h: &mut H, root: &MpLogRoot, log: MpLog, lev: i32) -> bool {
    if lev > root.logs[log.id as usize].terminal_level || !root.use_terminal {
        return false;
    }
    if lev != MSGL_STATUS {
        return true;
    }
    !h.terminal_in_background()
}

/// The prefix that `append_terminal_line` prints: the verbose one or the
/// short one. A copy, because `pretty_print_module` changes the root.
fn line_prefix(root: &MpLogRoot, log: MpLog, lev: i32) -> Option<Vec<u8>> {
    let fields = &root.logs[log.id as usize];
    if lev >= MSGL_V || root.verbose != 0 || root.module {
        return Some(fields.verbose_prefix.to_vec());
    }
    match &fields.prefix {
        Some(p) => Some(p.to_vec()),
        None => None,
    }
}

/// `append_terminal_line`. Returns what the C writes to `line_w`. The C's
/// `term_msg` is a field of the root, which the caller takes out first.
pub fn append_terminal_line<H: MsgHost>(
    h: &mut H,
    root: &mut MpLogRoot,
    log: MpLog,
    lev: i32,
    text: &[u8],
    term_msg: &mut Vec<u8>,
    term_w: i32,
) -> i32 {
    let start = term_msg.len();
    if root.show_time {
        let now = h.mp_time_sec();
        appendf(term_msg, b"[%10.6f] ", &[CArg::Double(now)]);
    }
    let prefix = line_prefix(root, log, lev);
    if let Some(p) = &prefix {
        if root.module {
            pretty_print_module(root, term_msg, p, lev);
        } else {
            appendf(term_msg, b"[%s] ", &[CArg::Str(Some(p))]);
        }
    }
    bstr_xappend(term_msg, text);
    let width = cut_terminal_line(term_msg, start, term_w);
    if root.isatty[term_msg_fileno(root, lev) as usize] {
        width
    } else {
        0
    }
}

/// The part of `append_terminal_line` that cuts the line to the width of the
/// terminal: the width it then has.
fn cut_terminal_line(term_msg: &mut Vec<u8>, start: usize, term_w: i32) -> i32 {
    let ellipsis_width = 2;
    let (width, cut_pos) = term_disp_width(
        bstr_splice(term_msg, start as i32, term_msg.len() as i32),
        term_w - ellipsis_width,
        usize::MAX,
    );
    if cut_pos == usize::MAX {
        return width;
    }
    let new_len = start + cut_pos;
    let rem = term_msg[new_len..].to_vec();
    *term_msg = term_msg[..new_len].to_vec();
    bstr_xappend(term_msg, &[b'.', b'.']);
    append_controls(term_msg, &rem);
    width + ellipsis_width
}

/// The loop of `append_terminal_line` over the text it cut off: of it, only
/// the newlines and the escape sequences stay.
fn append_controls(term_msg: &mut Vec<u8>, rem: &[u8]) {
    let mut rem = rem;
    while !rem.is_empty() {
        let (newline, rest) = bstr_eatstart0(rem, b"\n");
        if newline {
            bstr_xappend(term_msg, b"\n");
            rem = rest;
        } else {
            rem = bstr_cut(append_escape(term_msg, rem), 1);
        }
    }
}

/// The part of that loop that copies an escape sequence: the text from the
/// byte that ends the sequence, or `rem` if it starts with none.
fn append_escape<'a>(term_msg: &mut Vec<u8>, rem: &'a [u8]) -> &'a [u8] {
    let (escape, rest) = bstr_eatstart0(rem, b"\x1b[");
    if !escape {
        return rem;
    }
    bstr_xappend(term_msg, b"\x1b[");
    let end = escape_end(rest);
    bstr_xappend(term_msg, &rest[..end]);
    let rest = &rest[end..];
    bstr_xappend(term_msg, bstr_splice(rest, 0, 1));
    rest
}

/// The length of the parameters of the escape sequence that `s` continues.
fn escape_end(s: &[u8]) -> usize {
    let mut n = 0;
    while n < s.len() && !((s[n] >= b'@' && s[n] <= b'~') || s[n] == b'm') {
        n += 1;
    }
    n
}
