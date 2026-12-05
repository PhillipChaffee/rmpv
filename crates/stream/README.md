# rmpv-stream

A safe Rust port of mpv's `stream/` folder at the commit pinned in
`formal/mpv.lock.toml`: the 17 files mpv's build compiles (`stream.c`,
`cookies.c`, `network.c` and the backends `stream_aes_ctr.c`,
`stream_avdevice.c`, `stream_bstr.c`, `stream_cb.c`, `stream_concat.c`,
`stream_edl.c`, `stream_env.c`, `stream_file.c`, `stream_lavf.c`,
`stream_memory.c`, `stream_mf.c`, `stream_mpv.c`, `stream_null.c`,
`stream_slice.c`). It has the two aims of
`crates/misc`, in the same order: behave exactly like mpv's compiled C
(`crates/stream-difftest` checks this), and be Rust that Aeneas translates
to Lean function by function (`pilot/stream-lean`).

## Layout

One module per C file with the same name, and one function per C function
with mpv's name and parameter order. These modules have no C file in
`stream/`:

| Module | Holds |
| --- | --- |
| `backend` | What C does with function pointers and `void *`: see the next section. |
| `m_option` | `parse_byte_size` of `options/m_option.c`, which `stream_slice.c` calls. |
| `msg` | Stand-in for `common/msg.h`: `mp_log_new`, `mp_msg`, `mp_msg_set_max_level`. A message is formatted with `rmpv_misc::cprintf` and kept in a list a test can read. Its functions are opaque to Aeneas; `MpLog` is plain data and translated. |
| `cancel` | The `struct mp_cancel *` a stream holds, around `rmpv_misc::thread_tools`. Its functions are opaque to Aeneas; `Cancel` is a handle (see `handle`). |
| `client` | Stand-in for `mpv_stream_cb_info` of `libmpv/stream_cb.h`: the callbacks of a client are boxed closures (`Callbacks`), called through `read_fn`, `seek_fn`, `size_fn`, `close_fn`. Its functions are opaque to Aeneas; `StreamCbInfo`, what a stream keeps, is a handle. |
| `global` | Stand-in for `struct mpv_global`: the log, the options the stream code reads (`stream_opts`, `access_references`, the network and `stream-lavf-o` options, `--metadata-codepage`) and the `stream_cb` protocols of the clients. Its functions are opaque to Aeneas; `MpvGlobal` is a handle. |
| `handle` | `Table`: the values behind `Cancel`, `StreamCbInfo`, `MpvGlobal` and `AvioContext`, which Aeneas cannot take (closures, `dyn` objects, values behind an `Arc` or a lock). Such a type holds only the number of its entry, so that Aeneas translates it and `Stream` is defined without an axiom. An entry counts the handles that name it, as an `Arc` counts its pointers. Left out of the translation. |
| `stream_h` | The types and constants of `stream/stream.h`. |
| `tags` | The parts of `common/tags.c` that `network.c` and `stream_lavf.c` call. |
| `os` | The system calls of `stream_file.c` and `stream_env.c`, one call per function, on descriptor numbers as C has them, made through `nix`. Opaque to Aeneas. |
| `aes` | AES encryption as `stream_aes_ctr.c` uses it from libavutil (`av_aes_init`, `av_aes_crypt`), in plain Rust. Translated with bodies. |
| `av_common` | `AVDictionary` as a list of entries, and `mp_set_avdict` and `mp_avdict_print_unset` of `common/av_common.c`. Translated with bodies. |
| `avio` | The `AVIOContext` functions and the protocol and demuxer lists of libavformat that `stream_lavf.c` calls. Its functions are opaque to Aeneas; `AvioContext` is a handle. |
| `avlib` | What stands for libavformat behind `avio`: traits the embedding program implements and installs; the tests install the real library. Left out of the translation (`dyn` types). |
| `cdouble` | The two operations on a C `double` of `stream_lavf.c`. Opaque to Aeneas. |

A function in an opaque module is a declaration without a body in the Lean
translation. Each is a call out of `stream/` on the C side too.

## Function pointers and `priv`

`struct stream` holds six function pointers and a `void *priv`, and
`stream_info_t` holds three more. Aeneas takes neither `dyn` nor a closure
in a struct. Two shapes were tried on `ring_copy`, `stream_read_more` and
`stream_read_partial` (`pilot/stream-lean/probe`):

1. An enum per pointer type that names the function (`FillBufferFn::BsFillBuffer`),
   an enum `Priv` with one variant per backend, and a function per pointer
   type that calls the named function (`backend::call_fill_buffer`).
2. `Stream<B: StreamBackend>`, the backend a type parameter.

Aeneas translated both with bodies. The second fails in Lean as soon as one
backend holds a stream of any backend, which `stream_slice` and
`stream_concat` do: the instance for "any backend" calls itself, and Lean
cannot show that it ends. The first is kept. It is also how the C model
reads a call through a pointer: a `match` over the functions whose address
is taken.

So `Stream` is one concrete type with the fields of the C struct in the C's
order, and:

| C | Rust |
| --- | --- |
| `s->fill_buffer`, `s->seek`, ... (NULL or a function) | `FillBufferFn`, `SeekFn`, ...: `Null` or the name of the function. |
| `s->fill_buffer(s, buf, len)` | `backend::call_fill_buffer(s, buf, len)` |
| `s->priv` | `Priv`: `Null`, or the backend's `Priv` struct. |
| `const stream_info_t *` | `StreamInfoRef`, the name of the entry; `backend::stream_info` gives its fields. |
| `args->special_arg` | `SpecialArg`: NULL, the `bstr` of a memory stream, or the stream list of a concatenation. |
| `void *arg` of `stream_control` | `ControlArg`: NULL, or the argument of a command `stream_lavf.c` takes. |

## Adding a backend

A backend adds, in `backend.rs`, a variant to each `*Fn` enum for each
function whose address it takes, a variant to `Priv` if it has a `struct
priv`, a variant to `StreamInfoRef` for each `stream_info_t`, and to
`SpecialArg` or `ControlArg` if it reads one. Each new `*Fn` variant gets
an arm in its `call_*` function, and each `StreamInfoRef` an arm in
`stream_info`. The entry goes into `stream_list()` in `stream.c` at the
place of the C's `stream_list[]`, so that the list equals the C's.

## How C maps to Rust

The table of `crates/misc/README.md` holds here too. What is new:

| C | Rust |
| --- | --- |
| `struct stream *` owned by the caller | `Stream` by value; `free_stream` takes it. |
| `struct stream **ret` with an `int` result | `(i32, Option<Stream>)` |
| A stream that holds streams (`stream_concat`, `stream_slice`) | The `Priv` of the outer stream owns them. |
| `stream_concat_open` failing: the sub-streams stay with the caller | The list is returned next to the result. |
| `uint8_t *buffer` and `buffer_mask` | `Vec<u8>` of `buffer_mask + 1` bytes. |
| `&s->buffer[pos]` passed to `fill_buffer` while `s` is passed too | The buffer is taken out of the stream for the call and put back. No backend reads `s->buffer`. |
| `talloc_free(s)` without `close` (a failed open) | The value is dropped. |
| `char *` fields that may be NULL (`mime_type`) | `Option<Vec<u8>>` |
| `mp_get_config_group(..., &stream_conf)` | `global::get_stream_opts` |

`stream_close` is not a C function: it is the half of `free_stream` that
calls `s->close`, for a stream another stream owns.

## Not ported

Every function of the 17 C files is ported, and `stream_list` has every
entry of the C's, in its order. What stands outside the port:

- libavformat. The crate has no `unsafe`, so `stream_lavf.c` calls it
  through the traits of `avlib`, which a program installs. Without one,
  libavformat has no protocols and every open fails with
  `AVERROR_PROTOCOL_NOT_FOUND`.
- The `_WIN32` and BSD branches of `stream_file.c`; the port follows the
  Linux build (`HAVE_LINUX_FSTATFS`, no `HAVE_DOS_PATHS`).

## What Aeneas needed

In addition to the list in `crates/misc/README.md`:

- `core::mem::take` has no model; `core::mem::replace(&mut x, Vec::new())`
  has.
- A type of an opaque module cannot be built or read by translated code, so
  `StreamOpts` is in `stream`, not in `global`.
- A function whose signature has `Arc<..>` or a closure type exists only
  without `--cfg aeneas` (`cancel::cancel_from`, `global::streamcb_register`),
  or the type is wrapped (`client::OpenRo`).
- A call with a borrow that is used again after a branch on its result is
  a helper (`stream_cb::url_proto`, `stream_cb::probe_seek`); so is a loop
  after a call with an empty argument slice (`print_protos`), and a loop
  that swaps two constants takes them as parameters
  (`stream_concat::seek_find`).
- No parameter is named `stream` or `global`, and no enum variant `Slice`:
  in Lean each would hide a module or the slice type.

## Lints

The crate has its own lint table, the one of `crates/misc` (see its README
for the reasons) with these relaxed in addition:

| Lint | Why it is off |
| --- | --- |
| `single_match`, `single_match_else`, `match_like_matches_macro` | Plain `match` on an enum is what the probes of Aeneas covered, and it is how every call through a C pointer is written here; `matches!` and `if let` chains would make some of them look different from the rest. |
| `bool_to_int_with_if` | The suggested `i32::from(b)` comes out of Aeneas as an axiom. |
| `mem_replace_with_default` | The suggested `core::mem::take` has no model in Aeneas; `replace` has. |
| `vec_init_then_push` | The suggested `vec![..]` is a boxed array turned into a `Vec`, which Aeneas does not read. |
| `ref_option`, `trivially_copy_pass_by_ref` | The enums that stand for C pointers are passed as `&T`, like the pointers. They are `Copy` only without `--cfg aeneas`, because Aeneas rejects the derived implementations. |
| `struct_excessive_bools` | `Stream` has the bit-fields of `struct stream`. |
| `manual_is_multiple_of`, `manual_unwrap_or_default`, `collapsible_match` | The suggested `is_multiple_of`, `unwrap_or_default` and match guards are outside what the Aeneas probes covered; `%`, a plain `match` and an `if` inside an arm are inside it. |
