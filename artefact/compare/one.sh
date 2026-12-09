#!/usr/bin/env bash
# one.sh -- carry one corpus file through the pipeline, print one TSV row.
# run.sh invokes it once per file under `xargs -P`; everything arrives in the
# environment.
#
# Row:  name  outcome  verdict  k  reached  ms  detail
#
# Kept in $IRDIR per corpus file, so a row can be explained without a re-run:
# `<file>.vs` (the IR nuXmv was asked about), `<file>.out` (the deciding vs_bmc
# invocation, ladder rung included), `<file>.err` (a refusal's stderr).
#
# A HOLDS counts as a pass only with `assert reached=yes`; classify() scores
# that against $EXPECTED's PASS / FAIL / NONE.
set -u

f=$1
src=$CORPUS/$f
ir=$IRDIR/$f.vs

t0=$(date +%s%N)
emit() {
	local t1
	t1=$(date +%s%N)
	printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
		"$f" "$1" "$2" "$3" "$4" "$(((t1 - t0) / 1000000))" "$5"
}

# The detail column carries only what the other six do not: uniform prefixes go,
# `(corpus/<file>#L:C)` keeps just `(#L:C)` because the file is column 1, and a
# VIOLATED keeps its trace length alone. Forced onto one tab-free line, so a row
# survives `cut -f`.
trim() {
	printf '%s' "$1" | head -1 | tr '\t' ' ' | sed -E \
		-e 's/^error: //' \
		-e 's/^vs_bmc: encoder error: //' \
		-e 's/^vs_bmc: [A-Z-]+: //' \
		-e 's/^VIOLATED: counterexample in (.*) \(≈.*$/\1/' \
		-e 's/^warn: corpus\/[^ ]*#([0-9]+) (.*)$/\2 (#\1)/' \
		-e 's/\(corpus\/[^#]*#/(#/'
}

# sv2vs warns about the construct it met before the error that actually stopped
# it, so the first line is often not the reason: take the first `error:` line.
# The fallback is line 1, which is right for slang elaboration failures -- those
# print no `error:` at all and their leading diagnostic says the most.
line1() {
	local l
	l=$(printf '%s' "$1" | grep -m1 '^error:')
	[ -n "$l" ] || l=$(printf '%s' "$1" | head -1)
	trim "$l"
}

# Missing from expected.tsv falls back to NONE rather than silently miscounting.
expected() {
	local e
	e=$(awk -F'\t' -v f="$f" '$1==f{print $2; exit}' "$EXPECTED")
	printf '%s' "${e:-NONE}"
}

# classify <nuxmv-verdict> -> outcome name. NONE means the baseline reached no
# verdict, so NO-REFERENCE keeps the file out of the agreement count entirely.
classify() {
	case $(expected) in
	NONE) printf 'NO-REFERENCE' ;;
	PASS)
		case $1 in
		VIOLATED) printf 'MISMATCH-FAIL' ;;
		HOLDS-REACHED) printf 'MATCH-PASS' ;;
		HOLDS-VACUOUS) printf 'VACUOUS' ;;
		esac
		;;
	FAIL)
		case $1 in
		VIOLATED) printf 'MATCH-FAIL' ;;
		HOLDS-REACHED) printf 'MISMATCH-PASS' ;;
		HOLDS-VACUOUS) printf 'VACUOUS' ;;
		esac
		;;
	esac
}

# Stage 1 -- translate, under the arm's translation half (arms.sh).
mkdir -p "$(dirname "$ir")"
if ! err=$("$SV2VS" ${SV2VS_FLAGS:-} "$src" 2>&1 >"$ir"); then
	printf '%s\n' "$err" >"$IRDIR/$f.err"
	emit NO-XLATE - - - "$(line1 "$err")"
	exit 0
fi

# Stage 2 -- IR well-formedness.
if ! cerr=$("$VS_CHECK" <"$ir" 2>&1); then
	printf '%s\n' "$cerr" >"$IRDIR/$f.err"
	emit IR-REJECT - - - "$(line1 "$cerr")"
	exit 0
fi

# Stage 3 -- the verdict. Climb until the assertion is reached: a HOLDS that
# never evaluated it is vacuous, so not an answer. VIOLATED and TIMEOUT are both
# final -- a counterexample at bound k is a real one, and a bound that already
# blew the budget will not get cheaper.
for k in $K_LADDER; do
	out=$(BMC_K="$k" BMC_TIMEOUT="$BMC_TIMEOUT" "$VS_BMC" $VS_BMC_FLAGS <"$ir" 2>&1)
	rc=$?
	# Overwritten per rung, so what survives is the invocation the outcome was
	# read from. The header names the rung: the row's `k` column and this file
	# must not be able to disagree.
	{ printf '== %s  k=%s  rc=%s  vs_bmc %s\n' "$f" "$k" "$rc" "${VS_BMC_FLAGS:-(no flags)}"
	  printf '%s\n' "$out"; } >"$IRDIR/$f.out"
	reached=$(printf '%s' "$out" | grep -o 'assert reached=[a-z]*' | cut -d= -f2)
	case $rc in
	0)
		[ "$reached" = yes ] &&
			{ emit "$(classify HOLDS-REACHED)" HOLDS "$k" yes -; exit 0; }
		;;
	1)
		emit "$(classify VIOLATED)" VIOLATED "$k" "${reached:--}" "$(line1 "$out")"
		exit 0
		;;
	3)
		emit TIMEOUT - "$k" - -
		exit 0
		;;
	4)
		# nuXmv took the model and then failed on it. Not IR-REJECT: nothing was
		# refused, so counting it as coverage would make coverage mean two things.
		# Exhausting $VM_LIMIT_GB splits off as its own outcome for the same
		# reason TIMEOUT is not SOLVER-FAIL -- a budget ceiling that was met, not
		# a model nuXmv could not handle.
		if printf '%s' "$out" | grep -q 'Out of memory allocating'; then
			emit MEM-OUT - "$k" - -
			exit 0
		fi
		emit SOLVER-FAIL - "$k" - -
		exit 0
		;;
	6)
		# The encoder's own resource limit. The IR was well-formed and nothing
		# was refused as unrepresentable; the model was simply bigger than the
		# encoder will build.
		emit ENCODE-LIMIT - "$k" - "$(trim "$(printf '%s' "$out" | grep -m1 'vs_bmc:')")"
		exit 0
		;;
	5)
		# --ic3 only. Distinct from VACUOUS: that one asks for a larger k, this
		# one says the assertion is unreachable in every reachable state.
		emit DEAD-ASSERT - - no -
		exit 0
		;;
	*)
		emit IR-REJECT - "$k" - "$(trim "$(printf '%s' "$out" | grep -m1 'vs_bmc:')")"
		exit 0
		;;
	esac
done

emit "$(classify HOLDS-VACUOUS)" HOLDS "$k" no -
