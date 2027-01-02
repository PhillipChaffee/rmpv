# rmpv-common

A safe Rust port of mpv's `common/` folder at the commit pinned in
`formal/mpv.lock.toml`: all 10 files, 197 of 197 functions. It has the two
aims of `crates/misc`, in the same order: behave exactly like mpv's compiled C
(`crates/common-difftest` checks this), and be Rust that Aeneas translates to
Lean function by function (`pilot/common-lean`).

## Layout

One module per C file with the same name, and one function per C function with
mpv's name and parameter order. Two files are long and have parts: `msg`, and
`encode_lavc`, whose `encoder` is one stream and whose `help` is
`encode_lavc_showhelp`. These modules have no C file in `common/`:

| Module | Holds |
| --- | --- |
| `host` | The trait `Host`: one method for each call `common/` makes outside itself. And `MsgHost`, the same for the logger alone. |
| `real` | `RealHost`, the `Host` the program runs, and the modules it calls. Left out of the translation: closures, `dyn` objects, locks, threads, floating point and system calls go here and nowhere else. See [The host of the program](#the-host-of-the-program). |
| `ffmpeg` | The objects, records and constants of libavcodec and libavformat. See [The objects of FFmpeg](#the-objects-of-ffmpeg). |
| `demux` | The fields that `common/` uses of `struct mp_codec_params`, `struct sh_stream`, `struct demux_packet` and `struct demux_attachment`; `STREAM_*` and `stream_type_name`. |
| `chmap` | `struct mp_chmap`, and the part of `audio/chmap.c` and `audio/chmap_avchannel.c` that `mp_codec_params_to_av` runs. |
| `avutil` | What `common/` uses of libavutil that is plain computation: `AVDictionary` as a list, `AVRational`, `AVChannelLayout`, `av_gcd`, `av_rescale_q`, `av_ts_make_time_string`. |
| `cdouble` | The operations of C on a `double`, and its conversions from and to a `float`, in integer arithmetic. |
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

A call from one file of `common/` to another is a plain call. The calls into
the logger (`mp_msg`, `mp_log_new`, `mp_msg_test`, `mp_msg_force_stderr`) are
the exception. They are methods of `Host`, so a theorem about a function that
logs says which messages it sends, and nothing about how `msg.c` prints them.

**A lock hands over what it guards.** `h.root_lock()` of `msg.c` returns the
state under the lock, and `h.root_unlock(root)` takes it back. So no function
reads the state without the lock. Between an unlock and the next lock another
thread may have changed it: a theorem gets a new value there, and knows of it
only what it assumes of the instance. `av_log_lock` gives the static variables
of `av_log.c` (`AvLogState`), and `encode_lock` what the lock of a
`struct encode_lavc_context` guards (`EncodePriv`). `encode_lavc.c` uses that
state without the lock too, before another thread has the context and after the
last one left. There the port calls `encode_take` and `encode_put`.

`rmpv-common` does not depend on `rmpv-stream`, although `playlist.c` and
`encode_lavc.c` call `stream/`. In C the two folders call each other, and
`stream/` is the one that should use this crate; see
[What stream can take from here](#what-stream-can-take-from-here).

### The host of the program

| Module of `real` | Holds |
| --- | --- |
| `global` | What a `struct mpv_global` points to. The program makes one with `mpv_global_new` from a log and the options of `encode_lavc.c`. |
| `logger`, `msg` | The locks, the thread and the files of `msg.c`, and `mp_msg` for the other files. A log finds its logger by its number. |
| `avlib`, `avutil` | The FFmpeg that the program installs with `avlib::install`, because this crate has no `unsafe` code. Without one there is no codec, format or option. `crates/common-difftest/src/av.rs` is such a library. `av_strerror` is in `avutil`. |
| `av_log`, `encode`, `stats` | The locks of these files, the standard error stream and the clocks. |
| `sync` | The lock and the table that the others share. |

The other folders of mpv are not ported. Until they are, these calls are
stand-ins:

| Folder | Stand-in |
| --- | --- |
| `demux/` | `demux_open_url` opens nothing, `demux_packet_pool_get` gives no pool, and `demux_copy_packet` fails as without memory. So `playlist_parse_file` finds no playlist, and a recorder drops its packets. |
| `options/` | `mp_get_user_path` expands `~/` and leaves `~~` paths as they are. The options of `encode_lavc.c` are those the global was made with. |
| `osdep/` | `terminal_in_background` is false and the size of the terminal is unknown, unless the program gives `LogHost::new` other functions. |
| `stream/` | `stream_create` and `open_output_stream` open nothing, so a second pass finds no log. |

## The objects of FFmpeg

There are two kinds.

**What FFmpeg changes behind a call is a number**, the C pointer:
`AvCodecContext`, `AvFormatContext`, `AvStream`, `AvIoContext`, `AvFrame`, and
`AvObject` for a `void *` that starts with an `AVClass *`. Two equal numbers
are two equal pointers, and the same number is both kinds: the C's
`void *avobj = avctx` is `AvObject { id: avctx.id }`. A field is read and
written by a method of `Host` (`avctx_codec_type`, `avctx_set_codec_type`), so a
theorem sees each access in its order.

**What only its owner writes is plain data**: `AvCodecParameters`, `AvPacket`,
and the rows of FFmpeg's tables (`AvCodec`, `AvCodecDescriptor`,
`AvOutputFormat`, `AvOption`). The first two have every field of the C struct,
because mpv copies them whole. `avcodec_parameters_free` is the end of the
value. A pointer inside `AvPacket` is a number, 0 for NULL: packets share their
buffers, and `mp_set_av_packet` compares and lends the pointers. `AvCodec::ptr`
and `AvOption::ptr` are the pointer too, to go on in a table.

## How C maps to Rust

The table of `crates/misc/README.md` holds here too. What is new:

| C | Rust |
| --- | --- |
| `struct mp_log *log` | `log: MpLog`, a number. |
| `mp_msg(log, lev, fmt, ...)`, `mp_err(log, ...)` and the other macros | `h.mp_msg(log, MSGL_ERR, fmt, &[CArg::Str(..), CArg::Int(..)])` |
| `printf` into a buffer: `snprintf`, `mp_snprintf_cat`, `mp_tprintf` | `clib::vsnprintf(buf, size, fmt, args)`, `common::mp_snprintf_cat`, `common::mp_tprintf_buf` |
| `double`, `float` | `u64` and `u32`, its bits. `a + b` is `double_add(a, b)`, `a < b` is `double_lt(a, b)`, `(int64_t)a` is `double_to_i64(a)`; `==` is `rmpv_misc::clib::double_eq`. |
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
| `struct mp_recorder *`, its sinks and their packets | `MpRecorder` by value. A `struct mp_recorder_sink *` is the place of the sink in it. |
| `struct encode_lavc_context *`, `struct mux_stream *` | `EncodeLavcContext`, which has the fields that no thread changes after `encode_lavc_init`, and the number of its lock. A `MuxStream` is a copy, because no field changes once an encoder has it. |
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
- `mux_packet` of `recorder.c` compares `max_out_pts` with the time of the
  packet before the shift, and `check_restart` takes it for the end of the
  output. So after a discontinuity the output goes on at the last time of the
  input, not where the output ended.
- `mp_recorder_create` leaves the `AVPacket` of each stream allocated if it
  fails after `add_stream`: `mp_recorder_destroy` frees them only for a
  recorder that was opened.
- `add_stream` and `encode_lavc_init` call two functions each in one
  initializer, whose order C leaves open. GCC keeps the order of the source.
- `encode_lavc_init` reads `options->file` without a test, so mpv crashes
  without `--o`. The port panics.
- An unknown name for `--of` is no error if the extension of the file is known.
- The message `setting metadata value '%s' for key '%s'` has the key and the
  value the wrong way round.
- `encoder_2pass_prepare` says that it disables pass 1 if it cannot read the
  log in pass 2, and disables nothing. Only a log that does not open clears the
  flag.
- `encode_lavc_getstatus` writes the last byte of the buffer, also for a
  `bufsize` of 0, where the port panics.

## msg.c

The calls of `MsgHost` are the calls of the C, in the C's order. A function
that the C calls with the lock held takes `root: &mut MpLogRoot`.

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
which other files know a log, and `RealHost` finds the root by it.

Differences to the C:

- The logs are in a table of the root, so `LogHost::mp_log_new` takes the lock
  of the root. The place of a log that was freed is not used again.
- `LogHost` keeps `root->log_file` in an atomic. In C it is a plain field that
  `update_loglevel` reads on any thread while the owner's thread changes it,
  which is a data race. For the same reason it sets `log_file_thread_active`
  with the lock.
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

If a new mpv adds a file `common/foo.c`, or changes one:

1. Write `src/foo.rs` after `formal/.mpv/common/foo.c` and the flags of the
   build (`formal/.mpv-build/harness.rsp`), not after the comments. The doc
   comment of a function starts with the C's name and says where the port
   differs. A `static` function is `pub` too, so that the tests reach it.
2. Port plain computation, as `av_gcd` is. For state, I/O, threads and FFmpeg's
   objects add a method to `host::Host`, and write it in `src/real/`.
3. Run `pilot/common-lean/translate.sh` and `lake build` early, when a few
   functions compile. [What Aeneas takes](#what-aeneas-takes) has the usual
   causes of a failure.
4. Test it as the README of `crates/common-difftest` says, with a planted bug
   per function.
5. Update the tables of the three READMEs, and run `make lint`, `make test` and
   `make difftest-common`.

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
- **"Nested borrows"** is a constant or `&[]` as an argument of a call inside an
  `if` or a loop. For a log call there are `host::mp_msg_text`, without an
  argument, and `host::mp_msg_str`, with one string. Else move the branch to a
  helper (`print_restore_cursor`, `take_playlist`).
- **No `return` from a loop** in a function that has another loop: "early
  returns inside of loops". Set a flag and end the loop (`mp_encoder_encode`).
- **No `match` that returns one of several byte strings** as `&'static [u8]`.
  Return a `Vec<u8>` (`stream_type_name`).
- **A parameter and a constant do not join**: `match codec { Some(c) => c,
  None => b"unknown" }` needs a copy (`codec_or_unknown`).
- **`let same = a == b` in a loop** becomes a proposition where Lean wants a
  `Bool`. Make the comparison a function that returns `bool` (`same_byte`).
- **No name of a module for a parameter or a local**: `tags` is `t` in
  `tags.rs`. In Lean the variable hides the module.
- **No model** for `mem::take`, `vec![..]`, `From`, `trailing_zeros`,
  `wrapping_neg`, `Vec::pop`, `Vec::remove` and `Vec::truncate`. Use
  `mem::replace` with `Vec::new()`, `push`, `as`,
  `63 - (v & 0.wrapping_sub(v)).leading_zeros()`, `0.wrapping_sub(x)` and a new
  list.
- **No model for `Result::is_err`**: it becomes an axiom, which
  `CommonChecks.lean` reports. Use a `match` (`append_args`).
- **`#[derive(Clone, Copy)]`** works on a struct of integers (`MpRect`). Other
  derived traits stay behind `cfg_attr(not(aeneas), ..)`.

## The functions

All functions of the `.c` files of `common/`, as `cargo run --release -p
mpv-cover -- diff common` lists them. It also finds one in `msg.h`,
`mp_msg_test`, which belongs to `msg.c`.

| File | Functions | Ported |
| --- | --- | --- |
| `av_common.c` | 25 | 25 |
| `av_log.c` | 7 | 7 |
| `codecs.c` | 5 | 5 |
| `common.c` | 22 | 22 |
| `encode_lavc.c` | 22 | 22 |
| `msg.c` | 45 | 45 |
| `playlist.c` | 31 | 31 |
| `recorder.c` | 10 | 10 |
| `stats.c` | 17 | 17 |
| `tags.c` | 13 | 13 |
| **Sum** | **197** | **197** |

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

As in `crates/misc` and `crates/stream`, whose READMEs have the reasons: the
modules that are translated to Lean name the lints they cannot meet in
`src/lib.rs`, and `real`, which is not translated, meets them. These are
expected here only:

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
| `question_mark` | `?` on an `Option` comes out of Aeneas as two axioms. |
| `bool_to_int_with_if`, `single_match_else` | See the README of `crates/stream`. |
| `suboptimal_flops` | The lint reads `if v < 0 { -v } else { v }` on an `i64` as floating point. It is `llabs`. |
