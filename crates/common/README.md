# rmpv-common

A safe Rust port of mpv's `common/` folder at the commit pinned in
`formal/mpv.lock.toml`. Ported so far: `codecs.c`, `tags.c`, `common.c`,
`playlist.c`, `msg.c`, `stats.c`, `av_common.c` and `av_log.c`, 165 of the
folder's 197 functions. It has the two aims of `crates/misc`, in the same
order: behave exactly like mpv's compiled C (`crates/common-difftest` checks
this), and be Rust that Aeneas translates to Lean function by function
(`pilot/common-lean`).

If you are here to port the next file, read [Adding a file](#adding-a-file)
and the row of your file in [What is left](#what-is-left).

## Layout

One module per C file with the same name (`msg` has four parts, because the
file is long), and one function per C function with
mpv's name and parameter order. These modules have no C file in `common/`:

| Module | Holds |
| --- | --- |
| `host` | The trait `Host`: one method for each call `common/` makes outside itself. And `MsgHost`, the same for the logger alone. |
| `real` | `RealHost`, the `Host` the program runs, and the modules it calls. Left out of the translation: closures, `dyn` objects, locks, threads, floating point and system calls go here and nowhere else. `real::logger` has the locks, the thread and the files of the logger, `real::msg` is `mp_msg` for the files that send messages, and `real::avutil` is libavutil's `av_strerror`. `real::avlib` is the FFmpeg that the program installs, and `real::av_log` the lock of `av_log.c` and the logger and process behind it. |
| `ffmpeg` | The objects, records and constants of libavcodec and libavformat. See [The objects of FFmpeg](#the-objects-of-ffmpeg). |
| `demux` | `struct mp_codec_params` of `demux/stheader.h`, the fields of `struct demux_packet` that `av_common.c` reads, and `STREAM_*`. |
| `chmap` | `struct mp_chmap`, and the part of `audio/chmap.c` and `audio/chmap_avchannel.c` that `mp_codec_params_to_av` runs. |
| `avutil` | What `common/` uses of libavutil that is plain computation: `av_gcd`; `AVDictionary` as a list with `av_dict_get`, `av_dict_set` and `av_dict_free`; `AVRational` with `av_q2d`, `av_inv_q`, `av_reduce` and `av_d2q`; `AVChannelLayout` with `av_channel_layout_from_mask`. |
| `cdouble` | The operations of C on a `double`, in integer arithmetic. |
| `clib` | `strnlen`, `vsnprintf` into a caller's buffer, and the `qsort` of glibc 2.39. The rest of the C library is in `rmpv_misc::clib`, `rmpv_misc::ctype` and `rmpv_misc::cprintf`. |
| `global` | `MpvGlobal`, the `struct mpv_global *`: a number. |
| `file_url` | What `common/` uses of `stream/` that is plain computation: `mp_file_url_to_filename`. |
| `m_option` | What `common/` uses of `options/m_option.c`: `format_file_size`. |

`misc/` calls `mp_log2`, `mp_round_next_power_of_2`, `mp_append_utf8_bstr` and
`mp_parse_escape`, so `rmpv_misc::common` has them, and `common` passes them on.

## The outside world: `Host`

A call out of `common/` (to mpv's other folders, to FFmpeg's state, to the
system) is a method of `host::Host`, named after the C function. A function
that reaches one is generic over the host and takes it first:

```rust
pub fn mp_strerror_buf<H: Host>(h: &mut H, buf: &mut [u8], buf_size: usize, errnum: i32)
```

Aeneas turns the trait into a structure with a field per method, and the
function into one that takes an instance, so the translation has no axiom for
the world outside. The program passes `&mut real::RealHost`.

A function that reaches only what `misc/` reaches (files, the working
directory, random bytes) takes the `Host` of `rmpv-misc` instead:
`playlist_entry_new` calls `rmpv_misc::path_utils::mp_normalize_path` as it is,
and `playlist_shuffle` calls `mp_rand_seed`.

A call from one file of `common/` to another is a plain call once both are
ported. Until then the callee is a method of `Host`. `mp_msg` is meant to stay
one: a theorem about a function that logs then says which messages it sends,
and nothing about how `msg.c` prints them.

`rmpv-common` does not depend on `rmpv-stream`, although `playlist.c` and
`encode_lavc.c` call `stream/`. In C the two folders call each other, and
`stream/` is the one that should use this crate; see
[What stream can take from here](#what-stream-can-take-from-here).

## The objects of FFmpeg

`av_common.c` fixed the shape for the files after it. There are two kinds.

**What FFmpeg changes behind a call is a number**, the C pointer:
`AvCodecContext`, and `AvObject` for a `void *` that starts with an
`AVClass *`. Two equal numbers are two equal pointers, and the same number is
both kinds: the C's `void *avobj = avctx` is `AvObject { id: avctx.id }`. A
field is read and written by a method of `Host` (`avctx_codec_type`,
`avctx_set_codec_type`), so a theorem sees each access in its order.

**What only its owner writes is plain data**: `AvCodecParameters`, `AvPacket`,
and the rows of FFmpeg's tables (`AvCodec`, `AvCodecDescriptor`, `AvOption`).
The first two have every field of the C struct, because mpv copies them
whole. `avcodec_parameters_free` is the end of the value. A pointer inside
`AvPacket` is a number, 0 for NULL: packets share their buffers, and
`mp_set_av_packet` compares and lends the pointers. `AvCodec::ptr` and
`AvOption::ptr` are the pointer too, to go on in a table.

For the next two files:

- **`recorder.c`**. The muxer, its streams and its `AVIOContext` are new
  numbers in `ffmpeg`. `add_stream` calls `mp_codec_params_to_av`, changes
  `codec_tag` and `video_delay` in the value, and gives it to a method that
  copies it to the parameters of a stream. `mux_packet` keeps the
  `AvPacket` of its stream by value, sets its `stream_index` after
  `mp_set_av_packet`, and passes it to `av_packet_clone` and
  `av_interleaved_write_frame`, which are methods. `mp_free_av_packet` takes
  it as `&mut Option<AvPacket>`. Extend `demux::DemuxPacket` with the fields
  that the recorder uses; `avpacket` is a copy of the packet it points to.
- **`encode_lavc.c`**. The encoder is an `AvCodecContext`, and `mp_set_avopts`
  takes it as an `AvObject`. Add a method for each further field (`flags`,
  `stats_in`, `time_base`) and call (`avcodec_open2`, `avcodec_send_frame`).
  The help texts need `AvOption::help`, `flags` and `unit`, and
  `av_codec_is_encoder` in `AvCodec`. `av_packet_rescale_ts` is computation
  and belongs in `avutil`.

`av_log.c` keeps its static variables in one struct, `AvLogState`. The lock
hands it out (`av_log_lock`) and takes it back (`av_log_unlock`); in between
any other thread may have changed it. Use the same for the mutex of
`encode_lavc.c`.

The program installs the libraries with `real::avlib::install`, because this
crate has no `unsafe` code. `crates/common-difftest/src/av.rs` is such a
library. Without one there is no codec, format or option.

## How C maps to Rust

The table of `crates/misc/README.md` holds here too. What is new:

| C | Rust |
| --- | --- |
| `struct mp_log *log` | `log: MpLog`, a number. |
| `mp_msg(log, lev, fmt, ...)`, `mp_err(log, ...)` and the other macros | `h.mp_msg(log, MSGL_ERR, fmt, &[CArg::Str(..), CArg::Int(..)])` |
| `printf` into a buffer: `snprintf`, `mp_snprintf_cat`, `mp_tprintf` | `clib::vsnprintf(buf, size, fmt, args)`, `common::mp_snprintf_cat`, `common::mp_tprintf_buf` |
| `double` | `u64`, its bits. `a + b` is `double_add(a, b)`, `a < b` is `double_lt(a, b)`, `(int64_t)a` is `double_to_i64(a)`; `==` is `rmpv_misc::clib::double_eq`. |
| `-a` and `fabs(a)` | `double_neg`, `double_abs`. mpv is built with `-fno-signed-zeros`: look at what the compiler made of a test for the sign. |
| `char *buf, size_t size` | `buf: &mut [u8], size: usize`, with room for `size` bytes. |
| A `bstr *dst` that may end up as a view of another argument | `BstrDst`: NULL, the view, or a buffer. |
| `char **list` ended by a NULL | `&[Vec<u8>]` without the NULL, and empty for NULL. |
| A NULL `const char *` the C tests for | `Option<&[u8]>` |
| A NULL `const char *` that only reaches `bstr0` | `&[u8]`, empty. |
| `struct mp_tags *`, `struct mp_decoder_list *` | `MpTags`, `MpDecoderList` by value or by reference. `talloc_zero` of one is `mp_tags_new()`, `mp_decoder_list_new()`. |
| A pointer to an `AVDictionaryEntry` | Its index. |
| `AVRational *tb` that may be NULL | `Option<AvRational>` |
| `char **kv`, pairs ended by a NULL | `&[Vec<u8>]` with an even length, and empty for NULL. |
| `av_malloc`ed `extradata` | A `Vec<u8>` with the 64 bytes of padding; `extradata_size` is without them. |
| `va_list` | `&[CArg]` |
| `exit(1)` | `h.exit(1)`, after which the function returns. |
| `struct playlist *`, `struct playlist_entry *` | `PlaylistPtr`, `EntryPtr`: the number of an object in the table `Playlists`, which each function of `playlist.c` takes first. A pointer that may be NULL is an `Option`. |
| `qsort(list, n, size, cmp)` | `clib::qsort(&mut list, table)`, where the table that the elements are numbers in implements `clib::Compar`. |
| `struct stats_ctx *`, `struct stat_entry *` | `StatsCtxPtr`, the number of a context in `StatsBase`, and `StatEntryPtr`, a context and a place in it. `global->stats` is an `Option<StatsBase>` of the caller. |
| `mp_mutex_lock(&lock)` and the other three | `h.mp_mutex_lock(lock)` at the same place. `&mut` already keeps other threads out, so the lock adds nothing to the port; it is there because the C makes the call. |
| `mp_assert(x)` | `assert!(x)`. In Lean the function fails there. |
| `a + b` on `int` where the C overflows, which C leaves undefined | Plain `a + b`. In Lean the function fails there. |

Where the port does something that looks wrong, the C does it:

- `mp_format_time_fmt` prints `-0.0` with `%f` as `0.000000`. The source says
  `time < 0 ? -time : time`, which is `-0.0` by the C standard. GCC makes it
  `fabs` because of `-fno-signed-zeros`.
- `mp_format_double` with `trim` and a precision of 0 cuts the zeros of the
  integer part: 100 becomes `1`.
- `mp_append_escaped_string` returns a part of its input for a text without
  escapes, although its comment promises a copy.
- `mp_tags_remove_bstr` skips the pair after one it removed.
- `mp_tags_filtered` cuts a key to 319 bytes.
- `resolve_positional_arg` reads a position with `strtol` into an `int`:
  `@4294967296` is `@0`, and so is `@` alone.
- `mp_pts_to_av` returns `AV_NOPTS_VALUE` for a time out of the range of an
  `int64_t`, because `llrint` of x86-64 returns `INT64_MIN` there. C leaves
  the value open.
- `mp_set_av_packet` casts the duration to `int64_t`. Out of its range, which
  C leaves undefined, the compiled code gives `INT64_MIN` and so does the port.
- `uninit_libav` leaves `log_root` as it was. With NULL for the global it
  frees that log twice after a first call. mpv passes its global.
- `log_print_prefix` outlives `uninit_libav`: after an unfinished line the
  first message of the next global has no prefix.
- `check_library_versions` calls the version functions in an initializer,
  whose order C leaves open. GCC keeps the order of the source.
- `cmp_unshuffle` is no order when only some entries have an
  `original_index`, which entries added after a shuffle do not have. C leaves
  the result of `qsort` undefined then. `clib::qsort` is the merge sort of glibc
  2.39, the version that the build links with (`ldd --version`), so the port
  gives what mpv gives there. mpv with another C library may give another
  list.
- `playlist_get_first_in_next_playlist` reads the path of `current` without a
  test for NULL. Without a current entry mpv crashes there: for `direction` -1
  if the playlist is completed and not empty, and for 1 if it is not started
  and its first entry has a `playlist_path`. The port panics.
- `playlist_transfer_entries` fails `mp_assert` if `current_was_replaced` is
  set and `current` is the last entry, because it then skips one place more.
- `playlist_transfer_entries_to` leaves `current` of the emptied playlist as
  it was, so it points to an entry of the other playlist.
- `playlist_entry_new` leaves `pl_index` 0 for an entry in no playlist, where
  `playlist.h` says it is negative.
- `stats_global_query` resets its entries if the last query was more than two
  seconds ago, but keeps `val_d`. The events counted before the pause are in the
  first number shown after it.
- `stats_global_query` turns the `double` of `stats_size_value` into an
  `int64_t`. C leaves that undefined for a value that does not fit. mpv's build
  gives `INT64_MIN` on x86-64, so the text is `-9223372036854775808 B`, also for
  a NaN, and the port gives the same.
- Two contexts can make one full name, as `a/b` with `c` and `a` with `b/c`.
  Their entries stay in the order of the contexts, because glibc's `qsort` is
  stable as long as it gets its memory. C does not promise it.
- The stats page reads `active` before it takes the lock. So another thread can
  miss the first query for a moment. In the port `&mut` rules that out.

## msg.c

The logger is shared by all threads of mpv. Its state is reached through two
kinds of lock, and the port makes that visible in the types.

**A lock hands over what it guards.** `h.root_lock()` returns the `MpLogRoot`,
and `h.root_unlock(root)` takes it back. A function that the C calls with the
lock held takes `root: &mut MpLogRoot`. So no function can read the state
without the lock, and the calls of `MsgHost` are the calls of the C, in the
C's order. Between an unlock and the next lock another thread may have changed
the state: a theorem about the port gets a new value there and knows nothing
of it but what it assumes of the instance.

| `struct mp_log_root` in C | Here |
| --- | --- |
| The fields under `lock`, and each log's `partial`, `max_level` and `terminal_level` | `MpLogRoot` |
| `log_file_thread_active`, under `log_file_lock` | The `bool` that `log_file_lock` returns. |
| `log_file_wakeup`, a condition variable | `log_file_wakeup_wait` and `log_file_wakeup_broadcast` |
| The ring of a buffer, under its own `lock` | `MpLogBufferState`, from `buffer_lock` |
| `level` and `wakeup_cb` of a buffer | `MpLogBufferRef`, in the root's list |
| `log_path`, `stats_path` and `log_file_buffer`, which only the thread of `mp_msg_init` uses | `MpLogOwner` |
| The atomic fields, and `log_file` | A method of `MsgHost` for each load and store |
| `struct mp_log *`, `struct mp_log_buffer *`, `FILE *` | `MpLog`, `MpLogBuffer`, `MpFile`: numbers. |

`MsgHost` is not a part of `Host`, because an instance of it is one
`struct mp_log_root`. `real::logger::LogHost` is the real one. A clone of it is
the same root for another thread. `LogHost::handle` makes the number under
which other files know a log, and `RealHost::mp_msg` finds the root by it.

Differences to the C:

- The logs are in a table of the root, so `LogHost::mp_log_new` takes the lock
  of the root, and a log lives as long as its root.
- `LogHost` keeps `root->log_file` in an atomic. In C it is a plain field that
  `update_loglevel` reads on any thread while the owner's thread changes it,
  which is a data race. For the same reason it sets `log_file_thread_active`
  with the lock.
- `osdep/terminal.c` and `options/path.c` are not ported. `LogHost` takes
  three functions of them as `Outside`, with a stand-in for each.
- Where the C reads a slot of a ring that holds no entry, the port panics.

Where the port does something that looks wrong, the C does it:

- `mp_msg_log_buffer_resize` turns the order of the entries around when the
  ring is full and has wrapped, or gets smaller: the newest comes first. A
  client sees this if mpv logged more than 100 messages before the client
  asked for `terminal-default`.
- The same function looks for the entries in the slots from 0 on. In a ring
  that starts later and is not full, those slots hold pointers to entries that
  are already freed. mpv never resizes such a ring: only the early buffer is
  resized, and nobody reads it before.
- `mp_msg_level` reads the log's counter and then its level, both with relaxed
  loads. A thread may see the new counter and the old level, and then drop a
  message or let one pass. The loads of x86-64 do not show this; those of ARM
  may. `tests/loom.rs` has a schedule for it (`stale_level`).
- The messages that are in the log file's buffer when its thread ends are
  lost, up to 100 of them.
- `is_status_output` is always true, because `term_msg_fileno` does not look
  at the level.
- `prepare_prefix` fails its assertion if the status line went to an output
  that is no terminal, and the output is a terminal at the next message. The
  difference can come from `mp_msg_force_stderr` while a status line stands.

`make loom` runs the port with its real locks under the schedules that loom
finds (`tests/loom.rs`).

## Adding a file

The steps for `common/foo.c`. Blocks marked per file keep the changes of two
people apart: put yours under a comment line `// common/foo.c`, in the
alphabetical order of the files.

1. **Read the C and its model.** `formal/.mpv/common/foo.c` and `foo.h`.
   Follow the source, not the comments, and the flags of the build
   (`formal/.mpv-build/harness.rsp`).
2. **Write `src/foo.rs`** and add `pub mod foo;` to `src/lib.rs`. Each function
   has a doc comment that starts with the C's name and says where the port
   differs. A `static` function is `pub` too, so that the tests reach it.
   Structs are plain data under
   `#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]`.
3. **Add to `host::Host`** a method for each call that leaves `common/`, and
   write it in `src/real/`. Do this only for state, I/O, threads and FFmpeg
   objects. Plain computation is ported, as `av_gcd` is.
4. **Translate early**, when a few functions compile:
   `pilot/common-lean/translate.sh`, then `lake build` there. Its output says
   which function has no body. [What Aeneas takes](#what-aeneas-takes) has the
   usual causes. If your file calls a module of `rmpv-misc` that is not in
   `include` in that script, add it.
5. **Test** in `crates/common-difftest`: declare the C in
   `crates/mpv-sys/src/common.rs`, put `static` functions in
   `shim/static_foo.c` and name it in `build.rs`, and write
   `tests/difftest/foo.rs`. Then plant a bug per function in
   `tools/mutate.py`. The README there has the details.
6. **Update** the tables of this file, of `crates/common-difftest/README.md` and
   of `pilot/common-lean/README.md`, and
   run `make lint`, `make test` and `make difftest-common`.

If the C and the port differ, or the C and its Lean model, stop and write down
the input and which side is wrong.

### Objects that point to each other

In C the entries and the playlists of `playlist.c` point to each other, and a
list that owns its entries does not fit: `playlist_entry_get_rel` and
`playlist_entry_unref` get only the entry and reach the playlist through it, a
removed entry lives on while it is `reserved`, and a transfer leaves `current`
of one playlist on an entry of another. So both kinds are in a table, and a
pointer is a number. `None` in the table is an object that was freed, and a
function that reaches it panics. A place is not used again, so each entry that
was freed still costs the size of an empty `PlaylistEntry`.

### What Aeneas takes

The lists in `crates/misc/README.md` and `crates/stream/README.md` hold. These
came up here:

- **No borrow of a borrow.** `&mut &[u8]` and `&[&[u8]]` do not translate.
  Return the rest of a view, and take `&[Vec<u8>]`.
- **A loop does not return a borrowed value.** Let it find an index or set a
  flag, and make the value after it (`mp_tags_get_bstr`,
  `mp_append_escaped_string_noalloc`).
- **"Could not match the contexts"** is a `&mut` or a borrow that lives across
  an `if`, a `||` or a `&&`. Move the condition or the branch to a helper
  (`ends_inside`, `select_entry`, `copy_cut`). The body of an outer loop is a
  helper in most cases.
- **A parameter and a constant do not join**: `match codec { Some(c) => c,
  None => b"unknown" }` needs a copy (`codec_or_unknown`).
- **`let same = a == b` in a loop** becomes a proposition where Lean wants a
  `Bool`. Make the comparison a function that returns `bool` (`same_byte`).
- **No name of a module for a parameter or a local**: `tags` is `t` in
  `tags.rs`. In Lean the variable hides the module.
- **No log call with an empty argument list (`&[]`) inside an `if let`** that
  code follows: "nested borrows". Move the block to a helper (`take_playlist`).
- **No model** for `mem::take`, `vec![..]`, `From`, `trailing_zeros`,
  `wrapping_neg`, `Vec::pop`, `Vec::remove` and `Vec::truncate`. Use `mem::replace` with
  `Vec::new()`, `push`, `as`, `63 - (v & 0.wrapping_sub(v)).leading_zeros()`,
  `0.wrapping_sub(x)` and a new list.
- **"Nested borrows"** is also a constant or `&[]` as an argument of a call
  inside an `if`. Move the branch to a helper (`print_restore_cursor`).
- **No model for `Result::is_err`**: it becomes an axiom, which
  `CommonChecks.lean` reports. Use a `match` (`append_args`).
- **`#[derive(Clone, Copy)]`** works on a struct of integers (`MpRect`). Other
  derived traits stay behind `cfg_attr(not(aeneas), ..)`.

## What is left

All functions of the `.c` files of `common/`, as `cargo run --release -p
mpv-cover -- diff common` lists them. It also finds one in `msg.h`,
`mp_msg_test`, which belongs to `msg.c`.

| File | Functions | State |
| --- | --- | --- |
| `codecs.c` | 5 | Ported |
| `tags.c` | 13 | Ported |
| `common.c` | 22 | Ported |
| `playlist.c` | 31 | Ported |
| `msg.c` | 45 | Ported |
| `stats.c` | 17 | Ported |
| `av_common.c` | 25 | Ported |
| `av_log.c` | 7 | Ported |
| `encode_lavc.c` | 22 | Ported |
| `recorder.c` | 10 | Ported |
| **Sum** | **197** | 197 ported |

What each open file needs from outside, and the shape proposed for it. The
proposals come from reading the C; no code stands behind them yet.

| File | Needs from outside | Proposed shape |
| --- | --- | --- |
| `encode_lavc.c` | A mutex, `AVFormatContext`, `AVCodecContext`, `AVStream` and `AVIOContext`, the options of `struct mpv_global`, `stream/` (the two-pass log file), the clock, `mp_msg_force_stderr`. Uses `tags.c` and `av_common.c`. | Last, after `av_common.c`. FFmpeg's objects are numbers, each call on them a method of `Host` with its error code as the result. The list of muxer streams and their state is plain data. Floating point is `cdouble`; `encode_lavc_getstatus` computes in `float`, so add those operations. |
| `recorder.c` | The muxer of libavformat, `demux_packet` and its pool (`demux/`), the log. Uses `av_common.c`. No lock, no thread. | `MpRecorder` owns its sinks, and a sink its queue of packets. A packet is plain data with a number for its buffers. The muxer is a number, as in `encode_lavc.c`; use the same methods of `Host`. Comparing and shifting timestamps is `cdouble`. |

Both follow [The objects of FFmpeg](#the-objects-of-ffmpeg).

The functions:

- `encode_lavc.c`: `encode_lavc_init`, `encode_lavc_set_metadata`,
  `encode_lavc_free`, `maybe_init_muxer`, `find_mux_stream`,
  `encode_lavc_expect_stream`, `encode_lavc_add_stream`,
  `encode_lavc_add_packet`, `mp_encoder_get_mux_timebase_unlocked`,
  `encode_lavc_discontinuity`, `encode_lavc_printoptions`,
  `encode_lavc_showhelp`, `encode_lavc_getstatus`, `encode_lavc_didfail`,
  `encoder_destroy`, `find_codec_for`, `encode_lavc_stream_type_ok`,
  `mp_encoder_context_alloc`, `encoder_2pass_prepare`,
  `mp_encoder_init_codec_and_muxer`, `mp_encoder_encode`,
  `mp_encoder_update_log`.
- `recorder.c`: `add_stream`, `mp_recorder_create`, `flush_packets`,
  `mux_packet`, `mux_packets`, `check_restart`, `mp_recorder_destroy`,
  `mp_recorder_mark_discontinuity`, `mp_recorder_get_sink`,
  `mp_recorder_feed_packet`.

## What stream can take from here

`rmpv-stream` was ported first and has parts of `common/` of its own. It can
depend on this crate later, once its translation and the proofs about it are
made anew:

| In `rmpv-stream` | Here |
| --- | --- |
| `tags`: `MpTags`, `mp_tags_new`, `mp_tags_set_bstr` | `tags`, whole. The struct and the two functions are the same. |
| `av_common`: `AvDictionary`, `AvDictionaryEntry`, `av_dict_new` | `avutil`, with the same structs, and with `av_dict_get`. |
| `av_common`: `av_dict_set`, `mp_set_avdict`, `mp_avdict_print_unset` | `avutil::av_dict_set`, and `av_common` for the other two. `mp_avdict_print_unset` takes the `Host` of this crate. |
| `stream_file`: `mp_file_url_to_filename`, and `stream`: `hex2dec`, `mp_url_unescape_inplace` | `file_url`, the same code. |
| `global`: `MpvGlobal` | `global`, the same number, which can be copied. |
| `msg`: the `MSGL_*` levels | `msg`, the same. |
| `msg`: `MpLog` with the name and the level of the log in it | `msg::MpLog` is a number. `stream/` reads the fields in its stand-in for `msg.c`, which the port of `msg.c` replaces. |

## License

LGPL 2.1 or later, as `Cargo.toml` says; the text is in `LICENSE`. This
crate is a translation of mpv's files. Nine of the ten `.c` files carry the
text "GNU Lesser General Public License ... either version 2.1 of the License,
or (at your option) any later version". `stats.c` has no header, nor have
`av_log.h`, `global.h`, `msg_control.h`, `recorder.h`, `stats.h` and `tags.h`.
mpv's `Copyright` file says that files without one "are usually licensed as
LGPLv2.1+", and lists none of `common/` among the files that are GPL only.

full-lint allows permissive licenses only. `deny.toml` at the root is its file
with an exception for this crate by name, so a dependency under the LGPL still
fails.

## Lints

As in `crates/misc` and `crates/stream`, whose READMEs have the reasons: the modules that are
translated to Lean name the lints they cannot meet in `src/lib.rs`, and
`real`, which is not translated, meets them. These are expected here
only:

| Lint | Why a module expects it |
| --- | --- |
| `manual_map` | The suggested `Option::map` takes a closure; the plain `match` is what the probes of Aeneas covered. |
| `collapsible_if` | The suggested `if let` with a second condition is outside those probes; two `if` are inside them. |
| `implicit_clone` | The suggested `clone` of a `Vec` has no body in Lean; `to_vec` has. |
| `mem_replace_option_with_none` | The suggested `Option::take` is outside the probes. |
| `redundant_pattern_matching` | The suggested `is_err` is an axiom in Lean. |
| `redundant_guards` | The suggested slice pattern `View([])` is outside those probes; `is_empty` in a guard is inside them. |
| `ref_option` | `&Option<Vec<u8>>` is the field of the struct as it is. `as_ref` and `as_deref` have no model. |
| `mem_replace_with_default` | `mem::replace` has a model in Aeneas, `mem::take` has none. |
| `manual_is_multiple_of` | The suggested `is_multiple_of` is outside them too. |
| `question_mark` | `?` on an `Option` comes out of Aeneas as two axioms. |
| `bool_to_int_with_if`, `single_match_else` | See the README of `crates/stream`. |
| `suboptimal_flops` | The lint reads `if v < 0 { -v } else { v }` on an `i64` as floating point. It is `llabs`. |
