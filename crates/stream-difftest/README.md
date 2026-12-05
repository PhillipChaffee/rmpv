# rmpv-stream-difftest

Differential tests of `rmpv-stream` against mpv's C. Each test runs mpv's
compiled stream code and the port on the same generated inputs and compares
every result and every output.

```bash
make difftest-stream   # builds mpv if needed, then runs every test
```

The build is that of `crates/misc-difftest`, whose README says what the
tests need and how a missing mpv build is handled. The build script is
shared: `build.rs` includes `../misc-difftest/build_common.rs` and names
this crate's shims.

## What is compared with what

- An exported function (`stream_read`, `stream_seek`, `stream_create`, ...)
  is called in `libmpv.a`.
- A `static` function gets a `dt_*` wrapper in `shim/static_stream.c`,
  `shim/static_stream_concat.c` or `shim/static_stream_slice.c`, each of
  which includes the mpv source file, as in `crates/misc-difftest`.
  `stream_create_instance` has no wrapper: the second copy of `stream.c`
  has its own `stream_conf`, which the option system of the core does not
  know. It is called through `stream_create_with_args` with the backend
  named, which does nothing else on that path.
- `shim/stream_shim.c` holds the rest: an mpv core made with `mpv_create`
  (for a real `struct mpv_global` with the stream options set), a log
  buffer that collects what the C logs, accessors for the fields of
  `struct stream`, and a `stream_cb` client whose callbacks follow a script.

`src/harness.rs` has the same on the port's side: `Env` is a core next to
the port's `MpvGlobal` with the same options, `Cb` is one scripted stream
on both sides, and `Pair` is a C stream next to a ported one.

After every call on a `Pair` the test compares:

- each scalar field of `struct stream`, and which of its pointers are set;
- the bytes in the ring buffer between `buf_start` and `buf_end`;
- the URL, the path and the name of the backend;
- the private data of a concatenation or a slice, and the same of every
  stream inside it;
- how often each callback of every scripted stream was called, and the
  offset it was left at;
- the lines both sides logged: level, name of the log and text.

## The tests

| File | What it covers |
| --- | --- |
| `tests/difftest/url.rs` | The functions that take no stream: `hex2dec`, `mp_url_unescape_inplace`, `mp_url_unescape`, `mp_url_escape`, `match_proto`, `check_origin`, `combine_origin`, `stream_get_proto_list`, `stream_has_proto`. |
| `tests/difftest/ops.rs` | Sequences of 60 random calls on one open stream of a random backend, alone or nested (a slice of a slice of a callback stream, a concatenation of those): every read, peek, seek and buffer function of `stream.c`, its static functions, calls straight to the backend's functions, changes of the fields other code may change, and `mp_cancel_trigger`. The functions of the backends run under these. |
| `tests/difftest/open.rs` | `stream_create_instance` with each backend named and any URL, flags and special argument; `stream_create_with_args` and `stream_create` without a backend named; `stream_concat_open`, `stream_memory_open`, `stream_read_file2`, `stream_read_file`, `open_output_stream`, `parse_slice_range`, `parse_byte_size`, `stream_print_proto_list`. |

Sizes and positions are drawn around what the buffering code branches on:
the buffer size (4096 bytes in most cores), half of it, the size of the
stream, and negative and far positions.

## Limits

- The port's `stream_list` has only the ported backends. A test without a
  backend named uses URLs that one of them takes, or refuses with
  `STREAM_ERROR`, after which the C tries no other. For any other URL the
  C goes on to `stream_file`, `stream_lavf` and the rest, and the two
  sides differ until those are ported. `stream_get_proto_list` and
  `stream_print_proto_list` are compared on the ported backends' part, and
  `stream_read_file` and `open_output_stream` on their results only.
- mpv's logging (`common/msg.c`) rewrites control characters and bytes
  that are not UTF-8. The port's stand-in does not, so the URLs of the
  tests are printable ASCII. Bytes of every value reach the streams as
  data.
- The inputs keep what the C asserts: no negative length, `keep` and `new`
  of `stream_resize_buffer` as its callers pass them, `seekable` true only
  on a stream with a `seek` function, a requested buffer size of at least
  one byte. Past an assertion the C aborts and the port panics; that is
  not tested.
- A URL longer than `INT_MAX / 8` bytes ("URL too large") is not tested.

## Lints

As `crates/misc-difftest`: see its README.
