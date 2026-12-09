#!/usr/bin/env bash
# tools.sh -- locate the four executables. Sourced by every run script.
#
# Resolution order per tool: $SV2VS / $VS_CHECK / $VS_BMC / $NUXMV if set,
# otherwise artefact/bin/<tool>. nuXmv additionally falls back to $PATH.
# `setup.sh` populates artefact/bin/ with symlinks; nothing else has to move.

ART=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

SV2VS=${SV2VS:-$ART/bin/sv2vs}
VS_CHECK=${VS_CHECK:-$ART/bin/vs_check}
VS_BMC=${VS_BMC:-$ART/bin/vs_bmc}
if [ -z "${NUXMV:-}" ]; then
	if [ -x "$ART/bin/nuXmv" ]; then NUXMV=$ART/bin/nuXmv
	else NUXMV=$(command -v nuXmv || true); fi
fi
export NUXMV

die() { printf '%s\n' "$*" >&2; exit 1; }

require_tools() {
	[ -x "$SV2VS" ]    || die "no sv2vs at $SV2VS -- run $ART/setup.sh"
	[ -x "$VS_CHECK" ] || die "no vs_check at $VS_CHECK -- run $ART/setup.sh"
	[ -x "$VS_BMC" ]   || die "no vs_bmc at $VS_BMC -- run $ART/setup.sh"
	[ -n "$NUXMV" ] && [ -x "$NUXMV" ] ||
		die "nuXmv not found (capital X) -- set \$NUXMV or run $ART/setup.sh"
}

# nuXmv legitimately wants tens of GB at deeper bounds, and several may run at
# once: cap each process's address space so a runaway run fails on its own
# instead of taking the machine into swap. Lowering only -- a caller's tighter
# limit wins.
ulimit -v 94371840 2>/dev/null || true
