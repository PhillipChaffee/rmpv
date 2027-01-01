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
| `tests/difftest/common.rs` | `common.c`, with times around whole and half milliseconds. |
| `tests/difftest/playlist.rs` | `playlist.c`, on two lists with runs of entries of one path, and entries that only partly have an `original_index`; `mp_file_url_to_filename`. |
| `tests/difftest/stats.rs` | `stats.c`, on contexts whose entries have any state and partly the same full name, one call at a time and in sequences; `format_file_size`. Also the lock and the thread clock of `RealHost`, the clock against the C's. |
| `tests/difftest/clib.rs` | `qsort` of the C library against `clib::qsort`: the result and the pairs it compares, in their order, with comparison functions that contradict themselves. |
| `tests/difftest/cdouble.rs` | Each operation on a `double`: subnormals, overflow, NaNs, and sums and products halfway between two values. |
| `tests/difftest/avutil.rs` | `av_dict_get` and `av_strerror`. `av_gcd` runs under `mp_gcd`. |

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
named with it to fail:

```bash
crates/common-difftest/tools/mutate.py            # 152 of 152 planted bugs caught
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
- Which of two NaNs an operation returns is the compiler's choice, so the
  tests then only ask for a NaN.

## Lints

As `crates/misc-difftest`: see its README.
