#!/usr/bin/env python3
"""Checks that the differential tests notice a wrong port.

Usage (from the repository root):
    crates/common-difftest/tools/mutate.py [FILE...]

Each entry plants one bug in crates/common, runs the test named with it, and
expects that test to fail. With FILE arguments (`tags.rs`), only the bugs in
those files are planted. The source file is restored afterwards. Exits
non-zero if a bug went unnoticed or the text to replace is no longer there.
"""
import subprocess
import sys
from pathlib import Path

ESCAPED = "common::mp_append_escaped_string"
MSG_SEQUENCES = "msg::sequences::sequences"

# (file, text to replace, replacement, test)
MUTATIONS = [
    # codecs.c
    ("codecs.rs", "decoder: bstrdup0(bstr0(decoder)),", "decoder: bstrdup0(bstr0(codec)),", "codecs::mp_add_decoder"),
    ("codecs.rs", "        Some(c) => strcmp(&entry.codec, c) != 0,", "        Some(c) => strcmp(&entry.decoder, c) != 0,",
     "codecs::add_new"),
    ("codecs.rs", "        None => b\"unknown\".to_vec(),", "        None => Vec::new(),", "codecs::mp_select_decoders"),
    ("codecs.rs", "        return true;\n    }\n    add_named", "        return false;\n    }\n    add_named",
     "codecs::mp_select_decoders"),
    ("codecs.rs", "    if !stop {", "    if stop {", "codecs::mp_select_decoders"),
    ("codecs.rs", "Some(&all.entries[n]), Some(codec));", "Some(&all.entries[n]), None);", "codecs::mp_select_decoders"),
    ("codecs.rs", "Some(&a.entries[n]), None);", "Some(&a.entries[0]), None);", "codecs::mp_append_decoders"),
    ("codecs.rs", "    if strcmp(&entry.decoder, &entry.codec) != 0 {", "    if true {", "codecs::mp_print_decoders"),
    ("codecs.rs", "    if list.entries.is_empty() {", "    if false {", "codecs::mp_print_decoders"),
    # msg.c
    ("msg/mod.rs", "    slash || rest.is_empty()", "    slash", "msg::match_mod"),
    ("msg/mod.rs", "    if level > max_level {\n        level = max_level;\n    }", "", MSG_SEQUENCES),
    ("msg/mod.rs", "            buffer_level = MSGL_DEBUG;", "            buffer_level = MSGL_V;", MSG_SEQUENCES),
    ("msg/mod.rs", "    if h.log_file().id != 0 {\n        level = max(level, MSGL_DEBUG);\n    }", "", "msg::update_loglevel"),
    ("msg/mod.rs", "if lev < -1 { -1 }", "if lev < 0 { 0 }", MSG_SEQUENCES),
    ("msg/mod.rs", "    if h.log_reload_counter_relaxed(log) != h.root_reload_counter_relaxed() {",
     "    if h.log_reload_counter_relaxed(log) == 0 {", MSG_SEQUENCES),
    ("msg/mod.rs", "    lev <= mp_msg_level(h, log)", "    lev < mp_msg_level(h, log)", MSG_SEQUENCES),
    ("msg/mod.rs", "    log.partial = Vec::new();", "", "msg::destroy_log"),
    ("msg/mod.rs", "    if !hidden && !prefix.is_empty() {", "    if !prefix.is_empty() {", MSG_SEQUENCES),
    ("msg/mod.rs", "    mp_msg_va(h, log, lev, format, args);",
     "    mp_msg_va(h, log, lev, format, &args[..args.len().min(1)]);", MSG_SEQUENCES),
    ("msg/mod.rs", "strcasecmp(s, &mp_log_levels(n))", "strcmp(s, &mp_log_levels(n))", "msg::mp_msg_find_level"),
    ("msg/mod.rs", "[10, 20, 30, 40, 0, 50, 60, 70, 0]", "[10, 20, 30, 40, 0, 50, 60, 70, 80]", "msg::mp_msg_find_level"),
    ("msg/terminal.rs", "    if root.force_stderr {\n        STDERR_FILENO",
     "    if !root.force_stderr {\n        STDERR_FILENO", "msg::outputs"),
    ("msg/terminal.rs", "        STDERR\n    } else {\n        STDOUT\n", "        STDOUT\n    } else {\n        STDERR\n", "msg::outputs"),
    ("msg/terminal.rs", "    let status_out = term_msg_fileno(root, MSGL_STATUS);\n    if msg_out != status_out && ",
     "    let status_out = 3 - msg_out;\n    if msg_out != status_out && ", "msg::outputs"),
    ("msg/terminal.rs", "        while i < root.status_lines {", "        while i <= root.status_lines {", "msg::prepare_prefix"),
    ("msg/terminal.rs", "max(0, root.blank_lines - term_lines)", "root.blank_lines - term_lines", "msg::prepare_prefix"),
    ("msg/terminal.rs", "    h.fprintf(fp, b\"\\n\", &[]);\n    h.terminal_unlock_output();",
     "    h.terminal_unlock_output();\n    h.fprintf(fp, b\"\\n\", &[]);", MSG_SEQUENCES),
    ("msg/terminal.rs", "    msg_flush_status_line(h, &mut root, clear);",
     "    msg_flush_status_line(h, &mut root, !clear);", MSG_SEQUENCES),
    ("msg/terminal.rs", "        h.terminal_unlock_output();\n        h.root_unlock(root);",
     "        h.root_unlock(root);\n        h.terminal_unlock_output();", MSG_SEQUENCES),
    ("msg/terminal.rs", "    let r = root.status_lines > 0;", "    let r = root.blank_lines > 0;", MSG_SEQUENCES),
    ("msg/terminal.rs", "    if c == 15 {", "    if c == 16 {", "msg::colors"),
    ("msg/terminal.rs", "[9, 1, 3, -1, -1, 2, 4, 8]", "[9, 1, 3, -1, -1, 2, 5, 8]", "msg::colors"),
    ("msg/terminal.rs", "prefix[i] as i8 as u32", "prefix[i] as u32", "msg::pretty_print_module"),
    ("msg/terminal.rs", "    !h.terminal_in_background()", "    true", "msg::test_terminal_level"),
    ("msg/terminal.rs", "    let ellipsis_width = 2;", "    let ellipsis_width = 3;", "msg::append_terminal_line"),
    ("msg/terminal.rs", "    bstr_xappend(term_msg, bstr_splice(rest, 0, 1));", "", "msg::append_terminal_line"),
    ("msg/output.rs", "    if lev == MSGL_STATS && root", "    if root", "msg::dump_stats"),
    ("msg/output.rs", "    (line_w + term_w - 1) / term_w", "    line_w / term_w + 1", "msg::write_term_msg"),
    ("msg/output.rs", "    if tmp.is_empty() && lev != MSGL_STATUS {", "    if tmp.is_empty() {", "msg::write_term_msg"),
    ("msg/output.rs", "c1 != 0x91 && c1 != 0x92", "c1 != 0x92", "msg::mp_msg_sanitize"),
    ("msg/output.rs", "    while n <= 4 && n <= s.len() {", "    while n <= 3 && n <= s.len() {", "msg::utf8_tail_start"),
    ("msg/output.rs", "    let sanitized = utf8_tail_start(&buffer);", "    let sanitized = buffer.len();", MSG_SEQUENCES),
    ("msg/output.rs", "        h.fflush(stream);\n        h.terminal_unlock_output();",
     "        h.terminal_unlock_output();\n        h.fflush(stream);", MSG_SEQUENCES),
    ("msg/rings.rs", "    buffer.entry0 = (buffer.entry0 + 1) % buffer.capacity;", "    buffer.entry0 += 1;", "msg::log_buffer"),
    ("msg/rings.rs", "    let full = state.num_entries == state.capacity;",
     "    let full = state.num_entries + 1 == state.capacity;", "msg::full_log_file_buffer"),
    ("msg/rings.rs", "    while active && log_buffer_full(h, buffer.buffer) {",
     "    if active && log_buffer_full(h, buffer.buffer) {", "msg::full_log_file_buffer"),
    ("msg/rings.rs", "    h.buffer_unlock(buffer.buffer, state);\n    if wakeup {\n        call_wakeup_cb(h, buffer.wakeup_cb);\n    }",
     "    if wakeup {\n        call_wakeup_cb(h, buffer.wakeup_cb);\n    }\n    h.buffer_unlock(buffer.buffer, state);", MSG_SEQUENCES),
    ("msg/rings.rs", "            root.buffers[n].wakeup_cb = wakeup_cb;",
     "            let _ = (n, wakeup_cb);", "msg::early_buffer_taken_over"),
    ("msg/rings.rs", "            buffer.dropped += 1;\n        }\n        i -= 1;", "        }\n        i -= 1;", "msg::log_buffer"),
    ("msg/rings.rs", "    state.silent = silent;", "    state.silent = !silent;", "msg::log_buffer"),
    ("msg/rings.rs", "    h.buffer_free(buffer);\n    h.root_reload_counter_add(1);", "    h.buffer_free(buffer);", MSG_SEQUENCES),
    ("msg/rings.rs", "    if buffer.silent || buffer", "    if buffer", "msg::log_buffer"),
    ("msg/rings.rs", "        level: MSGL_FATAL,", "        level: 1,", "msg::log_buffer"),
    ("msg/control.rs", "    h.root_reload_counter_init(1);", "    h.root_reload_counter_init(0);", MSG_SEQUENCES),
    ("msg/control.rs", "                let active = h.log_file_lock();\n                h.log_file_wakeup_broadcast();",
     "                h.log_file_wakeup_broadcast();\n                let active = h.log_file_lock();", "msg::log_file_thread"),
    ("msg/control.rs", "                h.fflush(log_file);\n", "", "msg::log_file_thread"),
    ("msg/control.rs", "    let active = h.log_file_lock();\n    h.log_file_wakeup_broadcast();\n    h.log_file_unlock(active);",
     "    let active = h.log_file_lock();\n    h.log_file_unlock(active);\n    h.log_file_wakeup_broadcast();", MSG_SEQUENCES),
    ("msg/control.rs", "    h.log_file_unlock(false);\n    if wait_terminate {",
     "    h.log_file_unlock(wait_terminate);\n    if wait_terminate {", MSG_SEQUENCES),
    ("msg/control.rs", "    *current_path = if new_path.is_empty() {\n        None\n    } else {\n        Some(new_path)\n    };",
     "    *current_path = Some(new_path);", "msg::check_new_path"),
    ("msg/control.rs", "        h.set_log_file_thread_active(false);\n", "", MSG_SEQUENCES),
    ("msg/control.rs", "    root.color[fd as usize] = msg_color && tty;", "    root.color[fd as usize] = msg_color;", MSG_SEQUENCES),
    ("msg/control.rs", "    root.force_stderr = force_stderr;", "    root.force_stderr = !force_stderr;", MSG_SEQUENCES),
    ("msg/control.rs", "    h.log_file().id != 0\n}", "    h.log_file().id > 3\n}", MSG_SEQUENCES),
    ("msg/control.rs", "    mp_msg_log_buffer_destroy(h, early_buffer);\n    mp_msg_log_buffer_destroy(h, early_filebuffer);",
     "    mp_msg_log_buffer_destroy(h, early_filebuffer);\n    mp_msg_log_buffer_destroy(h, early_buffer);", MSG_SEQUENCES),
    ("msg/control.rs", "    if enable == old.is_some() {", "    if enable != old.is_some() {", MSG_SEQUENCES),
    ("msg/control.rs", "        EARLY_FILE_BUF,\n        MP", "        EARLY_TERM_BUF,\n        MP", MSG_SEQUENCES),
    ("real/logger.rs", "        if let Ok(text) = vsnprintf(format, args) {", "        if let Ok(text) = vsnprintf(format, &args[..1]) {",
     "msg::files::threads_and_files"),
    # tags.c
    ("tags.rs", "    mp_tags_set_bstr(t, bstr0(key), bstr0(value));", "    mp_tags_set_bstr(t, key, value);",
     "tags::mp_tags_set"),
    ("tags.rs", "            return;\n        }\n        n += 1;\n    }\n    t.keys.push", "        }\n        n += 1;\n    }\n    t.keys.push",
     "tags::mp_tags_set"),
    ("tags.rs", "            t.values[n] = bstrto0(value);", "            t.values[n] = value.to_vec();", "tags::mp_tags_set"),
    ("tags.rs", "    mp_tags_remove_bstr(t, bstr0(key));", "    mp_tags_remove_bstr(t, key);", "tags::mp_tags_remove"),
    ("tags.rs", "            t.values = remove_at(&t.values, n);\n        }\n        n += 1;",
     "            t.values = remove_at(&t.values, n);\n        } else {\n            n += 1;\n        }", "tags::mp_tags_remove"),
    ("tags.rs", "    mp_tags_get_bstr(t, bstr0(key))", "    mp_tags_get_bstr(t, key)", "tags::mp_tags_get"),
    ("tags.rs", "    while n < t.keys.len() && bstrcasecmp0(key, &t.keys[n]) != 0 {",
     "    while n < t.keys.len() && key != t.keys[n].as_slice() {", "tags::mp_tags_get"),
    ("tags.rs", "    t.keys = Vec::new();\n    t.values = Vec::new();", "", "tags::mp_tags_whole"),
    ("tags.rs", "    mp_tags_replace(&mut new, t);", "    mp_tags_merge(&mut new, t);", "tags::mp_tags_whole"),
    ("tags.rs", "        dst.values.push(bstrdup0(bstr0(&src.values[n])));", "        dst.values.push(bstrdup0(bstr0(&src.keys[n])));",
     "tags::mp_tags_whole"),
    ("tags.rs", "const SKEY_SIZE: usize = 320;", "const SKEY_SIZE: usize = 321;", "tags::mp_tags_filtered"),
    ("tags.rs", "        keylen as i32 + 1\n", "        keylen as i32\n", "tags::mp_tags_filtered"),
    ("tags.rs", "&found[keylen - 1..]", "&found[keylen..]", "tags::mp_tags_filtered"),
    ("tags.rs", "            CArg::Str(Some(key)),", "            CArg::Str(Some(found)),", "tags::mp_tags_filtered"),
    ("tags.rs", "        mp_tags_set_str(t, &src.keys[n], &src.values[n]);", "        mp_tags_set_str(t, &src.keys[0], &src.values[n]);",
     "tags::mp_tags_whole"),
    ("tags.rs", "Some(i), AV_DICT_IGNORE_SUFFIX);", "Some(i + 1), AV_DICT_IGNORE_SUFFIX);", "tags::mp_tags_from_av_dictionary"),
    ("tags.rs", "    av_dict_free(av_dict_ptr);", "", "tags::mp_tags_from_av_dictionary"),
    # libavutil
    ("avutil.rs", "        return s == key;", "        return mp_toupper(s) == mp_toupper(key);", "avutil::av_dict_get_c"),
    ("avutil.rs", "(at(s, j) == 0 || flags & AV_DICT_IGNORE_SUFFIX != 0)", "(at(s, j) == 0)", "avutil::av_dict_get_c"),
    ("avutil.rs", "    let k = if za > zb { zb } else { za };", "    let k = za;", "common::mp_gcd"),
    ("avutil.rs", "    if a == 0 {\n        return b;", "    if a == 0 {\n        return llabs(b);", "common::mp_gcd"),
    ("real/avutil.rs", "text.len() < errbuf_size =>", "text.len() <= errbuf_size =>", "avutil::av_strerror"),
    ("real/avutil.rs", "        None => -EINVAL,", "        None => 0,", "avutil::av_strerror"),
    # operations on a double
    ("cdouble.rs", "(rest == half && down & 1 == 1)", "rest == half", "cdouble::double_arithmetic"),
    ("cdouble.rs", "    if q < -1074 {\n        q = -1074;\n    }", "", "cdouble::double_arithmetic"),
    ("cdouble.rs", "    if d > 54 {", "    if d > 53 {", "cdouble::double_arithmetic"),
    ("cdouble.rs", "        quotient |= 1;", "", "cdouble::double_arithmetic"),
    ("cdouble.rs", "    if double_is_nan(b) {\n        return double_add(a, b);\n    }", "", "cdouble::double_arithmetic"),
    ("cdouble.rs", "        return i64::MIN;", "        return 0;", "cdouble::double_and_integer"),
    ("cdouble.rs", "    with_sign(a, shift_round(mantissa(a) as u128, (-e) as u32) as u64)",
     "    with_sign(a, mantissa(a) >> (-e) as u32)", "cdouble::double_and_integer"),
    ("cdouble.rs", "    if is_zero(a) && is_zero(b) {\n        return false;\n    }", "", "cdouble::double_signs_and_order"),
    # common.c
    ("common.rs", " || !double_lt(double_abs(time), TWO_POW_63) {", " {", "common::mp_format_time_fmt"),
    ("common.rs", "    let time = double_abs(time);", "", "common::mp_format_time_fmt"),
    ("common.rs", "    if ms >= 1000 {", "    if ms > 1000 {", "common::mp_format_time_fmt"),
    ("common.rs", "            b\"%s%lld\",\n            &[CArg::Str(Some(t.sign)), CArg::Long(t.itime)],",
     "            b\"%s%lld\",\n            &[CArg::Str(Some(t.sign)), CArg::Long(t.s)],", "common::mp_format_time_fmt"),
    ("common.rs", "        _ => return false,", "        _ => {}", "common::mp_format_time_fmt"),
    ("common.rs", "b\"%H:%M:%S.%T\"", "b\"%H:%M:%S:%T\"", "common::mp_format_time"),
    ("common.rs", "        if s[pos] == b'.' {\n            len -= 1;\n        }", "", "common::mp_format_double"),
    ("common.rs", "b\"%+.*f\"", "b\"% .*f\"", "common::mp_format_double"),
    ("common.rs", "    rc.x1 = max(rc.x1, rc2.x1);", "    rc.x1 = min(rc.x1, rc2.x1);", "common::mp_rect_pairs"),
    ("common.rs", "    rc.x1 > rc.x0 && rc.y1 > rc.y0", "    rc.x1 >= rc.x0 && rc.y1 > rc.y0", "common::mp_rect_pairs"),
    ("common.rs", " && rc1.x1 == rc2.x1 && ", " && ", "common::mp_rect_pairs"),
    ("common.rs", "    if rc1.x1 > rc.x1 {", "    if rc1.x1 >= rc.x1 {", "common::mp_rect_pairs"),
    ("common.rs", "    rc.x0 <= x && x < rc.x1", "    rc.x0 <= x && x <= rc.x1", "common::mp_rect_points"),
    ("common.rs", "    let mut rotation = rotation % 360;", "    let mut rotation = rotation;", "common::mp_rect_points"),
    ("common.rs", "        rc.y1 = h - rc.y1;", "        rc.y1 = w - rc.y1;", "common::mp_rect_points"),
    ("common.rs", "vsnprintf(&mut str[len..], size - len, format, args)", "vsnprintf(str, size, format, args)",
     "common::mp_snprintf_cat"),
    ("clib.rs", "    while n < text.len() && n < size - 1 {", "    while n < text.len() && n < size - 1 && text[n] != 0 {",
     "common::mp_tprintf_buf"),
    ("clib.rs", "    if size == 0 {\n        return;", "    if size < 2 {\n        return;", "common::mp_tprintf_buf"),
    ("common.rs", "        return (false, owned_or_null(null, buf), src);", "        return (false, owned_or_null(null, buf), t);", ESCAPED),
    ("common.rs", "        return (true, BstrDst::View(t), rest);", "        return (true, BstrDst::Owned(t.to_vec()), rest);", ESCAPED),
    ("common.rs", "        BstrDst::View(v) if v.is_empty() => BstrDst::Null,", "", ESCAPED),
    ("common.rs", "    let null = was_null && buf.is_empty();", "    let null = buf.is_empty();", ESCAPED),
    ("common.rs", "    h.av_strerror(-errnum, buf, buf_size);", "    h.av_strerror(errnum, buf, buf_size);", "common::mp_strerror_buf"),
    ("common.rs", " || val == b'_' || val == b' ' {", " || val == b'_' {", "common::mp_tag_str_buf"),
    ("common.rs", "b\"[%d]\"", "b\"[%x]\"", "common::mp_tag_str_buf"),
    ("common.rs", "        r.push(bstr0(&s[n]).to_vec());", "        r.push(s[n].clone());", "common::mp_dup_str_array"),
    ("common.rs", "    (x as i64 * (y as i64 / av_gcd(x as i64, y as i64))) as i32", "    (x as i64 * y as i64) as i32", "common::mp_gcd"),
]


def caught(path: Path, old: str, new: str, test: str) -> bool:
    """Plant one bug and say whether `test` fails with it."""
    source = path.read_text(encoding="utf-8")
    if old not in source:
        print("MISSING   ", path.name, old[:50].replace("\n", " "))
        return False
    path.write_text(source.replace(old, new, 1), encoding="utf-8")
    try:
        run = subprocess.run(
            ["cargo", "test", "-q", "-j2", "-p", "rmpv-common-difftest", "--release", "--", "--exact", test],
            capture_output=True, text=True, check=False)
    finally:
        path.write_text(source, encoding="utf-8")
    found = run.returncode != 0 and "panicked" in run.stdout + run.stderr
    print("caught    " if found else "NOT CAUGHT", path.name, test, "|", (new or "(removed) " + old)[:60].replace("\n", " "))
    return found


FILES = sys.argv[1:]
results = [
    caught(Path("crates/common/src") / name, old, new, test)
    for name, old, new, test in MUTATIONS
    if not FILES or name in FILES
]
print(f"{sum(results)} of {len(results)} planted bugs caught")
sys.exit(0 if all(results) else 1)
