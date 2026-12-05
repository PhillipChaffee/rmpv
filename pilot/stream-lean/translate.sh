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
# own translation is kept out here: the printf engine and the float
# stand-ins are opaque, and the threaded modules are excluded.
#
# The stand-ins of this crate for code outside stream/ are opaque: their
# functions become declarations without a body, which is what a call out of
# the folder is on the C side too. The types a Stream holds are translated
# all the same (see `include`), so that Stream is defined without an axiom:
# each is plain data, or the number of an entry in a table of `handle`,
# which only the opaque functions reach.
#   msg     the logger (common/msg.h)
#   cancel  mp_cancel, which rmpv-misc ports with a mutex
#   global  mpv_global: options and the registered stream callbacks
#   client  the callbacks of a libmpv client (libmpv/stream_cb.h)
#   os      the system calls of stream_file.c and stream_env.c
#   avio    libavformat, which stream_lavf.c calls
#   cdouble the two operations on a double of stream_lavf.c
exclude=(
	rmpv_misc::thread_tools::_
	rmpv_misc::rendezvous::_
	rmpv_misc::threads::_
	rmpv_misc::dispatch::_
	rmpv_misc::thread_pool::_
	rmpv_misc::cscanf::_
	rmpv_misc::bstr::bstrtod
	rmpv_misc::bstr::bstr_sscanf
	# What stands for the libavformat library: traits used as `dyn` types,
	# which Aeneas does not take. Only the opaque avio module names it.
	rmpv_stream::avlib::_
	# The tables behind the handle types of the opaque modules below: their
	# signatures name closures, `dyn` types and the excluded MpCancel. Only
	# the bodies of opaque functions, and the destructors of the handle
	# types (opaque too), reach them.
	rmpv_stream::handle::_
	rmpv_stream::cancel::table::_
	rmpv_stream::client::table::_
	rmpv_stream::global::table::_
	rmpv_stream::avio::table::_
)
opaque=(
	rmpv_misc::cfloat::_
	rmpv_misc::cprintf::_
	rmpv_misc::os::_
	rmpv_stream::msg::_
	rmpv_stream::cancel::_
	rmpv_stream::global::_
	rmpv_stream::client::_
	rmpv_stream::os::_
	rmpv_stream::avio::_
	rmpv_stream::cdouble::_
)
include=(
	rmpv_misc::bstr::_
	rmpv_misc::clib::_
	rmpv_misc::common::_
	rmpv_misc::ctype::_
	rmpv_misc::path_utils::_
	rmpv_misc::charset_conv::_
	# A log call passes its printf arguments as a slice of CArg. The type is
	# kept so that the calls translate; the engine that reads it stays opaque.
	rmpv_misc::cprintf::CArg
	# The types of the fields of a Stream that the opaque modules define.
	rmpv_stream::msg::MpLog
	rmpv_stream::cancel::Cancel
	rmpv_stream::client::StreamCbInfo
	rmpv_stream::global::MpvGlobal
	rmpv_stream::avio::AvioContext
)
args=()
for name in "${include[@]}"; do args+=(--include "$name"); done
for name in "${exclude[@]}"; do args+=(--exclude "$name"); done
for name in "${opaque[@]}"; do args+=(--opaque "$name"); done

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
