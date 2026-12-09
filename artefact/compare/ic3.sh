#!/usr/bin/env bash
# ic3.sh -- re-ask an arm's undecided rows without a bound. A second pass over a
# run that already happened: it re-uses that run's rows and the IR it kept, so
# nothing is translated and nothing is BMC'd again.
#
#   ./run.sh <arm> full && ./ic3.sh <arm> # HOLDS + TIMEOUT -> <arm>-ic3.tsv
#   ./ic3.sh <arm> holds    [rows.tsv]   # just HOLDS      -> <arm>-ic3-holds.tsv
#   ./ic3.sh <arm> timeouts [rows.tsv]   # just TIMEOUT    -> <arm>-ic3-timeout.tsv
#
# Two classes of row are worth the query, and a full run does both:
#
#   HOLDS    a bounded pass is a claim only up to k; IC3 makes it unconditional
#   TIMEOUT  no bounded verdict at all, and IC3 does not unroll
#
# A VIOLATED at bound k is already a concrete finite trace and needs no
# unbounded confirmation, so those rows stay out. So do IR-REJECT and
# SOLVER-FAIL -- the same vs_bmc would refuse the same IR under --ic3 -- and
# NO-XLATE, whose .vs is empty by construction. The two subset keywords each
# write their own file, so a partial re-run cannot clobber the combined one.
#
# Row:  name  bmc_outcome  ic3  ms. No detail column -- every value it held
# restated the verdict; the per-row transcript is the `.ic3` file.
#
# The arm's own encode flags are re-used, so the query is about the same
# transition system the bounded verdict came from. $BMC_K is deliberately unset:
# --ic3 ignores it and says so on stderr.
set -u

# A rows path is resolved against the caller's directory, before the cd below
# takes us to our own. The arm name and the subset keyword are not paths.
abs() { case "$1" in /*) printf '%s' "$1" ;; *) printf '%s/%s' "$PWD" "$1" ;; esac; }
if [ $# -ge 1 ]; then
	arm=$1; shift
	args=()
	for a; do
		case $a in holds | timeouts) args+=("$a") ;; *) args+=("$(abs "$a")") ;; esac
	done
	set -- "$arm" ${args[@]+"${args[@]}"}
fi

cd "$(dirname "$0")"
. ../lib/tools.sh
. ./arms.sh
. ./suite.sh
require_tools

usage() {
	printf 'usage: %s <arm> [holds|timeouts] [rows.tsv]\n  arms: %s\n' "$0" "$ARMS" >&2
	exit 1
}
[ $# -ge 1 ] || usage
ARM=$1
arm_setup "$ARM" || { printf "unknown arm '%s'\n" "$ARM" >&2; usage; }
shift

# Matched before the rows argument, so it is never mistaken for a path.
MODE=both
if [ $# -ge 1 ]; then
	case $1 in holds | timeouts) MODE=$1; shift ;; esac
fi

ROWS=${1:-$RESULTS/$ARM-full.tsv}
IRDIR=${IRDIR:-${ROWS%.tsv}}
[ -s "$ROWS" ] || die "no rows at '$ROWS' -- ./run.sh $ARM full first"
[ -d "$IRDIR" ] || die "no kept IR at '$IRDIR' -- that run's results were removed"

JOBS=${JOBS:-8}
BMC_TIMEOUT=${BMC_TIMEOUT:-45}
VM_LIMIT_GB=${VM_LIMIT_GB:-20}
ulimit -v $((VM_LIMIT_GB * 1024 * 1024)) 2>/dev/null || true

# The HOLDS half keys on the verdict column, so it takes the NO-REFERENCE rows
# whose verdict was HOLDS too: worth proving unboundedly even with nothing to
# agree with. The TIMEOUT half has to key on the outcome column instead --
# TIMEOUT's verdict is `-` precisely because the ladder reached none.
case $MODE in
both)     SELECT='$3=="HOLDS" || $2=="TIMEOUT"'
          WHAT='the bound left undecided -- HOLDS only up to k, or no verdict at all'
          OUT=${OUT:-$RESULTS/$ARM-ic3.tsv} ;;
holds)    SELECT='$3=="HOLDS"';    WHAT='whose bounded verdict was HOLDS'
          OUT=${OUT:-$RESULTS/$ARM-ic3-holds.tsv} ;;
timeouts) SELECT='$2=="TIMEOUT"';  WHAT='the ladder reached no verdict on'
          OUT=${OUT:-$RESULTS/$ARM-ic3-timeout.tsv} ;;
esac

work=$(mktemp)
trap 'rm -f "$work"' EXIT
awk -F'\t' "$SELECT"'{print $1}' "$ROWS" > "$work"

n=$(grep -c . "$work" || true)
printf 'arm     %s -- %s\n' "$ARM" "$ARM_DESC"
printf 'flags   vs_bmc --ic3 %s\n' "${VS_BMC_FLAGS:-}"
printf 'rows    %s\n' "$ROWS"
printf 'ir      %s\n' "$IRDIR"
printf 'queries %s of %s rows -- the ones %s\n' \
       "$n" "$(grep -c . "$ROWS")" "$WHAT"
printf 'budget  %ss and %s GB per IC3 run, %s in flight\n\n' \
       "$BMC_TIMEOUT" "$VM_LIMIT_GB" "$JOBS"
[ "$n" -gt 0 ] || die "no matching rows in '$ROWS' -- nothing to query"

one() { # one <name>
	local f=$1 ir=$IRDIR/$1.vs bmc out rc v t0 t1
	bmc=$(awk -F'\t' -v f="$f" '$1==f{print $2; exit}' "$ROWS")
	[ -s "$ir" ] || { printf '%s\t%s\tNO-IR\t0\n' "$f" "$bmc"; return; }
	t0=$(date +%s%N)
	out=$(BMC_TIMEOUT="$BMC_TIMEOUT" "$VS_BMC" --ic3 $VS_BMC_FLAGS <"$ir" 2>&1)
	rc=$?
	t1=$(date +%s%N)
	case $rc in
	0) v=PROVED ;;
	1) v=VIOLATED ;;
	5) v=DEAD-ASSERT ;;
	3 | 4) v=NO-ANSWER ;;
	*) v=ERROR ;;
	esac
	printf '%s\t%s\t%s\t%s\n' "$f" "$bmc" "$v" "$(((t1 - t0) / 1000000))"
	# NO-ANSWER is the outcome most in need of evidence and the least
	# self-explanatory, so every query keeps its transcript.
	{ printf '== %s  --ic3 %s  rc=%s\n' "$f" "${VS_BMC_FLAGS:-}" "$rc"
	  printf '%s\n' "$out"; } >"$IRDIR/$f.ic3"
}
export -f one
export VS_BMC VS_BMC_FLAGS IRDIR BMC_TIMEOUT ROWS

start=$(date +%s)
# shellcheck disable=SC2016
xargs -a "$work" -P "$JOBS" -n 1 bash -c 'one "$1"' _ > "$OUT"
printf 'wall %ds; per-file rows in %s\n\n' "$(($(date +%s) - start))" "$OUT"

# ---- summary -------------------------------------------------------------
awk -F'\t' -v arm="$ARM" -v mode="$MODE" '
	{ n++; ic3[$3]++; pair[$2 "\t" $3]++ }
	END {
		printf "%-14s %5s   %s\n", "IC3", "COUNT", "MEANING"
		printf "%-14s %5s   %s\n", "--------------", "-----", "-------"
		split("PROVED DEAD-ASSERT VIOLATED NO-ANSWER ERROR NO-IR", o, " ")
		m["PROVED"]      = "unbounded: no FAILED banner reachable, and the assert is reached"
		m["DEAD-ASSERT"] = "assertion unreachable in every reachable state -- no k would help"
		m["VIOLATED"]    = "IC3 found a counterexample the ladder did not reach"
		m["NO-ANSWER"]   = "IC3 did not converge -- no smaller bound to fall back on"
		m["ERROR"]       = "vs_bmc refused the IR"
		m["NO-IR"]       = "the run that produced these rows kept no IR for the file"
		for (i = 1; i <= 6; i++) printf "%-14s %5d   %s\n", o[i], ic3[o[i]] + 0, m[o[i]]

		printf "\n%-16s %-14s %5s\n", "BOUNDED", "UNBOUNDED", "FILES"
		printf "%-16s %-14s %5s\n", "----------------", "--------------", "-----"
		nb = split(mode == "timeouts" ? "TIMEOUT" \
		                              : "MATCH-PASS MISMATCH-PASS VACUOUS", b, " ")
		for (j = 1; j <= nb; j++)
			for (i = 1; i <= 6; i++)
				if (pair[b[j] "\t" o[i]])
					printf "%-16s %-14s %5d\n", b[j], o[i], pair[b[j] "\t" o[i]]

		# A TIMEOUT reached no bounded verdict, so nothing here upgrades one.
		if (mode == "timeouts")
			printf "\n%d of %d rows the ladder could not decide now have an unbounded answer" \
			       " (%d PROVED, %d DEAD-ASSERT, %d VIOLATED).\n",
			       ic3["PROVED"] + ic3["DEAD-ASSERT"] + ic3["VIOLATED"] + 0, n,
			       ic3["PROVED"] + 0, ic3["DEAD-ASSERT"] + 0, ic3["VIOLATED"] + 0
		else
			printf "\n%d of %d bounded passes are now unbounded proofs.\n", ic3["PROVED"] + 0, n
	}
' "$OUT"

exit 0
