#!/usr/bin/env bash
# run.sh -- the case-study table: one design, one property, three scheduling
# regimes.
#
#   ./run.sh              # 3 rows, well under a minute at the default k
#
# The design is `dec_temps.sv`, the paper's running example transcribed whole.
# The three rows are the checked-in `dec_temps.<scenario>.vs`, which are
# byte-identical apart from their `( atomic ... )` trailers:
#
#   preemptive   no ( atomic ) trailer at all -- every position is its own
#                transition. The standard read pedantically; Chen et al.
#   sample       ( atomic 0 2 3 4 ) and nothing else -- statements 1-3, the
#                three reads of the select, run without preemption; the rest of
#                the design keeps the finest grain. What the paper proposes
#   cooperative  ( atomic 0 1 2 3 4 5 6 7 8 ) ( atomic 1 1 2 ) -- whole bodies.
#                Loow, and what a simulator that runs a process to suspension
#                assumes
#
# The ATOMIC SETS column abbreviates those as <block label>:<first>-<last>.
#
# No translation happens on the measured path: the IR handed to the checker is
# what is in the tree, so a row can be re-opened by hand with nothing but
#
#   BMC_K=48 ../bin/vs_bmc < dec_temps.sample.vs
#
# `sv2vs` is used only to re-derive the two extremes and diff them, which is
# what keeps the checked-in IR from drifting off `dec_temps.sv`. That check is
# skipped, with a warning, when no translator is present.
#
# $BMC_K (default 48) is the bound in micro-steps; $BMC_TIMEOUT (default 120)
# the per-nuXmv-run budget in seconds.
set -u
set -o pipefail

cd "$(dirname "$0")"
. ../lib/tools.sh

[ -x "$VS_CHECK" ] || die "no vs_check at $VS_CHECK -- run ../setup.sh"
[ -x "$VS_BMC" ]   || die "no vs_bmc at $VS_BMC -- run ../setup.sh"
[ -n "$NUXMV" ] && [ -x "$NUXMV" ] ||
	die "nuXmv not found (capital X) -- set \$NUXMV or run ../setup.sh"

K=${BMC_K:-48}
out=../results/onehot
rm -rf "$out"; mkdir -p "$out"

# --- provenance -------------------------------------------------------------
# The two extremes are exactly what sv2vs emits for dec_temps.sv, and the middle
# scenario is the preemptive IR plus one trailer line. Nothing else may differ:
# three rows are only comparable if the design under them is the same design.
prov=skipped
if [ -x "$SV2VS" ]; then
	prov=ok
	"$SV2VS" dec_temps.sv > "$out/derived.preemptive.vs" 2>"$out/derived.err" ||
		die "sv2vs failed on dec_temps.sv: $(cat "$out/derived.err")"
	"$SV2VS" --simulator-order dec_temps.sv > "$out/derived.cooperative.vs" 2>"$out/derived.err" ||
		die "sv2vs --simulator-order failed on dec_temps.sv: $(cat "$out/derived.err")"
	for s in preemptive cooperative; do
		diff -u "$out/derived.$s.vs" "dec_temps.$s.vs" > "$out/derived.$s.diff" || {
			sed 's/^/    /' "$out/derived.$s.diff" >&2
			die "dec_temps.$s.vs is not what sv2vs emits for dec_temps.sv"
		}
	done
	# The middle scenario differs from the finest grain by exactly the granted set.
	diff <(cat dec_temps.preemptive.vs; echo '( atomic 0 2 3 4 )') \
	     dec_temps.sample.vs > "$out/derived.sample.diff" || {
		sed 's/^/    /' "$out/derived.sample.diff" >&2
		die "dec_temps.sample.vs is not dec_temps.preemptive.vs + ( atomic 0 2 3 4 )"
	}
else
	echo "warning: no sv2vs at $SV2VS -- running the checked-in IR unverified" >&2
fi

echo "design: dec_temps.sv    BMC_K=$K    BMC_TIMEOUT=${BMC_TIMEOUT:-120}s    provenance: $prov"
echo
printf '%-3s %-13s %-13s %-9s %-9s %6s  %-6s %s\n' \
       '#' SCENARIO 'ATOMIC SETS' EXPECT ACTUAL TIME RESULT WITNESS
printf '%.0s-' {1..96}; echo

fail=0; n=0

# scenario | expected verdict.  Row order is the paper's: finest grain first.
for row in 'preemptive|VIOLATED' 'sample|HOLDS' 'cooperative|HOLDS'; do
	scen=${row%%|*}; expect=${row##*|}
	n=$((n + 1))
	vs=dec_temps.$scen.vs
	[ -f "$vs" ] || die "missing $vs"

	# Compact the trailers for the table: `( atomic 0 2 3 4 )` -> `0:2-4`, i.e.
	# <block label>:<first>-<last> over flattened statement positions. The sets
	# are consecutive by construction (the encoder rejects any that are not), so
	# the endpoints lose nothing.
	sets=$(grep -o '( atomic [^)]*)' "$vs" |
	       awk '{ printf "%s%s:%s-%s", (NR > 1 ? " " : ""), $3, $4, $(NF-1) } END { print "" }')
	[ -n "$sets" ] || sets='(none)'

	if ! "$VS_CHECK" < "$vs" > "$out/$scen.check" 2>&1; then
		printf '%-3s %-13s %-13s %-9s %-9s %6s  %-6s %s\n' \
		       '' "$scen" "$sets" "$expect" CHECK-ERR - FAIL ''
		sed 's/^/    /' "$out/$scen.check" >&2
		fail=$((fail + 1)); continue
	fi

	start=$(date +%s)
	bmcout="$(BMC_K="$K" "$VS_BMC" < "$vs" 2>&1)"
	rc=$?
	elapsed=$(( $(date +%s) - start ))
	printf '%s\n' "$bmcout" > "$out/$scen.verdict"

	# vs_bmc exits 3 and prints nothing on stdout when nuXmv ran out of budget,
	# so a killed run cannot arrive here looking like a HOLDS.
	case "$bmcout" in
		HOLDS*)    actual=HOLDS ;;
		VIOLATED*) actual=VIOLATED ;;
		*)         [ "$rc" -eq 3 ] && actual=TIMEOUT || actual="ERR($rc)" ;;
	esac

	# A HOLDS that never evaluated the assertion is vacuous, not a proof. Read
	# `assert reached`; `time advanced` is a different and much weaker claim.
	vacuous=""
	case "$actual:$bmcout" in
		HOLDS:*"assert reached=no"*) vacuous=" VACUOUS" ;;
	esac

	# The witness column carries the measurement: a counterexample's depth for
	# VIOLATED, and for HOLDS the depth at which the assertion was reached, which
	# is what makes the bounded proof non-vacuous.
	case "$actual" in
	VIOLATED) witness="counterexample at $(sed -n '1s;.*/ \([0-9]*\) micro-steps.*;\1;p' <<<"$bmcout") micro-steps" ;;
	HOLDS)    witness="assert reached at $(sed -n '/assert reached=yes/s;.*reached=yes (witness depth [0-9]* states / \([0-9]*\) micro-steps.*;\1;p' <<<"$bmcout") micro-steps, bound $K" ;;
	*)        witness="" ;;
	esac

	if [ "$actual" = "$expect" ] && [ -z "$vacuous" ]; then
		result=ok
	else
		result="FAIL$vacuous"; fail=$((fail + 1))
	fi

	printf '%-3s %-13s %-13s %-9s %-9s %5ss  %-6s %s\n' \
	       "$n" "$scen" "$sets" "$expect" "$actual" "$elapsed" "$result" "$witness"
done

echo
echo "generated files in $(cd "$out" && pwd)"
if [ "$fail" -ne 0 ]; then
	echo "FAIL: $fail row(s) disagreed with the expected verdict" >&2
	exit 1
fi
echo "All rows matched."
