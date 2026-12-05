# rmpv-stream-difftest

Differential tests of `rmpv-stream` against mpv's C, built and run like
`rmpv-misc-difftest`; see `crates/misc-difftest/README.md` for how the C is
reached, how inputs are generated and why the lint table differs.

```bash
RMPV_REQUIRE_MPV_BUILD=1 cargo test --release -p rmpv-stream-difftest -- --show-output
```

## `network.c` and `cookies.c`

- `shim/network_shim.c` builds an `mpv_global` with mpv's real option
  storage and a `struct stream` that points to it, so that the C reads
  `--metadata-codepage` the way it does in mpv. It also reads the defaults of
  `mp_network_conf`.
- `shim/static_network.c` reaches the static `header_to_utf8` and the fields
  of the private `struct mp_icy`.
- `shim/static_cookies.c` reaches the static `col_dup`, `parse_line` and
  `load_cookies_from`.
- The C reads a cookie file through mpv's stream layer. Most inputs reach it
  as a `hex://` URL, which needs no file; `tests/cookies.rs` also writes
  2,000 files and the cases the read decides (no file, a directory, the
  largest size and a byte more).
- `tools/mutate_net.py` plants 32 bugs in the two ports, one at a time, and
  checks that the test named with each fails.
