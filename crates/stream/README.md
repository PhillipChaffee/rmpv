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
| `host` | The trait `Host`: one method for each call `stream/` makes outside itself. See the next section. |
| `real` | `RealHost`, the `Host` the program runs, and the modules it calls: the logger (`real::msg`), `mp_cancel` (`real::cancel`), the global (`real::global`), the client callbacks (`real::client`), the system calls (`real::os`), libavformat (`real::avio`, through the traits of `real::avlib` that the embedding program installs; the tests install the real library) and the operations on a `double` (`real::cdouble`). `real::table` holds what the numbers of the handle types name. Left out of the translation: it holds closures, `dyn` objects, locks and floating point. |
| `msg` | The `MSGL_*` levels and `MpLog`, the plain data of `struct mp_log`. |
| `cancel` | `Cancel`, the `struct mp_cancel *` a stream holds: the number of the object in a table of `real::cancel`. |
| `client` | `StreamCbInfo`, the `mpv_stream_cb_info` a stream keeps: which callbacks are set, and the number of the closures in a table of `real::client`. |
| `global` | `MpvGlobal`, the `struct mpv_global *`: the number of the global in a table of `real::global`. |
| `avio` | `AvioContext`, the `AVIOContext *` of `stream_lavf.c`, and the libavformat constants it passes. |
| `printf` | The `%s`, `%.*s` and `%lld` conversions of glibc's `printf`, for the calls whose format has no other. |
| `stream_h` | The types and constants of `stream/stream.h`. |
| `tags` | The parts of `common/tags.c` that `network.c` and `stream_lavf.c` call. |
| `aes` | AES encryption as `stream_aes_ctr.c` uses it from libavutil (`av_aes_init`, `av_aes_crypt`), in plain Rust. |
| `av_common` | `AVDictionary` as a list of entries, and `mp_set_avdict` and `mp_avdict_print_unset` of `common/av_common.c`. |

## The outside world: `Host`

A call out of `stream/` (to mpv's logger, `mp_cancel`, the options of
`struct mpv_global`, a client's callbacks, libc, libavformat, `talloc_free`
of a stream) is a method of `host::Host`, named after the C function or
field. A function that reaches one is generic over the host and takes it
first, before the C's parameters:

```rust
pub fn stream_read_unbuffered<H: Host>(h: &mut H, s: &mut Stream, buf: &mut [u8], len: i32) -> i32
```

Aeneas turns the trait into a structure with a field per method, and the
function into one that takes an instance (`{H : Type _} (hostHostInst :
host.Host H) (h : H)` before the C's parameters), so the translation has no
axiom for the world outside. The program passes `&mut real::RealHost`.

The handle types are numbers without a destructor: copying one
(`cancel_share`, `global_share`) is copying the C pointer, and the
`talloc_free` method frees what a stream owns where the C frees the stream.
What the program made itself (a global, an `mp_cancel`) it frees with
`real::global::mpv_global_free` and `real::cancel::cancel_free`.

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
| `talloc_free(s)` without `close` (a failed open) | `h.talloc_free(s)`. |
| `char *` fields that may be NULL (`mime_type`) | `Option<Vec<u8>>` |
| `mp_get_config_group(..., &stream_conf)` | `h.get_stream_opts(g)` |
| `MP_ERR(s, ...)` and the other log macros | `h.mp_msg(&s.log, MSGL_ERR, ...)` |

`stream_close` is not a C function: it is the half of `free_stream` that
calls `s->close`, for a stream another stream owns.

## Not ported

Every function of the 17 C files is ported, and `stream_list` has every
entry of the C's, in its order. What stands outside the port:

- libavformat. The crate has no `unsafe`, so `stream_lavf.c` calls it
  through the traits of `real::avlib`, which a program installs. Without one,
  libavformat has no protocols and every open fails with
  `AVERROR_PROTOCOL_NOT_FOUND`.
- The `_WIN32` and BSD branches of `stream_file.c`; the port follows the
  Linux build (`HAVE_LINUX_FSTATFS`, no `HAVE_DOS_PATHS`).

## What Aeneas needed

In addition to the list in `crates/misc/README.md`:

- `core::mem::take` has no model; `core::mem::replace(&mut x, Vec::new())`
  has.
- A function whose signature has `Arc<..>`, a closure type or `dyn` is in
  `real`, and the translated code sees a number for it (`client::OpenRo`).
- A `Drop` implementation is an axiom, so no translated type has one.
- A call with a borrow that is used again after a branch on its result is
  a helper (`stream_cb::url_proto`, `stream_cb::probe_seek`); so is a loop
  after a call with an empty argument slice (`print_protos`), and a loop
  that swaps two constants takes them as parameters
  (`stream_concat::seek_find`).
- A loop over a slice of slices (`&[&[u8]]`) stops Aeneas ("Nested
  borrows are not supported yet"), so `printf` builds its output a piece
  at a time (`put`).
- No parameter is named `stream` or `global`, and no enum variant `Slice`:
  in Lean each would hide a module or the slice type.

## Lints

As in `crates/misc`, whose README has the reasons for most lints: the modules
that are translated to Lean name the lints they cannot meet in `src/lib.rs`,
and `real`, which is not translated, meets them. These are expected here
only:

| Lint | Why a module expects it |
| --- | --- |
| `single_match`, `single_match_else`, `match_like_matches_macro` | Plain `match` on an enum is what the probes of Aeneas covered, and it is how every call through a C pointer is written here; `matches!` and `if let` chains would make some of them look different from the rest. |
| `bool_to_int_with_if` | The suggested `i32::from(b)` comes out of Aeneas as an axiom. |
| `mem_replace_with_default` | The suggested `core::mem::take` has no model in Aeneas; `replace` has. |
| `vec_init_then_push` | The suggested `vec![..]` is a boxed array turned into a `Vec`, which Aeneas does not read. |
| `ref_option`, `trivially_copy_pass_by_ref` | The enums that stand for C pointers are passed as `&T`, like the pointers. They are `Copy` only without `--cfg aeneas`, because Aeneas rejects the derived implementations. |
| `struct_excessive_bools` | `Stream` has the bit-fields of `struct stream`. |
| `manual_is_multiple_of`, `manual_unwrap_or_default`, `collapsible_match` | The suggested `is_multiple_of`, `unwrap_or_default` and match guards are outside what the Aeneas probes covered; `%`, a plain `match` and an `if` inside an arm are inside it. |
