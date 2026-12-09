#!/usr/bin/env bash
# setup.sh -- put the four executables where the run scripts look for them.
#
#   ./setup.sh                       # find them in a sibling source tree
#   ./setup.sh /path/to/sv2vs /path/to/vs_check /path/to/vs_bmc [nuXmv]
#
# Everything it does is create symlinks in bin/, so it is safe to re-run and
# equivalent to linking them by hand.
set -u
cd "$(dirname "$0")"
ART=$(pwd)
mkdir -p bin

link() { # link <name> <target>
	[ -x "$2" ] || return 1
	ln -sfn "$(cd "$(dirname "$2")" && pwd)/$(basename "$2")" "bin/$1"
}

if [ $# -ge 3 ]; then
	link sv2vs    "$1" || { echo "not executable: $1" >&2; exit 1; }
	link vs_check "$2" || { echo "not executable: $2" >&2; exit 1; }
	link vs_bmc   "$3" || { echo "not executable: $3" >&2; exit 1; }
	[ $# -ge 4 ] && link nuXmv "$4"
elif [ $# -ne 0 ]; then
	echo "usage: $0 [sv2vs vs_check vs_bmc [nuXmv]]" >&2; exit 1
else
	# Built in place: this artefact shipped inside the source tree.
	link sv2vs    ../sv2vs/build/sv2vs
	link vs_check ../bmc_nuxmv/target/release/vs_check
	link vs_bmc   ../bmc_nuxmv/target/release/vs_bmc
fi

. lib/tools.sh

ok=0
for t in sv2vs:"$SV2VS" vs_check:"$VS_CHECK" vs_bmc:"$VS_BMC" nuXmv:"${NUXMV:-}"; do
	name=${t%%:*}; path=${t#*:}
	if [ -n "$path" ] && [ -x "$path" ]; then
		printf '  %-9s %s\n' "$name" "$path"
	else
		printf '  %-9s MISSING\n' "$name"; ok=1
	fi
done

if [ "$ok" -ne 0 ]; then
	cat >&2 <<EOF

Not ready. Build the two tools and re-run with explicit paths:

  (cd <src>/sv2vs && ./scripts/cmake.sh && ./scripts/compile.sh)
  (cd <src>/bmc_nuxmv && cargo build --release)
  $ART/setup.sh <src>/sv2vs/build/sv2vs \\
      <src>/bmc_nuxmv/target/release/vs_check \\
      <src>/bmc_nuxmv/target/release/vs_bmc

nuXmv 2.2.0 is a separate download (nuxmv.fbk.eu); put it on \$PATH, pass it
as a fourth argument, or set \$NUXMV.
EOF
	exit 1
fi

echo
echo "Ready. Next: ./run-all.sh"
