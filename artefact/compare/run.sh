#!/usr/bin/env bash
# run.sh -- carry one semantics arm over a suite's corpus, end to end, and score
# it against that simulator's recorded verdicts.
#
#   sv2vs $SV2VS_FLAGS f.v | vs_check | BMC_K=$k vs_bmc $VS_BMC_FLAGS
#
#   ./run.sh <arm>                  # the 100-file sample (quick.list)  ~1 min
#   ./run.sh <arm> full             # every file the baseline ran
#   ./run.sh <arm> path/to/list     # any newline-separated list of basenames
#   SUITE=<name> ./run.sh <arm> full  # another suite; see suite.sh for the default
#
# Rows land in ../results/<suite>/<tag>.tsv with the IR beside them in
# ../results/<suite>/<tag>/, so any row can be re-opened afterwards.
#
# The run ends by diffing its outcomes against <suite>/reference/<arm>.tsv and
# exits non-zero if a row moved for a reason that is not the budget.
# SKIP_COMPARE=1 is for the runs that *generate* those reference rows.
#
# Knobs: JOBS (8), K_LADDER, BMC_TIMEOUT (45s), VM_LIMIT_GB (20), TAG.
set -u

# A file-list path is resolved against the caller's directory, before the cd
# below takes us to our own. The arm name and the mode keywords are not paths.
abs() { case "$1" in /*) printf '%s' "$1" ;; *) printf '%s/%s' "$PWD" "$1" ;; esac; }
if [ $# -ge 1 ]; then
	arm=$1; shift
	args=()
	for a; do
		case $a in quick | full) args+=("$a") ;; *) args+=("$(abs "$a")") ;; esac
	done
	set -- "$arm" ${args[@]+"${args[@]}"}
fi

cd "$(dirname "$0")"
. ../lib/tools.sh
require_tools
. ./arms.sh
. ./suite.sh

usage() {
	printf 'usage: %s <arm> [quick|full|path/to/list]\n  arms: %s\n' "$0" "$ARMS" >&2
	exit 1
}

[ $# -ge 1 ] || usage
ARM=$1
shift
arm_setup "$ARM" || { printf "unknown arm '%s'\n" "$ARM" >&2; usage; }

JOBS=${JOBS:-8}
K_LADDER=${K_LADDER:-"10 20 40 80 120 200"}
BMC_TIMEOUT=${BMC_TIMEOUT:-45}
# A *reported* budget, not a safety net: a run that hits it comes back MEM-OUT,
# so the ceiling is visible in the column instead of masquerading as
# SOLVER-FAIL. Lowering only -- a caller's tighter limit wins.
VM_LIMIT_GB=${VM_LIMIT_GB:-20}
ulimit -v $((VM_LIMIT_GB * 1024 * 1024)) 2>/dev/null || true

[ -d "$CORPUS" ]   || die "corpus '$CORPUS' not found"
[ -f "$EXPECTED" ] || die "expected verdicts '$EXPECTED' not found"

case "${1:-quick}" in
	quick) LIST=$SUITE_DIR/quick.list; list_name=quick; is_full=0
	       [ -f "$LIST" ] || die "suite '$SUITE' ships no quick.list -- ./run.sh $ARM full" ;;
	# @expected: the files the baseline reported a result for, per the source
	# column. Derived rather than read from a list, which not every suite ships.
	full)  LIST=@expected; list_name=full; is_full=1 ;;
	*)     LIST=$1; list_name=$(basename "$1" .list); is_full=0
	       [ -f "$LIST" ] || die "file list '$LIST' not found" ;;
esac
# The arm is part of the tag: a run must not overwrite the rows of the arm it
# exists to be compared against.
tag=${TAG:-$ARM-$list_name}

# Kept, not a mktemp that vanishes at exit: the .vs is what nuXmv actually
# answered about. Wiped per run and keyed on $tag, so two arms cannot collide.
OUT=$RESULTS/$tag.tsv
IRDIR=$RESULTS/$tag
mkdir -p "$RESULTS"
rm -rf "$IRDIR"; mkdir -p "$IRDIR" || die "cannot create '$IRDIR'"

# Comments and blanks are stripped so a list can document itself.
files=$IRDIR/.files
if [ "$LIST" = @expected ]; then
	awk -F'\t' '$4=="lv.out"{print $1}' "$EXPECTED" | sort > "$files"
else
	grep -v '^[[:space:]]*#' "$LIST" | grep . > "$files"
fi

export CORPUS IRDIR SV2VS VS_CHECK VS_BMC K_LADDER BMC_TIMEOUT VS_BMC_FLAGS \
       SV2VS_FLAGS EXPECTED VM_LIMIT_GB

n=$(grep -c . "$files")
printf 'arm     %s -- %s\n' "$ARM" "$ARM_DESC"
printf 'flags   sv2vs %s | vs_bmc %s\n' \
       "${SV2VS_FLAGS:-(none)}" "${VS_BMC_FLAGS:-(none)}"
printf 'suite   %s -- scored against %s\n' "$SUITE" "$EXPECTED"
printf 'corpus  %s\n' "$CORPUS"
printf 'files   %s (from %s)\n' "$n" \
       "$([ "$LIST" = @expected ] && echo "expected.tsv: every file $BASELINE ran" || echo "$LIST")"
printf 'ladder  k = %s, %ss and %s GB per nuXmv run, %s in flight\n\n' \
       "$K_LADDER" "$BMC_TIMEOUT" "$VM_LIMIT_GB" "$JOBS"

start=$(date +%s)
xargs -a "$files" -P "$JOBS" -n 1 ./one.sh > "$OUT"
elapsed=$(($(date +%s) - start))
printf 'wall %ds; per-file rows in %s\n\n' "$elapsed" "$OUT"

# ---- summary -------------------------------------------------------------
# Worst-news-first, every count against $n, so the rows a reader is tempted to
# skip cannot quietly inflate the headline. The last seven reach no claim and
# never count toward agreement.
printf '%-14s %5s   %s\n' OUTCOME COUNT 'MEANING'
printf '%-14s %5s   %s\n' -------------- ----- '-------'
for o in MISMATCH-FAIL MISMATCH-PASS MATCH-PASS MATCH-FAIL VACUOUS NO-REFERENCE \
         DEAD-ASSERT TIMEOUT MEM-OUT SOLVER-FAIL ENCODE-LIMIT IR-REJECT NO-XLATE; do
	c=$(awk -F'\t' -v o="$o" '$2==o' "$OUT" | wc -l)
	case $o in
	MATCH-PASS)    m="HOLDS, PASSED reached, $BASELINE PASSED -- agreement" ;;
	MATCH-FAIL)    m="VIOLATED, $BASELINE FAILED -- agreement" ;;
	MISMATCH-FAIL) m="VIOLATED but $BASELINE PASSED -- disagreement" ;;
	MISMATCH-PASS) m="HOLDS+reached but $BASELINE FAILED -- disagreement" ;;
	VACUOUS)       m='HOLDS but nothing asserted within k -- no claim either way' ;;
	NO-REFERENCE)  m="$BASELINE reached no verdict on this file -- nothing to agree with" ;;
	DEAD-ASSERT)   m='the assertion is unreachable in every reachable state (--ic3)' ;;
	TIMEOUT)       m='no verdict inside the budget' ;;
	# Split out of SOLVER-FAIL so raising $VM_LIMIT_GB has a column to move.
	MEM-OUT)       m="nuXmv exhausted the ${VM_LIMIT_GB} GB cap -- budget, not coverage" ;;
	SOLVER-FAIL)   m='nuXmv failed on a model it was given -- solver limit, not coverage' ;;
	ENCODE-LIMIT)  m='vs_bmc declined to build the model on size ($BMC_MAX_ATOMIC)' ;;
	IR-REJECT)     m='vs_check/vs_bmc refused the IR' ;;
	NO-XLATE)      m='sv2vs refused the source (translator scope)' ;;
	esac
	printf '%-14s %5d   %s\n' "$o" "$c" "$m"
done

count() { awk -F'\t' -v o="$1" '$2==o' "$OUT" | wc -l; }
match_pass=$(count MATCH-PASS); mismatch_fail=$(count MISMATCH-FAIL)
match_fail=$(count MATCH-FAIL); mismatch_pass=$(count MISMATCH-PASS)

reached=$((match_pass + mismatch_fail + match_fail + mismatch_pass))
match=$((match_pass + match_fail))

printf '\nverdict reached on %d/%d files; %d of those agree with the simulator.\n' \
       "$reached" "$n" "$match"

# Rates only for a whole-corpus run. A sample is not a representative one, so a
# rate over it would be meaningless; a sample run is a regression check instead.
if [ "$is_full" = 1 ]; then
	[ "$reached" -gt 0 ] &&
		printf 'agreement with %s: %d/%d (%d%%)\n' "$BASELINE" \
		       "$match" "$reached" "$((100 * match / reached))"
else
	printf '\nNo rates: the sample is not representative of the corpus.\n'
	printf 'Run `./run.sh %s full` for them.\n' "$ARM"
fi

# ---- the disagreements ---------------------------------------------------
# Both columns are the *verdict*, not the outcome class -- the outcome is our
# verdict already scored against theirs. A VACUOUS row has no verdict and is not
# a disagreement, so it never appears.
printf '\n'
awk -F'\t' -v md="${MARKDOWN:-0}" -v want_file="$EXPECTED" -v base="$BASELINE" '
	BEGIN {
		while ((getline line < want_file) > 0) {
			if (line ~ /^#/) continue
			split(line, f, "\t")
			want[f[1]] = f[2]
		}
		if (md) { printf "| file | our verdict | %s'"'"'s verdict |\n|---|---|---|\n", base }
		else {
			printf "%-26s %-32s %s\n", "DISAGREEMENT", "our verdict", base "'"'"'s verdict"
			printf "%-26s %-32s %s\n", "--------------------------", \
			       "--------------------------------", "---------------"
		}
	}
	function row(f, ours, theirs) {
		if (md) printf "| `%s` | %s | %s |\n", f, ours, theirs
		else    printf "%-26s %-32s %s\n", f, ours, theirs
		n++
	}
	$2 == "MISMATCH-FAIL" { row($1, sprintf("FAIL (VIOLATED, k=%s)", $4), "PASS") }
	$2 == "MISMATCH-PASS" { row($1, "PASS (HOLDS, assert reached)", "FAIL") }
	END { printf "\n%d disagreement(s); each is a result to explain.\n", n + 0 }
' "$OUT"

# ---- against the checked-in rows -----------------------------------------
# Outcome column only, over the files the two runs have in common. TIMEOUT and
# MEM-OUT are excluded on both sides -- whether a file meets a budget moves with
# machine load, so such a row is reported separately and does not fail the run.
# Everything else is deterministic and any change is a real one.
REF=$SUITE_DIR/reference/$ARM.tsv
if [ "${SKIP_COMPARE:-0}" = 1 ]; then
	printf '\nSKIP_COMPARE=1 -- not diffed against %s.\n' "$REF"
elif [ ! -f "$REF" ]; then
	printf '\nNo checked-in rows at %s -- nothing to diff against.\n' "$REF"
else
	printf '\nreference %s\n\n' "$REF"
	awk -F'\t' '
	  FNR==NR { r[$1] = $2; next }
	  !($1 in r) { next }
	  { common++
	    if (r[$1] == $2) { same++; next }
	    if (r[$1] ~ /^(TIMEOUT|MEM-OUT)$/ || $2 ~ /^(TIMEOUT|MEM-OUT)$/) {
	      budget++; bl = bl sprintf("  %-28s %-14s -> %s\n", $1, r[$1], $2); next
	    }
	    changed++; cl = cl sprintf("  %-28s %-14s -> %s\n", $1, r[$1], $2)
	  }
	  END {
	    printf "%d files in common; %d identical\n", common, same
	    if (budget) printf "\n%d row(s) moved across a budget (not a failure):\n%s", budget, bl
	    if (changed) { printf "\n%d row(s) CHANGED outcome:\n%s", changed, cl; exit 1 }
	    printf "\nEvery non-budget row reproduces the checked-in outcome.\n"
	  }
	' "$REF" "$OUT" || exit 1
fi

# A run that reproduced nothing is a failed run, whatever the other columns say.
[ "$match" -gt 0 ] || exit 1
exit 0
