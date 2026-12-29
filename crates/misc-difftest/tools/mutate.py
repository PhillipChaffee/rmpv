#!/usr/bin/env python3
"""Checks that the differential tests notice a wrong port.

Usage (from the repository root): crates/misc-difftest/tools/mutate.py

Each entry plants one bug in crates/misc, runs the test named with it, and
expects that test to fail. The source file is restored afterwards. Exits
non-zero if a bug went unnoticed or the text to replace is no longer there.
"""
import subprocess
import sys

# (file, text to replace, replacement, test filter)
MUTATIONS = [
    ("cfloat.rs", "let tiny = !(carried && top == -1023);", "let tiny = true;", "clib::strtod"),
    ("cfloat.rs", "    if tail {\n        big_mul_add(&mut v, 10, 1);", "    if false {\n        big_mul_add(&mut v, 10, 1);",
     "clib::strtod"),
    ("cfloat.rs", "    let s = 4 * k + 68;", "    let s = 4 * k + 8;", "clib::strtod"),
    ("cfloat.rs", "    if n + e10 < -330 {", "    if n + e10 < -300 {", "clib::strtod"),
    ("cfloat.rs", "    if next > b'5' || (next == b'5' && (rest || odd)) {",
     "    if next > b'5' || (next == b'5' && rest) {", "vsnprintf_floats"),
    ("cfloat.rs", "        r.resize(count as usize, b'0');\n        exp += 1;", "        r.resize(count as usize, b'0');",
     "vsnprintf_floats"),
    ("cfloat.rs", "erange = overflow;", "erange = false;", "clib::strtod"),
    ("clib.rs", "scan_integer(s, base, true);", "scan_integer(s, base, false);", "bstrtoll"),
    ("clib.rs", "        if c1 == 0 {\n            return 0;\n        }\n        i += 1;\n    }\n    0\n}\n\n/// `strcasecmp`",
     "        i += 1;\n    }\n    0\n}\n\n/// `strcasecmp`", "bstrcasecmp"),
    ("bstr.rs", "end = if end as usize > s.len() {", "end = if end > s.len() as i32 {", "bstr_splice"),
    ("bstr.rs", "let end = bstr_cut(s, 0_usize.wrapping_sub(suffix.len()) as i32);",
     "let end = &s[s.len().saturating_sub(suffix.len())..];", "bstr_case_endswith"),
    ("bstr.rs", "if strchr(reject, s[i as usize]).is_some() {",
     "if s[i as usize] != 0 && strchr(reject, s[i as usize]).is_some() {", "bstrcspn"),
    ("bstr.rs", "    (res, s)\n}", "    (res, next)\n}", "bstr_decode_utf8"),
    ("common.rs", "if !num.is_empty() || c > 0x0010_ffff {", "if c > 0x0010_ffff {", "common_helpers"),
    ("json.rs", "if nsrci >= nsrcf {", "if nsrci > nsrcf {", "json_parse"),
    ("json.rs", "if indent == 0 {\n        bstr_xappend(b, bstr0(s));\n    } else {\n        write_json_str(b, s);\n    }",
     "write_json_str(b, s);", "json_write_pretty"),
    ("language.rs", "|| i <= 0\n", "|| i < 0\n", "mp_guess_lang_from_filename"),
    ("language.rs", "score = i32::MAX - idx;", "score = i32::MAX;", "mp_match_lang"),
    ("codepoint_width.rs", "        return (0, bstr_cut(s, 1), false);\n    }\n\n    *prev_pos = total - s.len();",
     "        *prev_pos = total - s.len();\n        return (0, bstr_cut(s, 1), false);\n    }\n\n    *prev_pos = total - s.len();",
     "term_disp_width"),
    ("io_utils.rs", "out[i] = digits[width - 1 - i];", "out[i] = digits[5 - i];", "mp_mkostemps"),
    ("io_utils.rs", "if res >= 0 || h.errno() != EEXIST {", "if res >= 0 {", "mp_mkostemps"),
    ("io_utils.rs", "        h.close(fd);\n        h.unlink(&tmp);\n", "        h.close(fd);\n",
     "mp_save_to_file_write_fails"),
    ("io_utils.rs", "    if written > 0 && ret == 0 {", "    if ret == 0 {", "mp_save_to_file_write_fails"),
    ("charset_conv.rs", " && !mp_charset_is_utf8(user_cp) {", " {", "small::charset_conv"),
    ("path_utils.rs", "    ok && mode & S_IFMT == S_IFDIR", "    ok", "cwd_and_normalize"),
    ("path_utils.rs", "        if h.errno() == ERANGE {", "        if h.errno() != ERANGE {", "cwd_and_normalize"),
    ("node.rs", "if is_map && strcmp(&l_a.keys[n], &l_b.keys[n]) != 0 {",
     "if false && is_map && strcmp(&l_a.keys[n], &l_b.keys[n]) != 0 {", "equal_mpv_node"),
    ("path_utils.rs", "let skip = len == 0 || (len == 1 && component[0] == b'.');", "let skip = len == 0;",
     "cwd_and_normalize"),
    ("path_utils.rs", "!path.is_empty() && strchr(MP_PATH_SEPARATORS, path[0]).is_some()",
     "!path.is_empty() && path[0] == b'/'", "fs::views"),
    ("natural_sort.rs", "let i1 = skip_zeros(name1, i1);", "", "mp_natural_sort_cmp"),
    ("hash.rs", "while msg.len() % 64 != 56 {", "while msg.len() % 64 != 55 {", "mp_hash_to_bstr"),
    ("cprintf.rs", "octal_marker: prec <= number_length && word != 0 && s.alt && base == 8,",
     "octal_marker: prec < number_length && word != 0 && s.alt && base == 8,", "vsnprintf"),
    ("cprintf.rs", "if s.prec == -1 || s.prec >= 6 {", "if s.prec == -1 || s.prec >= 5 {", "vsnprintf"),
    ("cprintf.rs", "} else if last_value & 1 == 1 || next_value & 7 != 0 {",
     "} else if next_value & 7 != 0 {", "vsnprintf_floats"),
    ("cprintf.rs", "if exp == p && exp_digits(magnitude, MAX_SIG_DIGITS).1 == p - 1 {",
     "if false {", "vsnprintf_floats"),
    ("cscanf.rs", "let got_sign = c == b'-' || c == b'+';", "let got_sign = c == b'-';",
     "vsscanf"),
    ("cscanf.rs", "} else if self.width != 0 && lower == Some(b'b') && (self.base == 2 || self.base == 0) {",
     "} else if self.width != 0 && lower == Some(b'b') && self.base == 2 {", "vsscanf"),
    ("cfloat.rs", "    if rem > half || (rem == half && (sticky || mant & 1 == 1)) {\n        mant += 1;\n    }\n    if top < -126 {",
     "    if rem > half || (rem == half && mant & 1 == 1) {\n        mant += 1;\n    }\n    if top < -126 {", "strtof"),
    ("dispatch.rs", "        if cur.mergeable && cur.key == item.key {", "        if cur.key == item.key {",
     "dispatch_sequences"),
    ("dispatch.rs", "    if queue.wakeup_fn.is_none() {\n        state.interrupted = true;\n    }",
     "    state.interrupted = true;", "dispatch_adjust_timeout"),
    ("thread_pool.rs", "        && num_threads < p.max_threads", "        && num_threads <= p.max_threads",
     "thread_pool_growth"),
    ("thread_tools.rs", "        ps.slaves.push(Arc::downgrade(slave));\n        retrigger_locked(new, &ps);",
     "        ps.slaves.push(Arc::downgrade(slave));", "mp_cancel_sequences"),
    ("thread_tools.rs", "    if let Some(pipe) = &state.wakeup_pipe {\n        // A full pipe",
     "    if let Some(pipe) = state.wakeup_pipe.as_ref().filter(|_| state.cb.is_none()) {\n        // A full pipe",
     "mp_cancel_sequences"),
]

ok = True
for name, old, new, test in MUTATIONS:
    path = "crates/misc/src/" + name
    source = open(path).read()
    if old not in source:
        print("MISSING   ", name, old[:50].replace("\n", " "))
        ok = False
        continue
    open(path, "w").write(source.replace(old, new, 1))
    try:
        run = subprocess.run(["cargo", "test", "-q", "-p", "rmpv-misc-difftest", "--release", "--", test],
                             capture_output=True, text=True)
    finally:
        open(path, "w").write(source)
    caught = run.returncode != 0 and "panicked" in run.stdout + run.stderr
    print("caught    " if caught else "NOT CAUGHT", name, test, "|", new[:50].replace("\n", " "))
    ok &= caught
sys.exit(0 if ok else 1)
