# rmpv-mpv-sys

The C functions of mpv that the differential tests call, and the few
operations on C pointers that those tests need.

- `src/misc.rs` declares the functions of `misc/`, the entry points of the
  shims in `../misc-difftest/shim` and a few functions of the C library.
- `src/stream.rs` declares the functions of `stream/` and the entry points of
  the shims in `../stream-difftest/shim`.
- `src/common.rs` declares the functions of `common/` and the entry points of
  the shims in `../common-difftest/shim`.
- `src/lib.rs` has the `c!` macro that every C call goes through, and what
  copies a returned buffer, reads the context of a callback or hands a
  pointer to another thread.

The crate links nothing. The build scripts of `misc-difftest`,
`stream-difftest` and `common-difftest` compile the shims and link the tests with mpv.

## Why it is not in the workspace

The lint table of the workspace is
[full-lint](https://github.com/PhillipChaffee/full-lint)'s, which sets
`unsafe_code = "forbid"`. A crate cannot lower a `forbid`, and calling C is
not possible without `unsafe`. So all of it is here, in one small crate with
the same table except for `unsafe_code = "deny"`, and every other crate of the
repository is checked to have none. `make lint` runs Clippy on this crate
too, since the workspace's run does not reach it.

The functions here are safe for the compiler although some follow the pointer
they are given: the tests forbid `unsafe`, so they could not call them
otherwise. The documentation of each says what the pointer must be. That is
acceptable for test support and for nothing else, and only the differential
test crates depend on it.
