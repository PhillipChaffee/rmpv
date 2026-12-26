#!/usr/bin/env bash
# Translate crates/stream to Lean with Charon and Aeneas.
#
# Usage: pilot/stream-lean/translate.sh [OUT_DIR]
#   AENEAS_DIST  the unpacked Aeneas release holding `charon` and `aeneas`
#                (default: /home/user/spike-aeneas/dist)
#
# Writes OUT_DIR/rec/RmpvStream.lean, the translation with -loops-to-rec (a
# Rust loop is a recursive Lean function), and copies it to StreamRec/ next
# to this script.
#
# Aeneas exits non-zero when it could not translate everything; the Lean
# file is still written, with axioms or `sorry` in place of what failed, so
# this script prints the exit code and the number of error lines and
# carries on. Read OUT_DIR/*/aeneas.log.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
dist="${AENEAS_DIST:-/home/user/spike-aeneas/dist}"
out="$(mkdir -p "${1:-$here/out}" && cd "${1:-$here/out}" && pwd)"
crate="$here/../../crates/stream"

# The crate depends on rmpv-misc. By default Charon gives a function of
# another crate no body. The modules of rmpv-misc that the stream code calls
# are named in `include`, so that the functions it reaches are translated
# again into this file, with their bodies. What rmpv-misc keeps out of its
# own translation is kept out here: the threaded modules and the host of
# rmpv-misc are excluded.
#
# What the port calls outside stream/ (the logger, mp_cancel, the global,
# a client's callbacks, the system calls, libavformat, the operations on a
# double, talloc_free) is a method of the trait rmpv_stream::host::Host.
# Aeneas makes the trait a structure and each function that reaches it
# takes an instance, so none of it is an axiom. The implementation the
# program runs, rmpv_stream::real, is excluded: it holds closures, `dyn`
# types, locks and floating point, and no translated function names it.
exclude=(
	rmpv_misc::thread_tools::_
	rmpv_misc::rendezvous::_
	rmpv_misc::threads::_
	rmpv_misc::dispatch::_
	rmpv_misc::thread_pool::_
	rmpv_misc::cscanf::_
	rmpv_misc::bstr::bstrtod
	rmpv_misc::bstr::bstr_sscanf
	# The host the program runs, with the tables behind the handle types
	# and the traits that stand for libavformat, and misc's.
	rmpv_stream::real::_
	rmpv_misc::real::_
	# It logs through misc's host; stream/ logs through its own
	# (network::charset_guess) and calls guess_charset.
	rmpv_misc::charset_conv::mp_charset_guess
)
include=(
	rmpv_misc::bstr::_
	rmpv_misc::clib::_
	rmpv_misc::common::_
	rmpv_misc::ctype::_
	rmpv_misc::path_utils::_
	rmpv_misc::charset_conv::_
	# A log call passes its printf arguments as a slice of CArg. The type is
	# kept so that the calls translate; the engine that reads it is not
	# reached.
	rmpv_misc::cprintf::CArg
)
args=()
for name in "${include[@]}"; do args+=(--include "$name"); done
for name in "${exclude[@]}"; do args+=(--exclude "$name"); done

# stream_read_partial reaches itself through a backend (a slice or a
# concatenation reads its inner stream), so the buffered reader and the
# backends are one group of mutually recursive functions. Lean cannot show
# that such a function is well defined when the call is inside a `loop`, so
# only the translation with -loops-to-rec is made.

translate() { # NAME, extra charon args..., then "--", then extra aeneas args
	local name="$1"
	shift
	local charon_extra=()
	while [ "$1" != "--" ]; do
		charon_extra+=("$1")
		shift
	done
	shift
	mkdir -p "$out/$name"
	(cd "$crate" && "$dist/charon" cargo --preset=aeneas --rustc-arg=--cfg=aeneas "${args[@]}" \
		"${charon_extra[@]}" --dest-file "$out/$name/rmpv_stream.llbc") >"$out/$name/charon.log" 2>&1 ||
		{
			cat "$out/$name/charon.log"
			exit 1
		}
	"$dist/aeneas" -backend lean -no-progress-bar -max-recdepth 100000 "$@" \
		-dest "$out/$name" "$out/$name/rmpv_stream.llbc" >"$out/$name/aeneas.log" 2>&1
	echo "$name: aeneas exit code $?, error lines:" \
		"$(sed 's/\x1b\[[0-9;]*m//g' "$out/$name/aeneas.log" | grep -c '^\[Error\]')"
}

translate rec -- -loops-to-rec
mkdir -p "$here/StreamRec"
cp "$out/rec/RmpvStream.lean" "$here/StreamRec/RmpvStream.lean"
