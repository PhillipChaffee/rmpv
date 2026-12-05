# rmpv-stream

A safe Rust port of mpv's `stream/` folder at the commit pinned in
`formal/mpv.lock.toml`, written like `rmpv-misc`: one module per C file, one
function per C function with mpv's name, and code that Aeneas can translate
to Lean where possible. The conventions of `crates/misc/README.md` apply.

## `network` and `cookies`

| C | Rust |
| --- | --- |
| `struct stream *s`, read for `s->global`'s `--metadata-codepage` | `meta_cp: &[u8]`, in the place of `s`. |
| `struct stream *s`, `struct mp_log *`, used only to log | Dropped. The port does not log. |
| `struct mpv_global *` handed on to `stream_read_file2` | Dropped. |
| `mp_icy_write_fn write_cb, void *ctx` | `write_cb: fn(&mut C, &[u8]), ctx: &mut C`. The slice carries the length. |
| `const char *buf, size_t len` | `buf: &[u8], len: usize`, with `len` at most `buf.len()`. |
| `struct mp_tags *`, NULL or allocated | `Option<tags::MpTags>`. |
| `cookie_list_t` linked list, built by prepending | `Vec<CookieListType>` in file order. The head of the C list is the last element. |
| `char **ptr` and `char *cols[7]` into the file's text | The text, and offsets into it. |

`tags` holds the part of `common/tags.c` that `network.c` calls.

`network::mp_url_unescape` and `network::hex2dec` are private copies of two
functions of `stream/stream.c`, which `mp_parse_content_disposition` calls.

`cookies::read_cookie_file` stands in for `stream_read_file2`: it reads a
local file and does not take a URL. It is the only function of the two
modules that Aeneas must keep opaque.

## What Aeneas needed

Found by running Charon, Aeneas and the Lean type checker on the two
modules. None changes behaviour; the differential tests were rerun after
each.

- `mp_icy_write_fn` is the trait `MpIcyWriteFn`, and `write_cb` a value of a
  type that implements it. Aeneas refuses the function pointer type
  `fn(&mut C, &[u8])` ("arrow types with locally quantified regions").
- The loop of `mp_parse_content_disposition` keeps copies of the `filename`
  and `filename*` values, where the C keeps views. With two more views of
  the header value alive across iterations, Aeneas "could not match the
  contexts" of the loop.
- `mp_icy_reset` and the end of a metadata block take a new `Vec` where the
  C sets a length to 0. Aeneas has no model of `Vec::clear`.
- The parameter `tags` of `mp_tags_set_bstr` is `t`. In the Lean file a
  variable named like a module hides the module, and `tags.MpTags` then no
  longer type-checks.
- The `switch` of `mp_icy_process` and the body of the header loop are
  helper functions (`icy_data`, `icy_len`, `icy_meta`, `disposition_param`,
  `disposition_filenames`, `disposition_ext_name`), which also keeps each
  function under the complexity limit.
- Charon must be told `--include rmpv_misc::cprintf::CArg`: the port builds
  `CArg` values for `bstr_xappend_asprintf` and `vsnprintf`, and Aeneas stops
  with a fatal error on a constructor of an opaque type.
- Charon must be told `--opaque rmpv_stream::cookies::read_cookie_file`.
- Without `--include rmpv_misc::_` every function of `rmpv-misc` is an axiom
  in the Lean file of this crate, because Charon keeps another crate's
  functions opaque.
