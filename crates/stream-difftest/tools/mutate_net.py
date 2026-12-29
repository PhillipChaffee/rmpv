#!/usr/bin/env python3
"""Checks that the differential tests of network.c and cookies.c notice a wrong port.

Usage (from the repository root): crates/stream-difftest/tools/mutate_net.py [TEXT...]

With arguments, only the entries whose text to replace contains one of them run.

Each entry plants one bug in crates/stream, runs the test named with it, and
expects that test to fail. The source file is restored afterwards. Exits
non-zero if a bug went unnoticed or the text to replace is no longer there.
"""
import subprocess
import sys

# (file, text to replace, replacement, test binary, test filter)
ONLY = sys.argv[1:]
MUTATIONS = [
    ("network.rs", "if mi > 0 {", "if mi >= 0 {", "network", "mp_icy_add_header"),
    ("network.rs", "    let val = bstr_strip(val);\n\n    if bstrcasecmp0(name, b\"Icy-MetaInt\")",
     "    if bstrcasecmp0(name, b\"Icy-MetaInt\")", "network", "mp_icy_add_header"),
    ("network.rs", "put(&mut t, b\": \");", "put(&mut t, b\":\");", "network", "mp_icy_add_header"),
    ("network.rs", "    if i.data_read == i.metaint {", "    if i.data_read >= i.metaint {", "network",
     "mp_icy_process"),
    ("network.rs", "    write_cb.call(ctx, &buf[pos..pos + take]);",
     "    if take != 0 {\n        write_cb.call(ctx, &buf[pos..pos + take]);\n    }", "network", "mp_icy_process"),
    ("network.rs", "        i.meta_pos = 0;\n        i.state = IcyState::Meta;", "        i.state = IcyState::Meta;",
     "network", "mp_icy_process"),
    ("network.rs", "        i.meta_buf[i.meta_pos] = 0;\n", "", "network", "mp_icy_process"),
    ("network.rs", "        i.packet = Vec::new();\n        // `bstr_xappend_asprintf",
     "        // `bstr_xappend_asprintf", "network", "mp_icy_process"),
    ("network.rs", "    i.headers = Vec::new();\n", "", "network", "mp_icy_process"),
    ("network.rs", "    i.dirty = false;\n    mp_parse_icy_metadata", "    mp_parse_icy_metadata", "network",
     "mp_icy_process"),
    ("network.rs", "let line = bstr_strip_linebreaks(line);", "let line = bstr_strip(line);", "network",
     "mp_parse_icy_metadata"),
    ("network.rs", "let conv = if mp_charset_is_utf8(charset) {", "let conv = if false {", "network",
     "mp_parse_icy_metadata"),
    ("network.rs", "let end = bstr_find(packet, bstr0(b\"';\"));", "let end = bstr_find(packet, bstr0(b\"'\"));",
     "network", "mp_parse_icy_metadata"),
    ("network.rs", "    let charset = mp_charset_guess(text, cp, 0);\n    mp_iconv_to_utf8(text, charset, 0)",
     "    mp_iconv_to_utf8(text, cp, 8)", "network", "header_to_utf8"),
    ("network.rs", "if url[i as usize] != b'%' || i > len - 3 {", "if url[i as usize] != b'%' || i > len - 2 {",
     "network", "mp_parse_content_disposition"),
    ("network.rs", "        return 10 + (c - b'a') as i32;", "        return (c - b'a') as i32;", "network",
     "mp_parse_content_disposition"),
    ("network.rs", "        semi = bstrchr(rest, b';' as i32);", "        semi = bstrchr(value, b';' as i32);",
     "network", "mp_parse_content_disposition"),
    ("network.rs", "    let decoded = bstr0(&unescaped);", "    let decoded = unescaped.as_slice();", "network",
     "mp_parse_content_disposition"),
    ("network.rs", "    if name.is_empty() && !plain.is_empty() {", "    if !plain.is_empty() {", "network",
     "mp_parse_content_disposition"),
    ("network.rs", "let sep = if slash > backslash { slash } else { backslash };", "let sep = slash;", "network",
     "mp_parse_content_disposition"),
    ("network.rs", "if eq < 0 || (semi >= 0 && semi < eq) {", "if eq < 0 {", "network",
     "mp_parse_content_disposition"),
    ("network.rs", "tls_verify: false,", "tls_verify: true,", "network", "mp_network_conf"),
    ("tags.rs", "if bstrcasecmp0(key, &t.keys[n]) == 0 {", "if key == t.keys[n].as_slice() {", "network",
     "mp_tags_set_bstr"),
    ("tags.rs", "            t.values[n] = bstrto0(value);", "            t.values[n] = value.to_vec();", "network",
     "mp_parse_icy_metadata"),
    ("cookies.rs", "    c as i8 > 31", "    c > 31", "cookies", "col_dup"),
    ("cookies.rs", "        if cstr_at(data, ptr - 1) != 9 {", "        if cstr_at(data, ptr - 1) != 9 && cstr_at(data, ptr - 1) != 10 {",
     "cookies", "parse_line"),
    ("cookies.rs", "        if cstr_at(data, ptr) == 0 {\n            return (0, ptr, cols);",
     "        if cstr_at(data, ptr) == 0 {\n            return (0, ptr + 1, cols);", "cookies", "parse_line"),
    ("cookies.rs", "secure: i32::from(flag == b't' || flag == b'T'),", "secure: i32::from(flag == b't'),", "cookies",
     "load_cookies_from_data"),
    ("cookies.rs", "name: col_dup(&data[cols[5]..]),", "name: col_dup(&data[cols[4]..]),", "cookies",
     "load_cookies_from_data"),
    ("cookies.rs", "    while n > 0 {\n        n -= 1;\n        let cookie = &list[n];",
     "    while n > 0 {\n        n -= 1;\n        let cookie = &list[list.len() - 1 - n];", "cookies", "cookies_lavf_list"),
    ("cookies.rs", "put(&mut t, b\"; path=\");", "put(&mut t, b\";path=\");", "cookies", "cookies_lavf_list"),
    ("cookies.rs", "    if data.len() > MAX_FILE_SIZE {", "    if data.len() >= MAX_FILE_SIZE {", "cookies", "cookies_lavf"),
    ("cookies.rs", "    match read_cookie_file(cstr(filename)) {", "    match read_cookie_file(filename) {", "cookies",
     "cookies_lavf"),
]

ok = True
for name, old, new, binary, test in MUTATIONS:
    if ONLY and not any(o in old for o in ONLY):
        continue
    path = "crates/stream/src/" + name
    source = open(path).read()
    if old not in source:
        print("MISSING   ", name, old[:50].replace("\n", " "))
        ok = False
        continue
    open(path, "w").write(source.replace(old, new, 1))
    try:
        run = subprocess.run(["cargo", "test", "-q", "-j2", "-p", "rmpv-stream-difftest", "--release", "--test", binary,
                              "--", "--exact", test], capture_output=True, text=True)
    finally:
        open(path, "w").write(source)
    caught = run.returncode != 0 and "panicked" in run.stdout + run.stderr
    print("caught    " if caught else "NOT CAUGHT", name, test, "|", new[:50].replace("\n", " "))
    ok &= caught
sys.exit(0 if ok else 1)
