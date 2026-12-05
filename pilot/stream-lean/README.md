# The stream port in Lean

`crates/stream` translated to Lean 4 by Charon and Aeneas, and a Lake
project that type-checks the result. Nothing is proved here; this is the
Rust half of the statements "this Rust function equals that C function".

| Path | Contents |
| --- | --- |
| `translate.sh` | Runs Charon and Aeneas on the crate and writes the file below. |
| `StreamRec/RmpvStream.lean` | The translation with `-loops-to-rec`: a Rust loop is a recursive Lean function. |
| `StreamChecks.lean` | Fails the build if the file declares an axiom, or if one of its declarations (`Stream` and `StreamOpenArgs` among them) depends on one beyond `propext`, `Classical.choice` and `Quot.sound`. |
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
'sorry'`. It also builds `StreamChecks.lean`, which fails if an axiom
comes back and names it.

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
| `printf` | `conv_s`, `conv_lld`, `text_new`, `put`, `done`: the `printf` output of the calls whose format has only `%s`, `%.*s` and `%lld`. |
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

## The world outside `stream/`

The file has no axiom. What the port calls outside `stream/` (mpv's
logger, `mp_cancel`, the options and protocol list of `struct mpv_global`,
a libmpv client's callbacks, the system calls, libavformat, the two
operations on a `double` of `stream_lavf.c`, and `talloc_free` of a stream)
is a method of the trait `rmpv_stream::host::Host`. Aeneas makes the trait
a structure with a field per method, and a function that reaches the
outside world takes an instance of it before the C's parameters:

```lean
def stream.stream_read_unbuffered
  {H : Type _} (hostHostInst : host.Host H) (h : H) (s : stream_h.Stream)
  (buf : Slice Std.U8) (len : Std.I32) :
  Result (Std.I32 × H × stream_h.Stream × (Slice Std.U8))
```

A method that changes the world returns the new `H` with its result, and
so does every function that calls one. A statement about such a function
holds for every host, or for the host that satisfies what the statement
assumes about it, so it has no axiom to discharge for the world outside.

The handle types a `Stream` holds (`cancel.Cancel`, `client.StreamCbInfo`,
`global.MpvGlobal`, `avio.AvioContext`) are structures with a number in
them and without a destructor; the C's pointer is that number. The
`MSGL_*` levels are constants with bodies, and `msg.MpLog` is plain data.

`translate.sh` excludes `rmpv_stream::real`, the host the program runs
(`RealHost`), with the tables behind the handle numbers and the traits that
stand for libavformat: it holds closures, `dyn` objects, locks and floating
point. No translated function names it.

From `rmpv-misc`, `cprintf`, `cfloat` and `os` stay opaque and the threaded
modules are excluded, as in `pilot/misc-lean`. No translated function
reaches the opaque modules any more; `cprintf::CArg` is kept as a type so
that a log call, which passes its `printf` arguments as a slice of `CArg`,
translates.

Before the trait the file had 111 axioms: 105 for the modules `msg`,
`cancel`, `global`, `client`, `os`, `avio` and `cdouble` (the opaque
functions, the `MSGL_*` levels, and the destructors of the four handle
types), 2 for `cprintf` (`vsnprintf`, which the port called directly and
through `bstr_xappend_asprintf`, and its error type), 2 for
`alloc.vec.Vec.capacity` and `alloc.vec.Vec.reserve_exact` (which
`resize_append` of `rmpv_misc::bstr` called), and 2 for
`core.cell.RefCell` and `std.thread.local.LocalKey` (the thread-local of
the logger).

## The probe

`probe/` is a crate of its own with the two shapes on a cut-down stream.
`shape_enum` is the one kept; `shape_trait` is `Stream<B: StreamBackend>`.
Aeneas gives all three functions bodies in both. Lean accepts `shape_enum`
and `shape_trait` with one backend type per stream. With the feature `any`,
which adds the backend "a stream of any backend" that `stream_slice` and
`stream_concat` need, Lean rejects the `shape_trait` file: the trait
instance of that backend refers to itself, and Lean reports "fail to show
termination" for it.
