# rmpv

![coverage](https://coveralls.io/repos/github/PhillipChaffee/rmpv/badge.svg?branch=main)

A from-scratch media player in Rust, specified against [mpv](https://mpv.io).

Nothing plays yet. The repository currently holds the formal model of mpv and two
tools: `mpv-cover` measures how much of mpv that model accounts for, and
`mpv-fidelity` runs the model against mpv's real code. See [formal/](formal/README.md).

## Development

```bash
make setup    # install lint tools, enable the pre-commit hook
make fmt      # format Rust and TOML
make lint     # full-lint's gates and what they do not cover
make test
make proofs   # build mpv, kernel-check the Lean proofs, validate coverage claims, run the fidelity check
make cover    # coverage report against the pinned mpv commit
make ci       # everything CI runs
```

The lint rules are [full-lint](https://github.com/PhillipChaffee/full-lint)'s, at
the commit `.github/workflows/full-lint.yml` pins. `./gates` runs all of its
gates, `./gates list` prints them, and `Cargo.toml` gives the reason for each
place where this repository differs.

`make proofs`, `make cover` and `make ci` fetch mpv and libplacebo from the
network and build them. They run on Linux and need the packages listed in
[formal/README.md](formal/README.md#setup); `make proofs` and `make ci` also
need Lean.

## License

MIT, see [LICENSE](LICENSE). The code translated from mpv keeps mpv's license,
which is LGPL 2.1 or later for most of those files. That is the Rust in
`crates/misc`, `crates/stream` and `crates/common` and the Lean made from it
under `pilot/`.
