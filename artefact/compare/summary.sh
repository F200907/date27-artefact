#!/usr/bin/env bash
# summary.sh -- the four arms side by side, one outcome-class column each. No
# re-run and no nuXmv: it reads rows that already exist.
#
#   ./summary.sh                            # the checked-in rows, every arm
#   SUITE=<name> ./summary.sh               # the same, over another suite's rows
#   ./summary.sh ../results/<suite>/<arm>-full.tsv ...   # any run.sh output
#   ./summary.sh ic3 [rows.tsv ...]         # the unbounded rows, two tables
#   MARKDOWN=1 ./summary.sh                 # either table, as markdown
#
# A column is the OUTCOME/COUNT block run.sh printed at the end of the arm that
# produced it, in the same order. The trailing block is the agreement
# arithmetic -- rates, not counts: TIMEOUT and MEM-OUT move with machine load
# and are subtracted from a denominator rather than counted as disagreements, so
# two arms are only comparable by rate.
#
# TOTAL is the baseline's own result set -- the files `run.sh <arm> full` runs,
# `$4=="lv.out"` in expected.tsv (loow: 817 of 823 test cases; chen: 824).
# `reference/<arm>.tsv` is wider, because the `no-result` rows are merged into
# it. Those rows are split off rather than dropped and print under their own
# heading: blending them inflates NO-XLATE, ENCODE-LIMIT and TIMEOUT with files
# the baseline reached no verdict for, and leaves TOTAL - NO-REFERENCE reading
# as a result count it is not.
#
# `ic3` reads a different file in a different format (`name bmc_outcome ic3 ms`)
# and keys on column 3. Its two populations -- the HOLDS rows and the TIMEOUT
# rows -- print as separate tables: three denominators, never shared.
set -u

# The mode keyword is matched before abs() below, which would otherwise turn a
# bare `ic3` into $PWD/ic3 and fail the -s check with a confusing message.
MODE=bounded
if [ $# -gt 0 ] && [ "$1" = ic3 ]; then MODE=ic3; shift; fi

# Arguments are resolved against the caller's directory, before the cd below
# takes us to our own.
abs() { case "$1" in /*) printf '%s' "$1" ;; *) printf '%s/%s' "$PWD" "$1" ;; esac; }
args=()
for a; do args+=("$(abs "$a")"); done

cd "$(dirname "$0")"
die() { printf '%s\n' "$*" >&2; exit 1; }
. ./arms.sh
. ./suite.sh

# Default: the checked-in rows of $SUITE, one file per arm, in $ARMS order.
REF=$SUITE_DIR/reference
if [ ${#args[@]} -gt 0 ]; then
	set -- "${args[@]}"
else
	set --
	for a in $ARMS; do
		set -- "$@" "$REF/$a$([ "$MODE" = ic3 ] && printf -- -ic3).tsv"
	done
fi
if [ "$MODE" = ic3 ]; then
	fix='./run.sh <arm> full && ./ic3.sh <arm>, then copy into reference/'
else
	fix='./run.sh <arm> full, then copy into reference/'
fi
for f; do
	[ -s "$f" ] || { echo "no rows at '$f' -- $fix" >&2; exit 1; }
done

# DEAD-ASSERT is an IC3 verdict, not a run.sh outcome: it lives in column 3 of
# the -ic3 rows and never appears in the bounded table.
if [ "$MODE" = ic3 ]; then
	COL=3
	ORDER="PROVED DEAD-ASSERT NO-ANSWER VIOLATED ERROR NO-IR"
	TOTAL_LABEL=QUERIED
	TOTAL_MD='**queried**'
else
	COL=2
	ORDER="MISMATCH-FAIL MISMATCH-PASS MATCH-PASS MATCH-FAIL VACUOUS NO-REFERENCE
	       TIMEOUT MEM-OUT SOLVER-FAIL ENCODE-LIMIT IR-REJECT NO-XLATE"
	TOTAL_LABEL=TOTAL
	TOTAL_MD='**files**'
fi
MD=${MARKDOWN:-0}

# A markdown table takes exactly one alignment row, directly under the header;
# any later rule has to be a blank row or the table stops rendering as one.
ruled=0
rule() {
	if [ "$MD" = 1 ]; then
		if [ "$ruled" = 0 ]; then
			printf '|---'; for f; do printf '|---:'; done; printf '|\n'
			ruled=1
		else
			printf '|'; for f; do printf ' |'; done; printf '\n'
		fi
		return
	fi
	printf '%-18s' ----------------
	for f; do printf ' %16s' ----------------; done
	printf '\n'
}

row() { # row <label> <cell>...
	local label=$1; shift
	if [ "$MD" = 1 ]; then
		printf '| %s' "$label"
		for c; do printf ' | %s' "$c"; done
		printf ' |\n'
	else
		printf '%-18s' "$label"
		for c; do printf ' %16s' "$c"; done
		printf '\n'
	fi
}

names=()
for f; do n=$(basename "$f" .tsv); names+=("${n%-ic3}"); done

# table <guard> -- one whole table, over the rows matching an awk guard on the
# bmc_outcome column ("1" for all of them).
table() {
	local guard=$1 o
	ruled=0
	row "$([ "$MD" = 1 ] && echo outcome || echo OUTCOME)" "${names[@]}"
	rule "${files[@]}"

	for o in $ORDER; do
		cells=()
		for f in "${files[@]}"; do
			cells+=("$(awk -F'\t' -v o="$o" -v c="$COL" "$guard"' && $c==o' "$f" | wc -l)")
		done
		row "$([ "$MD" = 1 ] && echo "\`$o\`" || echo "$o")" "${cells[@]}"
	done

	rule "${files[@]}"
	cells=()
	for f in "${files[@]}"; do cells+=("$(awk -F'\t' "$guard" "$f" | wc -l)"); done
	row "$([ "$MD" = 1 ] && echo "$TOTAL_MD" || echo "$TOTAL_LABEL")" "${cells[@]}"
}

# Split each input on membership of the baseline's result set. Without
# expected.tsv there is nothing to split on and every row is scored, which is
# what an explicit list of run.sh outputs from a foreign suite wants anyway.
SPLIT=$(mktemp -d) || die 'mktemp -d failed'
trap 'rm -rf "$SPLIT"' EXIT
scored=() extra=() extra_rows=0 i=0
for f; do
	i=$((i + 1))
	: > "$SPLIT/$i.scored"; : > "$SPLIT/$i.extra"
	if [ -s "$EXPECTED" ]; then
		awk -F'\t' -v s="$SPLIT/$i.scored" -v x="$SPLIT/$i.extra" '
			FNR == NR { if ($1 !~ /^#/ && $4 == "lv.out") res[$1]; next }
			{ print > ($1 in res ? s : x) }' "$EXPECTED" "$f"
	else
		cat "$f" > "$SPLIT/$i.scored"
	fi
	scored+=("$SPLIT/$i.scored"); extra+=("$SPLIT/$i.extra")
	[ -s "$SPLIT/$i.extra" ] && extra_rows=1
done
set -- "${scored[@]}"
files=("${scored[@]}")

# extras <guard> -- the rows outside the result set, counts only. No rate: there
# is no baseline verdict to agree with, so every denominator would be empty.
extras() {
	[ "$extra_rows" = 1 ] || return 0
	printf '\n'
	local h="rows outside $BASELINE's result set -- no reference verdict, no rate"
	[ "$MD" = 1 ] && printf '**%s**\n\n' "$h" || printf '%s\n' "$h"
	files=("${extra[@]}")
	table "$1"
	files=("${scored[@]}")
}

# ic3_score <guard> -- the IC3 verdict scored against $EXPECTED, by one.sh's
# rules. A PROVED needs no second query to count as reached: vs_bmc reports it
# only when IC3 also refutes `!seen`.
#
# Counts, and deliberately no rate: ic3.sh never queries the rows whose bounded
# verdict was VIOLATED, so MATCH-FAIL and MISMATCH-PASS are absent by
# construction and a percentage over what remains would be a share of a
# denominator with the disagreements removed.
ic3_score() {
	local guard=$1 label
	[ -s "$EXPECTED" ] || {
		echo "no '$EXPECTED' -- skipping the scored rows" >&2; return; }
	rule "${files[@]}"
	for label in MATCH-PASS MISMATCH-PASS MATCH-FAIL MISMATCH-FAIL VACUOUS 'no claim'; do
		cells=()
		for f in "${files[@]}"; do
			cells+=("$(awk -F'\t' -v label="$label" '
				FNR==NR { if ($1 !~ /^#/) want[$1] = $2; next }
				'"$guard"' {
					e = want[$1]; if (e == "") e = "NONE"
					if      ($3 == "DEAD-ASSERT")            n["VACUOUS"]++
					else if (e == "NONE")                    n["no claim"]++
					else if ($3 == "PROVED")
						n[e == "PASS" ? "MATCH-PASS" : "MISMATCH-PASS"]++
					else if ($3 == "VIOLATED")
						n[e == "PASS" ? "MISMATCH-FAIL" : "MATCH-FAIL"]++
					else                                     n["no claim"]++
				}
				END { printf "%d", n[label] + 0 }' "$EXPECTED" "$f")")
		done
		row "$([ "$MD" = 1 ] && echo "→ \`$label\`" || echo "-> $label")" "${cells[@]}"
	done
}

# Two populations, two tables: a bounded pass made unconditional, against a row
# that had no bounded claim at all. A shared denominator would read PROVED as a
# share of both. Column 2 is TIMEOUT on exactly the second population.
if [ "$MODE" = ic3 ]; then
	heading() { [ "$MD" = 1 ] && printf '**%s**\n\n' "$1" || printf '%s\n' "$1"; }
	heading 'HOLDS rows -- a bounded pass, re-asked without the bound'
	table '$2!="TIMEOUT"'
	ic3_score '$2!="TIMEOUT"'
	if [ "$(cat "${files[@]}" | awk -F'\t' '$2=="TIMEOUT"' | wc -l)" -gt 0 ]; then
		printf '\n'
		heading 'TIMEOUT rows -- no bounded verdict; IC3 does not unroll'
		table '$2=="TIMEOUT"'
		ic3_score '$2=="TIMEOUT"'
	fi
	extras 1
	exit 0
fi

table 1

# Agreement, per the four MATCH-*/MISMATCH-* classes only. Everything else
# reached no claim and stays out of both numerator and denominator.
for label in 'verdicts' 'agree' 'overall'; do
	cells=()
	for f; do
		cells+=("$(awk -F'\t' -v label="$label" '
			$2=="MATCH-PASS"    {mp++}
			$2=="MATCH-FAIL"    {mf++}
			$2=="MISMATCH-FAIL" {xf++}
			$2=="MISMATCH-PASS" {xp++}
			function pct(a, b) { return b ? sprintf("%.1f%%", 100*a/b) : "n/a" }
			END {
				v = mp+mf+xf+xp
				if      (label == "verdicts") printf "%d", v
				else if (label == "agree")    printf "%d", mp+mf
				else                          printf "%s", pct(mp+mf, v)
			}' "$f")")
	done
	row "$([ "$MD" = 1 ] && echo "**$label**" || echo "$label")" "${cells[@]}"
done

extras 1
