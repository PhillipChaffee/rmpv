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
IN_PLAYLIST = "playlist::playlist_get_first_in_playlist"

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
    # playlist.c, with the qsort and the URL function it calls
    ("playlist.rs", "        original_index: -1,", "        original_index: 0,", "playlist::playlist_entry_new"),
    ("playlist.rs", "mp_normalize_path(h, &local_filename)", "local_filename", "playlist::playlist_entry_new"),
    ("playlist.rs", "    playlist_insert_at(w, pl, e, None);", "    playlist_insert_at(w, pl, e, playlist_get_last(w, pl));",
     "playlist::playlist_entry_new"),
    ("file_url.rs", "|| i > len - 3", "|| i >= len - 3", "playlist::mp_file_url_to_filename"),
    ("file_url.rs", "    if bstrcasecmp0(proto, b\"file\") != 0 {", "    if proto != b\"file\" {", "playlist::mp_file_url_to_filename"),
    ("playlist.rs", "        value: bstrdup(value),", "        value: bstrdup0(value),", "playlist::playlist_params"),
    ("playlist.rs", "        playlist_entry_add_param(w, e, &params[n].name,", "        playlist_entry_add_param(w, e, &params[0].name,",
     "playlist::playlist_params"),
    ("playlist.rs", "        entry_mut(w, e).params = Vec::new();\n", "", "playlist::playlist_params"),
    ("playlist.rs", "    let end = if end < 0 || end > num { num } else { end };", "    let end = if end <= 0 || end > num { num } else { end };",
     "playlist::playlist_update_indexes"),
    ("playlist.rs", "    let start = if start > 0 { start } else { 0 };", "    let start = if start < 0 { num } else { start };",
     "playlist::playlist_update_indexes"),
    ("playlist.rs", "    playlist_update_indexes(w, pl, index, num);", "", "playlist::playlist_insert_and_move"),
    ("playlist.rs", "    list.id_alloc = list.id_alloc.wrapping_add(1);\n    let id = list.id_alloc;\n\n",
     "    let id = list.id_alloc;\n    list.id_alloc = list.id_alloc.wrapping_add(1);\n\n", "playlist::playlist_insert_and_move"),
    ("playlist.rs", "    if entry.reserved < 0 {", "    if entry.reserved <= 0 {", "playlist::playlist_entry_unref"),
    ("playlist.rs", "        list.current_was_replaced = true;", "", "playlist::playlist_remove"),
    ("playlist.rs", "playlist_entry_get_rel(w, entry, 1);", "playlist_entry_get_rel(w, entry, -1);", "playlist::playlist_remove"),
    ("playlist.rs", "    e.removed = true;", "", "playlist::playlist_remove"),
    ("playlist.rs", "    list.playlist_dir = None;", "", "playlist::playlist_remove"),
    ("playlist.rs", "    if !same_entry(Some(e), list_ref(w, pl).current) {", "    if n != 0 {", "playlist::playlist_remove"),
    ("playlist.rs", "    if old_index >= index {", "    if old_index < index {", "playlist::playlist_insert_and_move"),
    ("playlist.rs", "low - 1, high + 1);", "low + 1, high + 1);", "playlist::playlist_insert_and_move"),
    ("playlist.rs", "= Some(bstrdup0(path));", "= Some(path.to_vec());", "playlist::playlist_set_on_all"),
    ("playlist.rs", "    while n < num - 1 {\n        let j", "    while n < num {\n        let j", "playlist::playlist_shuffle"),
    ("playlist.rs", "        entry_mut(w, e).original_index = n as i32;", "", "playlist::playlist_shuffle"),
    ("playlist.rs", "    if ea.original_index >= 0 && ea", "    if ea.original_index >= 0 && eb.original_index >= 0 && ea",
     "playlist::playlist_shuffle"),
    ("playlist.rs", "    qsort(&mut entries, w);", "    entries.sort_by(|&a, &b| cmp_unshuffle(w, a, b).cmp(&0));", "playlist::playlist_shuffle"),
    ("clib.rs", "compar.compar(b[b1], b[b2]) <= 0", "compar.compar(b[b1], b[b2]) < 0", "clib::qsort"),
    ("clib.rs", "compar.compar(b[b1], b[b2]) <= 0", "compar.compar(b[b2], b[b1]) >= 0", "clib::qsort"),
    ("clib.rs", "    let n1 = n / 2;", "    let n1 = n.div_ceil(2);", "clib::qsort"),
    ("playlist.rs", "        Some(list.entries[0])", "        Some(list.entries[list.entries.len() - 1])", "playlist::playlist_places"),
    ("playlist.rs", "        Some(list.entries[list.entries.len() - 1])", "        Some(list.entries[0])", "playlist::playlist_places"),
    ("playlist.rs", "        if !list.playlist_started && direction > 0 {", "        if direction > 0 {", "playlist::playlist_places"),
    ("playlist.rs", "    if list.current_was_replaced {\n        Some(current)", "    if false {\n        Some(current)", "playlist::playlist_places"),
    ("playlist.rs", "entry_ref(w, e).pl_index + direction)", "entry_ref(w, e).pl_index + 1)", "playlist::playlist_places"),
    ("playlist.rs", "        Some(e) if is_in(w, e, pl) =>", "        Some(e) =>", "playlist::playlist_places"),
    ("playlist.rs", "    num_entries(w, pl)\n}\n\n/// `playlist_entry_from_index`.", "    num_entries(w, pl) + 1\n}\n\n/// `playlist_entry_from_index`.",
     "playlist::playlist_places"),
    ("playlist.rs", "index < num_entries(w, pl) {", "index <= num_entries(w, pl) {", "playlist::playlist_places"),
    ("playlist.rs", "            Some(path) => playlist_get_first_in_same_playlist(w, entry, path),", "            Some(_) => entry,", IN_PLAYLIST),
    ("playlist.rs", "            Some(e) => playlist_entry_get_rel(w, e, direction),", "            Some(_) => None,", IN_PLAYLIST),
    ("playlist.rs", "    mp_path_strip_trailing_separator(&mut stripped);", "", IN_PLAYLIST),
    ("playlist.rs", "            first = p;\n", "            return Some(p);\n", IN_PLAYLIST),
    ("playlist.rs", "        entry_mut(w, e).stream_flags = flags;", "        entry_mut(w, e).stream_flags |= flags;", "playlist::playlist_set_on_all"),
    ("playlist.rs", "    list.playlist_started = playlist_started;", "", "playlist::playlist_transfer"),
    ("playlist.rs", "        list[n + c] = list[n];", "", "playlist::playlist_transfer"),
    ("playlist.rs", "            add_at += 1;", "", "playlist::playlist_transfer"),
    ("playlist.rs", "    playlist_transfer_entries_to(w, pl, num, source_pl)", "    playlist_transfer_entries_to(w, pl, 0, source_pl)", "playlist::playlist_transfer"),
    ("playlist.rs", "    h.demux_free(w, d);\n    report_parsed(h, w, log, ret);", "    report_parsed(h, w, log, ret);\n    h.demux_free(w, d);",
     "playlist::playlist_parse_file"),
    ("playlist.rs", "        h.mp_log_free(log);\n        return None;", "        return None;", "playlist::playlist_parse_file"),
    ("playlist.rs", "strcmp(filetype, b\"hls\") == 0", "filetype.starts_with(b\"hls\")", "playlist::playlist_parse_file"),
    ("playlist.rs", "same_path(&e.filename, &e.playlist_path)", "e.filename.is_some()", "playlist::playlist_set_on_all"),
    ("playlist.rs", "    assert!(add_at <= num);", "    add_at = if add_at > num { num } else { add_at };", "playlist::playlist_asserts"),
    ("playlist.rs", "        None => unreachable!(\"the C reads through a NULL current\"),", "        None => &None,", "playlist::playlist_asserts"),
    # stats.c, with the function of m_option.c it calls
    ("stats.rs", "    assert!(base.list.is_empty());\n", "", "stats::stats_asserts"),
    ("stats.rs", "    h.mp_mutex_destroy(base.lock);", "", "stats::stats_global"),
    ("stats.rs", "    assert!(slot.is_none());\n", "", "stats::stats_asserts"),
    ("stats.rs", "const TEXT_SIZE: usize = 80;", "const TEXT_SIZE: usize = 81;", "stats::stats_entries"),
    ("stats.rs", "b\"%s/%s\", &args);\n            node", "b\"%s-%s\", &args);\n            node", "stats::stats_entries"),
    ("stats.rs", "        &entry_ref(base, e2).full_name,\n    )", "        &entry_ref(base, e2).name,\n    )", "stats::stats_entries"),
    ("stats.rs", "    base.active = true;", "", "stats::stats_global_query"),
    ("stats.rs", "    qsort(&mut entries, base);", "", "stats::stats_global_query"),
    ("stats.rs", "    if double_lt(ZERO, t) {", "    if !double_lt(t, ZERO) {", "stats::stats_global_query"),
    ("stats.rs", "double_lt(TWO_THOUSAND, t_ms)", "!double_lt(t_ms, TWO_THOUSAND)", "stats::stats_global_query"),
    ("stats.rs", "            StatValType::ThreadCpuTime => {}\n", "", "stats::stats_global_query"),
    ("stats.rs", "    base.last_time = now;", "", "stats::stats_global_query"),
    ("stats.rs", "        e.time_start_ns = now;\n", "", "stats::stats_global_query"),
    ("stats.rs", "    if e.cpu_start_ns >= 0 {\n        let text = fmt_t(t_cpu", "    if e.cpu_start_ns > 0 {\n        let text = fmt_t(t_cpu",
     "stats::stats_global_query"),
    ("stats.rs", "    if e.cpu_start_ns == 0 {\n        e.cpu_start_ns = t;\n    }\n", "", "stats::stats_global_query"),
    ("stats.rs", "            e.val_d = ZERO;", "", "stats::stats_global_query"),
    ("stats.rs", "    list_remove(base, ctx);\n    base.entries = Vec::new();", "    list_remove(base, ctx);", "stats::stats_ctx"),
    ("stats.rs", "        if other.id != ctx.id {", "        if other.id == ctx.id {", "stats::stats_ctx"),
    ("stats.rs", "    base.list.push(ctx);\n    base.entries = Vec::new();", "    base.list.push(ctx);", "stats::stats_ctx"),
    ("stats.rs", "strlen(name) < NAME_SIZE", "strlen(name) <= NAME_SIZE", "stats::stats_asserts"),
    ("stats.rs", "        thread_id: MpThreadId { id: 0 },\n    });\n    base.entries = Vec::new();", "        thread_id: MpThreadId { id: 0 },\n    });",
     "stats::stats_entries"),
    ("stats.rs", "    e.val_d = val;", "    e.val_d = double_add(e.val_d, val);", "stats::stats_values"),
    ("stats.rs", "name, val, StatValType::Static);", "name, val, StatValType::StaticSize);", "stats::stats_values"),
    ("stats.rs", "name, val, StatValType::StaticSize);", "name, val, StatValType::Static);", "stats::stats_values"),
    ("stats.rs", "double_add(e.val_d, ONE)", "double_add(e.val_d, HUNDRED)", "stats::stats_values"),
    ("stats.rs", "b\"start %s\"", "b\"begin %s\"", "stats::stats_time"),
    ("stats.rs", "    let cpu_start_ns = h.mp_thread_cpu_time_ns(thread_id);\n    let time_start_ns = h.mp_time_ns();\n",
     "    let time_start_ns = h.mp_time_ns();\n    let cpu_start_ns = h.mp_thread_cpu_time_ns(thread_id);\n", "stats::stats_time"),
    ("stats.rs", "        StatValType::Time if e.time_start_ns != 0 =>", "        StatValType::Time =>", "stats::stats_time"),
    ("stats.rs", "    e.time_start_ns = 0;\n}", "}", "stats::stats_time"),
    ("stats.rs", "    e.thread_id = thread_id;\n    h.mp", "    h.mp", "stats::stats_threads"),
    ("stats.rs", "name, StatValType::ThreadCpuTime);", "name, StatValType::Time);", "stats::stats_threads"),
    ("stats.rs", "name, StatValType::Unset);", "name, StatValType::ThreadCpuTime);", "stats::stats_threads"),
    ("m_option.rs", "    if size < 1024 * 1024 {", "    if size <= 1024 * 1024 {", "stats::format_file_size"),
    ("m_option.rs", "b\"%.0f B\"", "b\"%.1f B\"", "stats::format_file_size"),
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
