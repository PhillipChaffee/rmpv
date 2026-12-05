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
- A `static` function gets a `dt_*` wrapper in a `shim/static_*.c` file
  named after the C file (`static_stream.c`, `static_stream_file.c`,
  `static_stream_lavf.c`, `static_stream_aes_ctr.c`, ...), each of which
  includes the mpv source file, as in `crates/misc-difftest`.
  `stream_create_instance` has no wrapper: the second copy of `stream.c`
  has its own `stream_conf`, which the option system of the core does not
  know. It is called through `stream_create_with_args` with the backend
  named, which does nothing else on that path.
- `shim/stream_shim.c` holds the rest: an mpv core made with `mpv_create`
  (for a real `struct mpv_global` with the stream options set), a log
  buffer that collects what the C logs, accessors for the fields of
  `struct stream`, and a `stream_cb` client whose callbacks follow a script.
  `shim/lavf_shim.c` gives the port's side the libavformat that
  `libmpv.a` is linked with (`src/lavf.rs` installs it through
  `rmpv_stream::real::avlib`), and `shim/network_shim.c` holds what
  `tests/network.rs` and `tests/cookies.rs` need.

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
| `tests/difftest/file.rs` | `stream_file.c`: `mp_file_url_to_filename`, `mp_file_get_path`, `check_stream_network`, `get_size`, and `open_f` with its callbacks on real files, directories, devices, descriptors (`fd://`, `fdclose://`), pipes, FIFOs, files that are written and files that grow (`appending://`); `stream_read_file` and `open_output_stream` on files. |
| `tests/difftest/aes.rs` | `stream_aes_ctr.c`: the port's AES against libavutil's, `apply_keystream`, `parse_url`, and `open2` on every kind of inner stream. |
| `tests/difftest/lavf.rs` | `stream_lavf.c`: `av_dict_set`, `mp_set_avdict` and `mp_avdict_print_unset` against libavutil, `mp_setup_av_network_options` with every network option, `get_safe_protocols`, `get_unsafe_protocols`, `normalize_url`, and `open_f` with its callbacks on files, `data:` URLs, files written through libavformat, and an HTTP server with ICY metadata on the loopback address. |
| `tests/difftest/small.rs` | `stream_mpv.c`, `stream_avdevice.c`, `stream_mf.c`, `stream_edl.c` and `stream_env.c`. |
| `tests/difftest/files.rs` | Not a test: the sample files the others read. |
| `tests/network.rs`, `tests/cookies.rs` | `network.c` and `cookies.c`. |

Sizes and positions are drawn around what the buffering code branches on:
the buffer size (4096 bytes in most cores), half of it, the size of the
stream, and negative and far positions.

## Limits

- Nothing leaves the machine. The URLs that reach libavformat are files,
  `data:` URLs, URLs it refuses without a connection, and the test's own
  HTTP server on the loopback address.
- What libavformat logs by itself is dropped on both sides
  (`av_log_set_callback` in `shim/stream_shim.c`): mpv sends it to the
  first core of the process, which belongs to any test, and the port has
  no part in it.
- mpv keeps `MSGL_STATUS` messages out of the log buffer the C's messages
  are read from, so the tests log nothing at that level.
- `env://` reads variables that `.cargo/config.toml` sets for the test
  process: a test must not change its environment while other threads
  read it.
- The client API takes no `--name-append` option before the core runs, so
  `Env::with` sets such a list option whole, to what the port's options
  hold.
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
