# rmpv-stream

A safe Rust port of the core of mpv's `stream/` folder at the commit pinned
in `formal/mpv.lock.toml`: `stream.c` and the backends that need nothing
outside mpv (`stream_memory.c`, `stream_null.c`, `stream_bstr.c`,
`stream_cb.c`, `stream_concat.c`, `stream_slice.c`). It has the two aims of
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
| `msg` | Stand-in for `common/msg.h`: `mp_log_new`, `mp_msg`, `mp_msg_set_max_level`. A message is formatted with `rmpv_misc::cprintf` and kept in a list a test can read. Opaque to Aeneas. |
| `cancel` | The `struct mp_cancel *` a stream holds, around `rmpv_misc::thread_tools`. Opaque to Aeneas. |
| `client` | Stand-in for `mpv_stream_cb_info` of `libmpv/stream_cb.h`: the callbacks of a client are boxed closures, called through `read_fn`, `seek_fn`, `size_fn`, `close_fn`. Opaque to Aeneas. |
| `global` | Stand-in for `struct mpv_global`: the log, the options the stream code reads (`stream_opts`, `access_references`) and the `stream_cb` protocols of the clients. Opaque to Aeneas. |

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
| `void *arg` of `stream_control` | `ControlArg`. No ported backend has a `control` function, so it has one variant. |

A later backend adds a variant to each enum it uses and an arm to each
`call_*` function.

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

Every function of the seven C files is ported. Two things are narrower
than the C until the other backends are:

- `stream_list` holds the entries of the ported backends (memory, null,
  slice, `stream_cb`), in the C's order. A URL none of them takes ends with
  the result of the last one here, where the C goes on to `stream_file`,
  `stream_lavf` and the rest. `stream_get_proto_list` and
  `stream_has_proto` know the same four backends. `stream_read_file` asks
  for a local file and so finds no backend.
- No ported backend has `write_buffer`, `control` or `get_protocols`, so
  their enums have only `Null`, and the `call_*` functions for them cannot
  be reached.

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
