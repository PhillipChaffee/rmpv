# rmpv-common-difftest

Differential tests of `rmpv-common` against mpv's C. Each test runs mpv's
compiled code and the port on the same generated inputs and compares every
result and every output.

```bash
make difftest-common   # builds mpv if needed, then runs every test
```

The build is that of `crates/misc-difftest`, whose README says what the tests
need and how a missing mpv build is handled. The build script is shared:
`build.rs` includes `../misc-difftest/build_common.rs` and names this crate's
shims.

## What is compared with what

- An exported function is called in `libmpv.a`.
- A `static` function gets a `dt_*` wrapper in `shim/static_*.c`, which
  includes the mpv source file, as in `crates/misc-difftest`.
- A variadic function gets a wrapper in `shim/common_shim.c` that takes the
  arguments in slots. `src/slots.rs` makes the slots from the port's `CArg`s,
  so a test states the arguments once.
- **Messages.** The tests are linked with `--wrap=mp_msg`, so each call of
  `mp_msg` from any file of mpv reaches `shim/msg_shim.c`. It stores the log,
  the level and the formatted text while a test records, and passes the call
  on to mpv otherwise. `log::c_messages` and `log::port_messages` return what
  each side logged. No core of mpv is needed, and the log may be any number.
- **Locks, threads and files of the logger.** `shim/static_msg.c` compiles
  `msg.c` with functions of its own in place of the calls to pthread, stdio,
  the terminal, the clock and the path options. Each writes a line to a trace.
  The tests' implementation of `MsgHost` (`tests/difftest/msg/world.rs`) writes
  the same lines for the port. After every call the tests compare the two
  traces, which have each lock, unlock, wait and broadcast in order with what
  was written in between, and then the whole state. Nothing blocks: a wait
  does what the test says another thread does meanwhile. Both sides check that
  no lock is taken twice. What needs two real threads is in
  `tests/difftest/msg/files.rs` and in `crates/common/tests/loom.rs`.
- **Calls into FFmpeg.** The tests are linked with `--wrap` for each function
  of FFmpeg that the C calls. `shim/av_shim.c`, `shim/av_log_shim.c` and
  `shim/mux_shim.c` write the call and its arguments to a text and pass it on.
  `src/av.rs` is the FFmpeg of the port and calls the same functions, so
  `av::recorded` returns the calls of either side in one form, and a test
  compares them in their order. A `Script` lets chosen calls fail, as they do
  without memory. Calls and messages are two lists; their order among each
  other is compared only for `exit`.
- **Objects of FFmpeg.** Each side gets a codec context of its own.
  `dt_avctx_show` prints one with all its options, and the two texts must be
  equal after the call.
- **The lock of `av_log.c`.** Each recorded call says whether the lock was
  held.
- **Recording and encoding.** `src/mux.rs` runs `recorder.c` and
  `encode_lavc.c` on both sides, each with a folder of its own and the same
  random options, streams and calls. Messages, calls into FFmpeg and calls into
  `stream/` and `demux/` are one record there, in their order. The tests compare
  that record, every field of the context after each call, and the bytes of the
  files that were written.
- **Views.** Where the C returns a part of its input, the test compares where
  the part starts and ends, not only its bytes.
- **The calls of `playlist_parse_file`** outside `common/` go to
  `shim/playlist_shim.c`, also with `--wrap`. A test scripts what
  `demux_open_url` finds. Each call is recorded among the messages, so their
  order is compared too. `host::ScriptHost` does the same for the port.
- **The lock, the clocks and the thread of `stats.c`** go to
  `shim/stats_shim.c` in the same way, down to `pthread_mutex_lock`,
  `pthread_self`, `pthread_getcpuclockid` and `clock_gettime` of the C library.
  A test scripts the answers of the clocks, failures included, and compares how
  many of them each side took.
- **Objects that point to each other** (`playlist.c`) have a number on both
  sides. After each call both sides write down the state of every object, freed
  ones included, and the two texts are compared.
- **Where the C dies.** `playlist_asserts` and `stats_asserts` run the C in a
  forked process, and the port must panic where that process ends by a signal and nowhere else.
- `cdouble` is compared with the C's operations on a `double`, compiled with
  mpv's flags (`shim/cdouble_shim.c`), and `avutil` with the libavutil that
  the build links with.

Each line `difftest <function>: <n> inputs agree` names the C function.

| File | What it covers |
| --- | --- |
| `tests/difftest/codecs.rs` | `codecs.c`, with the messages of `mp_select_decoders` and `mp_print_decoders`. |
| `tests/difftest/tags.rs` | `tags.c`, on tags whose keys may repeat, and keys around the 320 bytes of the buffer in `mp_tags_filtered`. |
| `tests/difftest/msg/` | `msg.c`: each static function, 20000 random sequences of up to 39 calls on a whole logger, a full log file buffer, and a run with real threads and files. |
| `tests/difftest/common.rs` | `common.c`, with times around whole and half milliseconds. |
| `tests/difftest/playlist.rs` | `playlist.c`, on two lists with runs of entries of one path, and entries that only partly have an `original_index`; `mp_file_url_to_filename`. |
| `tests/difftest/stats.rs` | `stats.c`, on contexts whose entries have any state and partly the same full name, one call at a time and in sequences; `format_file_size`. Also the lock and the thread clock of `RealHost`, the clock against the C's. |
| `tests/difftest/clib.rs` | `qsort` of the C library against `clib::qsort`: the result and the pairs it compares, in their order, with comparison functions that contradict themselves. |
| `tests/difftest/recorder.rs` | `recorder.c`: random sequences of packets, discontinuities and ends of streams into the muxers of FFmpeg, and the version text. |
| `tests/difftest/encode_lavc.rs` | `encode_lavc.c`: whole sessions from `encode_lavc_init` to `encode_lavc_free` with the encoders of FFmpeg, both passes, the help texts, and each static function. |
| `tests/difftest/cdouble.rs` | Each operation on a `double`, and the conversions from and to a `float`: subnormals, overflow, NaNs, and sums and products halfway between two values. |
| `tests/difftest/avutil.rs` | The dictionary, `av_strerror`, the fractions, the rescaling of times and packets, `av_ts_make_time_string` and `av_channel_layout_from_mask`. `av_gcd` runs under `mp_gcd`. |
| `tests/difftest/av_common.rs` | `av_common.c`: every codec, format and protocol of the library, its calls and what they leave in a context. `codec_lists` also shows that each codec has a name, which the port relies on. |
| `tests/difftest/av_log.rs` | `av_log.c`: messages, `init_libav` and `uninit_libav` in random order on one state, and libraries of other versions. |
| `tests/difftest/chmap.rs` | The functions of `audio/` that `av_common.c` needs. |

## Adding the tests of a file

For `common/foo.c`:

1. Declare its exported functions in `../mpv-sys/src/common.rs` under
   `// common/foo.c`, and structs that a test reads as `#[repr(C)]` structs.
   `ffi::borrow` follows a pointer.
2. If it has `static` functions, write `shim/static_foo.c`, which includes
   `common/foo.c` and has a `dt_*` wrapper for each. Name it in `build.rs`.
3. Write `tests/difftest/foo.rs` and name it in `main.rs`. One test or one
   `run` per C function. Put the edges into the generators, and compare every
   output: the result, what pointers were written through, the struct after
   the call, the messages.
4. Plant at least one bug per function in `tools/mutate.py` and run
   `tools/mutate.py foo.rs`. Each must be caught.

## Planted bugs

`tools/mutate.py` changes one line of the port at a time and expects the test
named with it to fail. `tools/planted_bugs.py` in the root of the repository says
what counts as caught, for the three difftest crates:

```bash
crates/common-difftest/tools/mutate.py            # every planted bug
crates/common-difftest/tools/mutate.py tags.rs    # only those in tags.rs
```

## Limits

- The inputs keep what the C asserts, and do not overflow an `int`, which C
  leaves undefined: no corner of a rectangle is past 2^29, `mp_lcm` gets no 0,
  `mp_strerror_buf` never gets `INT_MIN`, and `mp_append_utf8_bstr` gets no
  number from 2^31 on, where the C shifts by more than the number's width.
- `mp_format_double` is not called with a precision near `INT_MAX`, where the
  C writes through NULL and the port panics.
- `qsort` is not run with a failing `malloc`, where glibc sorts with a heap.
- Where `printf` fails, glibc may have written a part of the text. The port
  leaves the buffer as it was. No format of mpv fails unless its text is longer
  than `INT_MAX`.
- `mp_msg_log_buffer_resize` is not called on a ring where the C reads a slot
  without an entry, and a sequence on the logger ends before a call on which
  the C fails the assertion of `prepare_prefix`.
- `mp_msg` is not called with a negative level, with which the C writes outside
  `partial`.
- `uninit_libav` is called with NULL only before the first `init_libav`; later
  the C would free a log twice. `mp_codec_info_from_av` gets a context with a
  codec and a descriptor, which the C reads without a test.
- Some encoders and muxers of FFmpeg are left out, each with its reason at the
  test: the muxer of NUT aborts on timestamps far apart, libx264 and dca do not
  encode the same frames to the same bytes each time, and vorbis can give empty
  packets for ever once it is flushed. No test gives a frame to an encoder of subtitles, where
  libavcodec crashes, or an empty log to the second pass, which libavcodec reads
  past its end.
- FFmpeg is the version the build links with. Its tables are compared whole,
  so another version would be compared whole too, but the numbers in
  `rmpv_common::ffmpeg` are those of this one.
- Which of two NaNs an operation returns is the compiler's choice, so the
  tests then only ask for a NaN.

## Lints

As `crates/misc-difftest`: see its README.
