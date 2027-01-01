#!/usr/bin/env bash
# Translate crates/common to Lean with Charon and Aeneas.
#
# Usage: pilot/common-lean/translate.sh [OUT_DIR]
#   AENEAS_DIST  the unpacked Aeneas release holding `charon` and `aeneas`
#                (default: /home/user/spike-aeneas/dist)
#
# Writes OUT_DIR/rec/RmpvCommon.lean, the translation with -loops-to-rec (a
# Rust loop is a recursive Lean function), and copies it to CommonRec/ next
# to this script.
#
# Aeneas exits non-zero when it could not translate everything; the Lean
# file is still written, with axioms or `sorry` in place of what failed, so
# this script prints the exit code and the number of error lines and
# carries on. Read OUT_DIR/rec/aeneas.log.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
dist="${AENEAS_DIST:-/home/user/spike-aeneas/dist}"
out="$(mkdir -p "${1:-$here/out}" && cd "${1:-$here/out}" && pwd)/rec"
crate="$here/../../crates/common"

# The crate depends on rmpv-misc. By default Charon gives a function of
# another crate no body. The modules of rmpv-misc that the port calls are
# named in `include`, so that the functions it reaches are translated again
# into this file, with their bodies.
#
# What the port calls outside common/ is a method of the trait
# rmpv_common::host::Host. Aeneas makes the trait a structure and each
# function that reaches it takes an instance, so none of it is an axiom.
include=(
	rmpv_misc::bstr::_
	rmpv_misc::cfloat::_
	rmpv_misc::clib::_
	rmpv_misc::codepoint_width::_
	rmpv_misc::codepoint_width_tables::_
	rmpv_misc::common::_
	rmpv_misc::cprintf::_
	rmpv_misc::ctype::_
	# common/playlist.c
	rmpv_misc::host::_
	rmpv_misc::msg::_
	rmpv_misc::path_utils::_
	rmpv_misc::random::_
	# common/stats.c
	rmpv_misc::node::_
)
exclude=(
	# The host the program runs: closures, `dyn` types, locks, system calls
	# and floating point. No translated function names it.
	rmpv_common::real::_
	rmpv_misc::real::_
	# They take an `f64` or the scanf engine, as in pilot/misc-lean.
	rmpv_misc::bstr::bstrtod
	rmpv_misc::bstr::bstr_sscanf
	rmpv_misc::random::mp_rand_next_double
)
args=()
for name in "${include[@]}"; do args+=(--include "$name"); done
for name in "${exclude[@]}"; do args+=(--exclude "$name"); done

mkdir -p "$out"
(cd "$crate" && "$dist/charon" cargo --preset=aeneas --rustc-arg=--cfg=aeneas "${args[@]}" \
	--dest-file "$out/rmpv_common.llbc") >"$out/charon.log" 2>&1 ||
	{
		cat "$out/charon.log"
		exit 1
	}
python3 "$here/rename_enums.py" "$out/rmpv_common.llbc" || exit 1
"$dist/aeneas" -backend lean -no-progress-bar -max-recdepth 100000 -loops-to-rec \
	-dest "$out" "$out/rmpv_common.llbc" >"$out/aeneas.log" 2>&1
echo "rec: aeneas exit code $?, error lines:" \
	"$(sed 's/\x1b\[[0-9;]*m//g' "$out/aeneas.log" | grep -c '^\[Error\]')"

mkdir -p "$here/CommonRec"
cp "$out/RmpvCommon.lean" "$here/CommonRec/RmpvCommon.lean"
