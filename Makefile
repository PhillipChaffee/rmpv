.PHONY: setup fmt lint lint-rest test mpv mpv-build proofs cover difftest difftest-stream difftest-common loom ci

MPV := formal/.mpv
# Only the top-level keys; later tables such as [libplacebo] have their own.
MPV_REPO := $(shell sed -n '/^\[/q; s/^repo = "\(.*\)"/\1/p' formal/mpv.lock.toml)
MPV_COMMIT := $(shell sed -n '/^\[/q; s/^commit = "\(.*\)"/\1/p' formal/mpv.lock.toml)

# One-time: install the lint tools and route git hooks through .githooks.
# Lean is installed separately, see formal/README.md.
setup:
	cargo install --locked taplo-cli
	./gates tools code hygiene
	git config core.hooksPath .githooks

fmt:
	cargo fmt --all
	taplo fmt

# full-lint's gates, without the two that run the tests.
lint: lint-rest
	./gates format lint doc cognitive file-length hygiene

# What full-lint does not check: the format of TOML files, the one crate that
# is not in the workspace (crates/mpv-sys/README.md), and the code that only
# `--cfg loom` compiles.
lint-rest:
	taplo fmt --check
	cargo clippy --manifest-path crates/mpv-sys/Cargo.toml --all-targets --locked -- -D warnings
	RUSTFLAGS="--cfg loom" CARGO_TARGET_DIR=target/loom \
		cargo clippy --locked -p rmpv-misc --all-targets -- -D warnings

test:
	cargo test --workspace --all-features --locked

# Fetch mpv at the commit pinned in formal/mpv.lock.toml.
$(MPV)/.git:
	git init -q $(MPV)

mpv: $(MPV)/.git
	git -C $(MPV) fetch -q --depth 1 $(MPV_REPO) $(MPV_COMMIT)
	git -C $(MPV) checkout -q --detach FETCH_HEAD

# Build mpv as a static library with libplacebo from source, into
# formal/.mpv-build. Installs missing apt packages when run as root.
mpv-build: mpv
	formal/build-mpv.sh

# Kernel-check every proof, reject invalid or stale coverage claims, then run
# the model against real mpv code and confirm planted bugs are caught.
proofs: mpv-build
	cd formal && lake build --wfail
	cargo run -q --release --locked -p mpv-cover -- check
	cargo run -q --release --locked -p mpv-fidelity

cover: mpv-build
	cargo run -q --release --locked -p mpv-cover -- report

# Run the Rust port of mpv's misc/ folder and mpv's compiled C on the same
# generated inputs. `make test` runs these too when the mpv build exists; this
# target builds it first and fails without it.
# `timeout` makes a hung run fail; the threaded tests also stop themselves.
difftest: mpv-build
	RMPV_REQUIRE_MPV_BUILD=1 timeout 3600 cargo test --release --locked -p rmpv-misc-difftest -- --show-output

# The same for the port of mpv's stream/ folder (crates/stream).
difftest-stream: mpv-build
	RMPV_REQUIRE_MPV_BUILD=1 timeout 3600 cargo test --release --locked -p rmpv-stream-difftest -- --show-output

# The same for the port of mpv's common/ folder (crates/common).
difftest-common: mpv-build
	RMPV_REQUIRE_MPV_BUILD=1 timeout 3600 cargo test --release --locked -p rmpv-common-difftest -- --show-output

# Run the threaded ports of misc/ and the logger of common/ under loom, which
# explores their thread schedules (tests/loom.rs of each crate). Its own
# target directory keeps the --cfg loom build from replacing the normal one.
loom:
	RUSTFLAGS="--cfg loom" CARGO_TARGET_DIR=target/loom timeout 1800 \
		cargo test --release --locked -p rmpv-misc --test loom -- --show-output
	RUSTFLAGS="--cfg loom" CARGO_TARGET_DIR=target/loom timeout 1800 \
		cargo test --release --locked -p rmpv-common --test loom -- --show-output

ci: lint test proofs difftest difftest-stream difftest-common loom
