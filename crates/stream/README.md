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
