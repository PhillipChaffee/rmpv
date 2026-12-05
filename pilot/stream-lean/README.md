# The stream port in Lean

`crates/stream` translated to Lean 4 by Charon and Aeneas, and a Lake
project that type-checks the result. Nothing is proved here; this is the
Rust half of the statements "this Rust function equals that C function".

| Path | Contents |
| --- | --- |
| `translate.sh` | Runs Charon and Aeneas on the crate and writes the file below. |
| `StreamRec/RmpvStream.lean` | The translation with `-loops-to-rec`: a Rust loop is a recursive Lean function. |
| `StreamChecks.lean` | Fails the build if `Stream` or `StreamOpenArgs` depends on an axiom beyond `propext`, `Classical.choice` and `Quot.sound`. |
| `probe/` | The two candidate shapes for C's function pointers, on `ring_copy`, `stream_read_more` and `stream_read_partial`. |

The Lean file is generated. Do not edit it; change the crate and run
`translate.sh`.

## Running it

The tools and versions are those of `pilot/misc-lean`; see its README.

```bash
pilot/stream-lean/translate.sh           # about 5 minutes
cd pilot/stream-lean && lake build       # under a minute once Mathlib is built
```

Lake builds Mathlib into `.lake/packages` on the first run, which takes
hours. On the machine of the pilot, link the packages of the Aeneas copy
first: `mkdir .lake && ln -s /home/user/spike-aeneas/lean/.lake/packages
.lake/packages`.

`lake build` must end without an error and without `declaration uses
'sorry'`, and the file must hold no `axiom` for a function of the modules
listed under "What has a body". It also builds `StreamChecks.lean`, which
fails if `Stream` or `StreamOpenArgs` depends on an axiom again.

## What has a body

Every function of the modules that port a C file, with the helpers their
loops and early returns became:

| Module | Functions |
| --- | --- |
| `stream` | `hex2dec`, `mp_url_unescape_inplace`, `mp_url_unescape`, `mp_url_escape`, `match_proto`, `check_origin`, `ring_copy`, `stream_resize_buffer`, `stream_create_instance`, `stream_create_with_args`, `stream_create`, `open_output_stream`, `stream_read_unbuffered`, `stream_read_more`, `stream_read_partial`, `stream_read_char`, `stream_read_char_fallback`, `stream_read`, `stream_peek`, `stream_read_peek`, `stream_write_buffer`, `stream_skip_read`, `stream_tell`, `stream_drop_buffers`, `stream_rebase_position`, `stream_seek_unbuffered`, `stream_seek`, `stream_seek_skip`, `stream_control`, `stream_get_size`, `free_stream`, `stream_skip_bom`, `stream_read_complete`, `stream_read_file`, `stream_read_file2`, `stream_get_proto_list`, `stream_print_proto_list`, `stream_has_proto` |
| `stream_bstr` | `bs_fill_buffer`, `bs_seek`, `bs_get_size`, `stream_bstr_open2` |
| `stream_memory` | `open2`, `stream_memory_open` |
| `stream_null` | `open_s` |
| `stream_cb` | `fill_buffer`, `seek`, `get_size`, `s_close`, `open_cb` |
| `stream_concat` | `fill_buffer`, `seek`, `get_size`, `s_close`, `combine_origin`, `open2`, `stream_concat_open` |
| `stream_slice` | `fill_buffer`, `seek`, `get_size`, `s_close`, `parse_slice_range`, `open2` |
| `stream_file` | `get_size`, `fill_buffer`, `write_buffer`, `seek`, `s_close`, `mp_file_url_to_filename`, `mp_file_get_path`, `check_stream_network`, `open_f` |
| `stream_lavf` | `fill_buffer`, `write_buffer`, `seek`, `get_size`, `close_f`, `control`, `interrupt_cb`, `mp_setup_av_network_options`, `get_safe_protocols`, `get_unsafe_protocols`, `normalize_url`, `open_f`, `read_icy` |
| `stream_aes_ctr` | `apply_keystream`, `fill_buffer`, `seek`, `get_size`, `s_close`, `parse_url`, `open2` |
| `stream_avdevice` | `open_f` |
| `stream_edl` | `s_open` |
| `stream_env` | `open2` |
| `stream_mf` | `mf_stream_open` |
| `stream_mpv` | `open_mpv` |
| `network` | `mp_icy_new`, `mp_icy_reset`, `mp_icy_add_header`, `mp_icy_active`, `mp_icy_process`, `mp_icy_get_metadata`, `mp_parse_icy_metadata`, `header_to_utf8`, `mp_parse_content_disposition` |
| `cookies` | `cookies_lavf_list`, `parse_line`, `col_dup`, `load_cookies_from_data`, `load_cookies_from`, `cookies_lavf` |
| `backend` | The `call_*` functions that stand for calls through a C function pointer, and `stream_info`. |
| `m_option` | `parse_byte_size` |
| `aes` | `av_aes_init`, `av_aes_crypt`: the AES of libavutil that `stream_aes_ctr.c` calls, in plain Rust. |
| `av_common` | `av_dict_set` (libavutil's `AVDictionary` as a list), `mp_set_avdict`, `mp_avdict_print_unset` |
| `tags` | `mp_tags_new`, `mp_tags_set_bstr` |

`priv_destructor` of `stream_aes_ctr.c` only frees the cipher, which the
port drops with the stream, so it has no Rust function.

The functions of `rmpv-misc` that these call (`bstr`, `clib`, `common`,
`ctype`, `path_utils`, `charset_conv`) are translated again into this file
with their bodies, under their own names (`rmpv_misc.bstr.bstr0`).

`stream_read_partial` reaches itself through a backend: a slice or a
concatenation reads its inner stream with it. So the buffered reader, the
seek functions, the `call_*` functions and the functions of the backends
are groups of mutually recursive functions (5 `mutual` blocks), which Lean
accepts as `partial_fixpoint`. That is why only the `-loops-to-rec`
translation is made: with a loop combinator inside such a group Lean cannot
show that the functions are well defined.

## What is opaque, and why

The file has 111 axioms. None is a function of a ported C file, and none
is a type a `Stream` holds: `#print axioms rmpv_stream.stream_h.Stream`
lists only `propext`, `Classical.choice` and `Quot.sound`, which
`StreamChecks.lean` checks. The modules below are opaque, but the types of
the fields of a `Stream` that they define are translated (`include` in
`translate.sh`): `msg.MpLog` is plain data, and `cancel.Cancel`,
`client.StreamCbInfo`, `global.MpvGlobal` and `avio.AvioContext` are
handles, structures with the number of an entry in a table of the module
`handle`, which holds what Aeneas cannot take and which only the opaque
functions reach. The destructor of each handle releases its entry; the four
are axioms (`...Insts.CoreOpsDropDrop.drop`) that no translated function
calls. The axioms are:

- `msg` (`mp_msg`, `mp_log_new`, `mp_msg_set_max_level`, `mp_null_log`, the
  `MSGL_*` levels): mpv's logger, `common/msg.c`. A call out of `stream/`
  on the C side too. The module keeps captured messages in a thread-local
  `RefCell`, which is where the axioms for `core.cell.RefCell` and
  `std.thread.local.LocalKey` come from.
- `cancel` (`mp_cancel_test`, `mp_cancel_new_child`, the pointer helpers):
  `mp_cancel` of `misc/thread_tools.c`, which `rmpv-misc` ports with a
  mutex and keeps out of its own translation.
- `global` (`get_stream_opts`, `get_access_references`, `global_log`,
  `mp_streamcb_lookup`): `struct mpv_global`, the option system and the
  protocol list of `player/client.c`.
- `client` (`read_fn`, `seek_fn`, `size_fn`, `close_fn`, `open_ro_fn`, the
  `has_*` tests, and the types `Callbacks` and `OpenRo`): the callbacks of
  a libmpv client, which are boxed closures. A call through
  `mpv_stream_cb_info` is a call to unknown code on the C side too.
- `os` (`open`, `fstat`, `read`, `write`, `lseek_set`, `poll_in`, `getenv`, ...):
  the system calls of `stream_file.c` and `stream_env.c`, made through the
  `nix` crate.
- `avio` (`avio_open2`, `avio_read_partial`, `avio_seek`, `av_opt_get`,
  the protocol and demuxer lists, ...): libavformat, which `stream_lavf.c`
  calls. What stands for the library (`avlib`: traits used as `dyn` types)
  is excluded; only `avio` names it.
- `cdouble`: the two operations on a `double` of `stream_lavf.c`
  (`--network-timeout` times 1e6, and the test that it is positive).
- `alloc.vec.Vec.capacity` and `alloc.vec.Vec.reserve_exact`, which
  `rmpv_misc::bstr` calls and Aeneas has no model of.
- From `rmpv-misc`: `cprintf` and `cfloat` are opaque and the threaded
  modules are excluded, as in `pilot/misc-lean`. `cprintf::CArg` is kept
  as a type so that a log call, which passes its `printf` arguments as a
  slice of `CArg`, translates.

`cancel::cancel_from`, `cancel::cancel_get` and
`global::streamcb_register` exist only without `--cfg aeneas`: their
signatures name `MpCancel`, which is excluded, or a closure type. Only
tests call them. The tables of `handle` and the functions that reach them
are in a module `table` of each opaque module, which `translate.sh`
excludes for the same reason.

## The probe

`probe/` is a crate of its own with the two shapes on a cut-down stream.
`shape_enum` is the one kept; `shape_trait` is `Stream<B: StreamBackend>`.
Aeneas gives all three functions bodies in both. Lean accepts `shape_enum`
and `shape_trait` with one backend type per stream. With the feature `any`,
which adds the backend "a stream of any backend" that `stream_slice` and
`stream_concat` need, Lean rejects the `shape_trait` file: the trait
instance of that backend refers to itself, and Lean reports "fail to show
termination" for it.
