# rmpv-misc-difftest

Differential tests of `rmpv-misc` against mpv's C. Each test runs one C
function and its port on the same generated inputs and compares every
result and every output: returned values, the position of returned views in
their buffer, buffers written in place, and files created.

```bash
make difftest      # builds mpv if needed, then runs every test
```

The tests need mpv's static build in `formal/.mpv-build` (`make mpv-build`).
Under a plain `cargo test` they run if that build exists. If it does not,
the build script prints a warning and the crate compiles without them.
`RMPV_REQUIRE_MPV_BUILD=1` turns the warning into an error;
`RMPV_MPV_BUILD` names another build directory.

## What is compared with what

- A function mpv exports is called in `libmpv.a`: the object mpv's own build
  compiled.
- A `static` function is not in the archive. `shim/static_*.c` includes the
  mpv source file and adds a `dt_*` wrapper for each static function. The
  file is compiled with the flags in `harness.rsp`, mpv's own code-generation
  flags. `objcopy` then makes every symbol but the wrappers local, so the
  second copy of the file's other functions is not used by anything else.
- A `static inline` helper from a header gets a wrapper in
  `shim/inline_shim.c`, which also holds wrappers for the functions that take
  or return `mpv_node` trees. Trees cross the boundary as bytes
  (`shim/dt_node.h`, `src/node_wire.rs`).
- `shim/variadic_shim.c` calls `snprintf`, `sscanf` and mpv's variadic
  `bstr_xappend_asprintf` and `bstr_sscanf` with an argument list chosen at
  run time. It passes 24 integer slots and 8 doubles every time and lets the
  format pick, which the x86-64 calling convention makes exact; its comment
  says why.
- `shim/interpose.c` replaces libavutil's `av_random_bytes`, so that a test
  can fix the state `mp_rand_seed(0)` returns.

Inputs come from splitmix64 with a fixed seed per test, 100,000 per
function unless the test says why it runs fewer. They are biased towards
what the C branches on: empty strings, NUL bytes, bytes from 0x80 up,
ill-formed UTF-8, long digit runs, `0x` and `0b` prefixes, the limits of
`int` and `long long`, and the smallest and largest `double` values.

Each test prints `difftest <function>: <n> inputs agree`.

The tests of `dispatch.c`, `thread_pool.c` and `mp_cancel` compare what
one thread can observe exactly, after every step of a random sequence.
Where several threads run, they fix what can be fixed (work that waits on
a gate, a target thread that enters `mp_dispatch_queue_process` only when
asked) and compare outcomes that do not depend on the schedule; these
sample schedules and do not explore them. `crates/misc/tests/loom.rs`
(`make loom`) explores the port's schedules. Each threaded test runs under
`with_timeout`, so a hang fails the test, and `make difftest` runs under
`timeout`.

## Lints

The crate takes the workspace's lint table, `unsafe_code = "forbid"` included:
the declarations of the C functions, the `c!` macro that every call goes
through and what follows a C pointer are in `crates/mpv-sys`, which says why
it stands outside the workspace.

`tests/difftest/main.rs` and `src/lib.rs` name, for each module, the lints it
is expected to break: `unwrap_used` and its relatives, because a failed
expectation should stop the test, and the `cast_*` lints, because the
generated inputs wrap and lose digits on purpose.
