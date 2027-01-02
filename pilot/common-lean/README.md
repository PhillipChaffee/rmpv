# The common port in Lean

`crates/common` translated to Lean 4 by Charon and Aeneas, and a Lake project
that type-checks the result. Nothing is proved here; this is the Rust half of
the statements "this Rust function equals that C function".

| Path | Contents |
| --- | --- |
| `translate.sh` | Runs Charon and Aeneas on the crate and writes the file below. |
| `rename_enums.py` | Gives the enums of `rmpv-misc` a name of their own before Aeneas reads them; see below. |
| `CommonRec/RmpvCommon.lean` | The translation with `-loops-to-rec`: a Rust loop is a recursive Lean function. |
| `CommonChecks.lean` | Fails the build if the file declares an axiom, or if one of its declarations depends on one beyond `propext`, `Classical.choice` and `Quot.sound`. |

The Lean file is generated. Do not edit it; change the crate and run
`translate.sh`.

## Running it

The tools and versions are those of `pilot/misc-lean`; see its README.

```bash
pilot/common-lean/translate.sh           # about seven minutes
cd pilot/common-lean && lake build       # minutes once Mathlib is built
```

Lake builds Mathlib into `.lake/packages` on the first run, which takes
hours. On the machine of the pilot, link the packages of the Aeneas copy
first: `mkdir .lake && ln -s /home/user/spike-aeneas/lean/.lake/packages
.lake/packages`.

`translate.sh` must print `aeneas exit code 0, error lines: 0`, and `lake
build` must end without an error and without `declaration uses 'sorry'`.
If a function did not translate, `out/rec/aeneas.log` names it and the line.

## What has a body

Every function of the crate outside `real`, and every function of `rmpv-misc`
it reaches, which is translated again into this file under its own name
(`rmpv_misc.bstr.bstr0`). That is, of `common/`:

| Module | Functions |
| --- | --- |
| `codecs` | `mp_add_decoder`, `add_new`, `mp_select_decoders`, `mp_append_decoders`, `mp_print_decoders` |
| `tags` | `mp_tags_set_str`, `mp_tags_set_bstr`, `mp_tags_remove_str`, `mp_tags_remove_bstr`, `mp_tags_get_str`, `mp_tags_get_bstr`, `mp_tags_clear`, `mp_tags_dup`, `mp_tags_replace`, `mp_tags_filtered`, `mp_tags_merge`, `mp_tags_copy_from_av_dictionary`, `mp_tags_move_from_av_dictionary` |
| `common` | `mp_format_time_fmt`, `mp_format_time`, `mp_format_double`, `mp_rect_union`, `mp_rect_contains`, `mp_rect_intersection`, `mp_rect_equals`, `mp_rect_rotate`, `mp_rect_subtract`, `mp_snprintf_cat`, `mp_append_escaped_string_noalloc`, `mp_append_escaped_string`, `mp_strerror_buf`, `mp_tag_str_buf`, `mp_tprintf_buf`, `mp_dup_str_array`, `mp_lcm`, `mp_gcd` |
| `msg` | All 45 of `msg.c`, and `mp_msg_test` of `msg.h`. Their parts are in `msg.control`, `msg.output`, `msg.rings` and `msg.terminal` in Lean. |
| `av_common` | `mp_to_av_stream_type`, `mp_codec_params_to_av`, `mp_set_avctx_codec_headers`, `mp_get_codec_timebase`, `get_def_tb`, `mp_pts_to_av`, `mp_pts_from_av`, `mp_set_av_packet`, `mp_set_avcodec_threads`, `add_codecs`, `mp_add_lavc_decoders`, `mp_add_lavc_encoders`, `mp_get_lavf_demuxers`, `mp_get_lavf_protocols`, `mp_codec_to_av_codec_id`, `mp_codec_from_av_codec_id`, `mp_codec_is_lossless`, `mp_set_avdict`, `mp_avdict_print_unset`, `resolve_positional_arg`, `mp_set_avopts`, `mp_set_avopts_pos`, `mp_free_av_packet`, `mp_codec_info_from_av`, `mp_codec_info_from_avcodecpar` |
| `av_log` | `av_log_level_to_mp_level`, `get_av_log`, `avclass_item_name`, `mp_msg_av_log_callback`, `init_libav`, `uninit_libav`, `check_library_versions` |
| `encode_lavc` | `encode_lavc_init`, `encode_lavc_set_metadata`, `encode_lavc_free`, `maybe_init_muxer`, `find_mux_stream`, `encode_lavc_expect_stream`, `encode_lavc_add_stream`, `encode_lavc_add_packet`, `encode_lavc_discontinuity`, `encode_lavc_getstatus`, `encode_lavc_didfail`. In `encode_lavc.encoder`: `mp_encoder_get_mux_timebase_unlocked`, `encode_lavc_stream_type_ok`, `encoder_destroy`, `find_codec_for`, `mp_encoder_context_alloc`, `encoder_2pass_prepare`, `mp_encoder_init_codec_and_muxer`, `mp_encoder_encode`, `mp_encoder_update_log`. In `encode_lavc.help`: `encode_lavc_printoptions`, `encode_lavc_showhelp`. |
| `recorder` | `add_stream`, `mp_recorder_create`, `flush_packets`, `mux_packet`, `mux_packets`, `check_restart`, `mp_recorder_destroy`, `mp_recorder_mark_discontinuity`, `mp_recorder_get_sink`, `mp_recorder_feed_packet` |
| `demux` | `stream_type_name` |
| `playlist` | `playlist_entry_new`, `playlist_entry_add_param`, `playlist_entry_add_params`, `playlist_set_params`, `playlist_update_indexes`, `playlist_insert_at`, `playlist_entry_unref`, `playlist_remove`, `playlist_clear`, `playlist_clear_except_current`, `playlist_move`, `playlist_append_file`, `playlist_populate_playlist_path`, `playlist_shuffle`, `cmp_unshuffle`, `playlist_unshuffle`, `playlist_get_first`, `playlist_get_last`, `playlist_get_next`, `playlist_entry_get_rel`, `playlist_get_first_in_next_playlist`, `playlist_get_first_in_same_playlist`, `playlist_set_stream_flags`, `playlist_transfer_entries_to`, `playlist_transfer_entries`, `playlist_append_entries`, `playlist_entry_to_index`, `playlist_entry_count`, `playlist_entry_from_index`, `playlist_parse_file`, `playlist_set_current` |
| `file_url` | `mp_file_url_to_filename`, `mp_url_unescape_inplace`, `hex2dec` |
| `stats` | `stats_destroy`, `stats_global_init`, `add_stat`, `cmp_entry`, `stats_global_query`, `stats_ctx_destroy`, `stats_ctx_create`, `find_entry`, `static_value`, `stats_value`, `stats_size_value`, `stats_time_start`, `stats_time_end`, `stats_event`, `register_thread`, `stats_register_thread_cputime`, `stats_unregister_thread` |
| `m_option` | `format_file_size` |
| `rmpv_misc.common` | `mp_log2`, `mp_round_next_power_of_2`, `mp_append_utf8_bstr`, `mp_parse_escape` |
| `ffmpeg` | `av_packet_rescale_ts` |
| `avutil` | `av_rescale`, `av_rescale_q`, `av_ts_make_time_string`, `av_gcd`, `av_dict_get`, `av_dict_set`, `av_dict_free`, `av_q2d`, `av_inv_q`, `av_reduce`, `av_d2q`, `av_channel_layout_from_mask` |
| `chmap` | `mp_chmap_is_valid`, `mp_chmap_is_unknown`, `mp_chmap_is_lavc`, `mp_chmap_to_lavc_unchecked`, `mp_chmap_to_lavc`, `mp_chmap_to_av_layout` |
| `cdouble` | The operations on a `double`, and the conversions from and to a `float`. |
| `clib` | `strnlen`, `vsnprintf`, `qsort` |

A function that reaches the world outside `common/` takes it as an instance of
the structure `host.Host`, and a function of the logger that locks, waits or
writes takes one of `host.MsgHost`. `playlist_entry_new`, `playlist_append_file` and
`playlist_shuffle` take the one of `rmpv-misc`, `rmpv_misc.host.Host`.

## The names of the enums

Aeneas names the instance that reads an enum's discriminant after the last
part of the type's name alone. The translations of `rmpv-misc` and
`rmpv-stream` hold the same enums of `rmpv-misc` as this one, so two of the
files could not be imported together. `rename_enums.py` sets, in Charon's
output, the field that the attribute `charon::rename` sets: `CArg` is
`CommonCArg` here. It does so for each enum of `rmpv-misc`, and does not touch
the source of that crate. An enum of `rmpv-common` itself needs a last name
that `rmpv-misc` and `rmpv-stream` do not use.
