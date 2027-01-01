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

# (file, text to replace, replacement, test)
MUTATIONS = [
    # av_common.c
    ("av_common.rs", "        STREAM_SUB => AVMEDIA_TYPE_SUBTITLE,", "        STREAM_SUB => 2,", "av_common::mp_to_av_stream_type"),
    ("av_common.rs", "avcodec_parameters_copy(&mut avp, par) < 0", "avcodec_parameters_copy(&mut avp, par) > 0",
     "av_common::mp_codec_params_to_av"),
    ("av_common.rs", "    avp.codec_tag = c.codec_tag;", "", "av_common::mp_codec_params_to_av"),
    ("av_common.rs", "        from = 8;\n        size -= 8;", "        from = 8;", "av_common::mp_codec_params_to_av"),
    ("av_common.rs", "const FLAC_STREAMINFO_SIZE: i32 = 34;", "const FLAC_STREAMINFO_SIZE: i32 = 35;",
     "av_common::mp_codec_params_to_av"),
    ("av_common.rs", "    extradata.len() >= 8 &&", "    extradata.len() > 8 &&", "av_common::mp_codec_params_to_av"),
    ("av_common.rs", "    if h.avctx_codec_type(avctx) != AVMEDIA_TYPE_UNKNOWN {", "    if codec_type != AVMEDIA_TYPE_UNKNOWN {",
     "av_common::mp_set_avctx_codec_headers"),
    ("av_common.rs", "    if h.avctx_codec_id(avctx) != AV_CODEC_ID_NONE {", "    if codec_id != AV_CODEC_ID_NONE {",
     "av_common::mp_set_avctx_codec_headers"),
    ("av_common.rs", "        den *= (scaling_num + scaling_den - 1) / scaling_den;", "        den *= scaling_num / scaling_den;",
     "av_common::mp_get_codec_timebase"),
    ("av_common.rs", "            tb = av_inv_q(av_d2q(c.fps, 1_000_000));", "            tb = av_inv_q(av_d2q(c.fps, 1_001_000));",
     "av_common::mp_get_codec_timebase"),
    ("av_common.rs", "const MILLI: u64 = 0x3f50_624d_d2f1_a9fc;", "const MILLI: u64 = 0x3f84_7ae1_47ae_147b;",
     "av_common::mp_get_codec_timebase"),
    ("av_common.rs", "            if tb.num > 0 && tb.den > 0 {\n                tb\n", "            if tb.num > 0 {\n                tb\n",
     "av_common::timestamps"),
    ("av_common.rs", "double_lrint(double_div(mp_pts, av_q2d(b)))", "double_to_i64(double_div(mp_pts, av_q2d(b)))",
     "av_common::timestamps"),
    ("av_common.rs", "    if av_pts == AV_NOPTS_VALUE {", "    if av_pts == AV_NOPTS_VALUE + 1 {", "av_common::timestamps"),
    ("av_common.rs", "        if dst.data == avpacket.data {\n            dst.buf = avpacket.buf;\n        }",
     "        dst.buf = avpacket.buf;", "av_common::mp_set_av_packet"),
    ("av_common.rs", "        dst.flags |= avpacket.flags;", "        dst.flags = avpacket.flags;", "av_common::mp_set_av_packet"),
    ("av_common.rs", "    dst.side_data_elems = 0;\n", "", "av_common::mp_set_av_packet"),
    ("av_common.rs", "        p.buf = 0;", "", "av_common::mp_free_av_packet"),
    ("av_common.rs", "    if threads > 1 { threads + 1 }", "    if threads > 0 { threads + 1 }", "av_common::mp_set_avcodec_threads"),
    ("av_common.rs", "    if threads > 16 { 16 }", "    if threads > 17 { 16 }", "av_common::mp_set_avcodec_threads"),
    ("av_common.rs", "    cur.is_decoder == decoders && ", "    (cur.is_decoder || !decoders) && ", "av_common::codec_lists"),
    ("av_common.rs", "    add_codecs(h, list, r#type, true);", "    add_codecs(h, list, r#type, false);", "av_common::codec_lists"),
    ("av_common.rs", "    add_codecs(h, list, AVMEDIA_TYPE_UNKNOWN, false);", "    add_codecs(h, list, AVMEDIA_TYPE_VIDEO, false);",
     "av_common::codec_lists"),
    ("av_common.rs", "avio_enum_protocols(&mut opaque, 0)", "avio_enum_protocols(&mut opaque, 1)", "av_common::format_lists"),
    ("av_common.rs", "    while let Some(name) = h.av_demuxer_iterate(&mut iter) {\n        list.push(name);",
     "    while let Some(name) = h.av_demuxer_iterate(&mut iter) {\n        list.insert(0, name);", "av_common::format_lists"),
    ("av_common.rs", "        if id == AV_CODEC_ID_NONE\n", "        if false\n", "av_common::codec_names"),
    ("av_common.rs", "        return Some(name);", "        return None;", "av_common::codec_names"),
    ("av_common.rs", "desc.props & AV_CODEC_PROP_LOSSLESS != 0", "desc.props & 2 != 0", "av_common::codec_names"),
    ("av_common.rs", "        av_dict_set(dict, &kv[n * 2], &kv[n * 2 + 1]);", "        av_dict_set(dict, &kv[n * 2], &kv[n * 2]);",
     "av_common::dictionaries"),
    ("av_common.rs", "        t = av_dict_get(dict, b\"\", t, AV_DICT_IGNORE_SUFFIX);", "        t = av_dict_get(dict, b\"\", t, 0);",
     "av_common::dictionaries"),
    ("av_common.rs", "|| pos < 0 {", "|| value < 0 {", "av_common::resolve_positional_arg"),
    ("av_common.rs", "        if o.offset != offset && ", "        if ", "av_common::resolve_positional_arg"),
    ("av_common.rs", "    mp_set_avopts_pos(h, log, avobj, Some(avobj), kv)", "    mp_set_avopts_pos(h, log, avobj, None, kv)",
     "av_common::mp_set_avopts"),
    ("av_common.rs", "            success = -1;", "            success = -2;", "av_common::mp_set_avopts"),
    ("av_common.rs", "b\"AVOption '%s' not found.\\n\"", "b\"AVOption %s not found.\\n\"", "av_common::mp_set_avopts"),
    ("av_common.rs", "        c.codec_profile = h.avcodec_profile_name(id, profile);", "", "av_common::codec_info"),
    ("av_common.rs", "    c.codec = mp_codec_from_av_codec_id(h, avcodecpar.codec_id);", "", "av_common::codec_info"),
    ("av_common.rs", "        c.codec_profile = h.av_get_profile_name(&codec, avcodecpar.profile);",
     "        c.codec_profile = h.av_get_profile_name(&codec, 0);", "av_common::codec_info"),
    # av_log.c
    ("av_log.rs", "    if av_level > AV_LOG_VERBOSE {", "    if av_level >= AV_LOG_VERBOSE {", "av_log::av_log_level_to_mp_level"),
    ("av_log.rs", "        return MSGL_ERR;", "        return MSGL_WARN;", "av_log::av_log_level_to_mp_level"),
    ("av_log.rs", "        None => return state.log_root,", "        None => return state.log_demuxer,", "av_log::callbacks"),
    ("av_log.rs", "    if !codec.is_decoder {", "    if false {", "av_log::callbacks"),
    ("av_log.rs", "Some(state.log_decvideo)", "Some(state.log_decaudio)", "av_log::callbacks"),
    ("av_log.rs", " && h.avformat_has_iformat(ptr) {", " {", "av_log::callbacks"),
    ("av_log.rs", "    if avc.has_item_name {", "    if false {", "av_log::callbacks"),
    ("av_log.rs", "        Some(avc.class_name)", "        None", "av_log::callbacks"),
    ("av_log.rs", "    if len == 0 {\n        return;\n    }\n",
     "    if len == 0 {\n        state.log_print_prefix = true;\n        return;\n    }\n", "av_log::callbacks"),
    ("av_log.rs", "            if log_print_prefix {", "            if true {", "av_log::callbacks"),
    ("av_log.rs", "[len - 1] == b'\\n'", "[0] == b'\\n'", "av_log::callbacks"),
    ("av_log.rs", "        h.av_log_unlock(state);\n        h.vfprintf_stderr(fmt, vl);",
     "        h.vfprintf_stderr(fmt, vl);\n        h.av_log_unlock(state);", "av_log::callbacks"),
    ("av_log.rs", "    h.av_log_unlock(state);\n    h.avformat_network_init();",
     "    h.avformat_network_init();\n    h.av_log_unlock(state);", "av_log::callbacks"),
    ("av_log.rs", "        state.log_mpv_instance = Some(global);", "", "av_log::callbacks"),
    ("av_log.rs", "h.mp_log_new(state.log_root, b\"video\")", "h.mp_log_new(parent, b\"video\")", "av_log::callbacks"),
    ("av_log.rs", "        state.log_mpv_instance = None;", "", "av_log::callbacks"),
    ("av_log.rs", "            Some(b) => a.id == b.id,", "            Some(_) => true,", "av_log::callbacks"),
    ("av_log.rs", "        h.talloc_free_log(state.log_root);", "", "av_log::callbacks"),
    ("av_log.rs", "    if l.buildv > l.runv || ", "    if ", "av_log::check_library_versions"),
    ("av_log.rs", "((x & 0xff00) >> 8)", "((x & 0x7f00) >> 8)", "av_log::check_library_versions"),
    ("av_log.rs", "        print_incompatible(h, log, l);\n", "", "av_log::check_library_versions"),
    ("av_log.rs", "    if strcmp(runtime_version, FFMPEG_VERSION) != 0 {", "    if false {", "av_log::check_library_versions"),
    ("av_log.rs", "        h.exit(1);", "        h.exit(2);", "av_log::check_library_versions"),
    # avutil, cdouble and chmap, as av_common.c uses them
    ("avutil.rs", "    if (den as u64).wrapping_mul(twice) > ", "    if (den as u64).wrapping_mul(twice) >= ", "avutil::av_reduce"),
    ("avutil.rs", "    let x = if by_den < by_num {", "    let x = if false {", "avutil::av_reduce"),
    ("avutil.rs", "    let ret = if stop { 0 } else { 1 };", "    let ret = 1;", "avutil::av_reduce"),
    ("avutil.rs", "double_from_i64(INT_MAX + 3)", "double_from_i64(INT_MAX)", "avutil::av_d2q"),
    ("avutil.rs", "    if rounded_away && max > 0", "    if false && max > 0", "avutil::av_d2q"),
    ("avutil.rs", "        num: q.den,", "        num: q.num,", "avutil::rationals"),
    ("avutil.rs", "double_div(double_from_i64(a.num as i64), ", "double_div(double_from_i64(a.den as i64), ", "avutil::rationals"),
    ("avutil.rs", "        let from = if i == found { last } else { i };", "        let from = if i >= found { i + 1 } else { i };",
     "avutil::av_dict_set"),
    ("avutil.rs", "    channel_layout.nb_channels = av_popcount64(mask);", "", "avutil::av_channel_layout_from_mask"),
    ("cdouble.rs", "    let up = if sign != 0 && fraction { 1 }", "    let up = if sign != 0 { 1 }", "cdouble::double_and_integer"),
    ("chmap.rs", "        if sp != MP_SPEAKER_ID_NA {", "        if true {", "chmap::mp_chmap"),
    ("chmap.rs", "        return if src.num == 64 {", "        return if src.num == 63 {", "chmap::mp_chmap"),
    ("chmap.rs", "src.speaker[n - 1] >= src.speaker[n]", "false", "chmap::mp_chmap"),
    ("chmap.rs", "        if src.speaker[n] >= 64 {", "        if src.speaker[n] > 64 {", "chmap::mp_chmap"),
    ("chmap.rs", "    if !mp_chmap_is_unknown(src) {", "    if true {", "chmap::mp_chmap"),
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
