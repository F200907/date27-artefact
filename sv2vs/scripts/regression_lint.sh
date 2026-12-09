#!/usr/bin/env bash
# Structural regression: lint the IR of every translation that currently
# succeeds. The other regression scripts only check the exit code; this one
# measures whether a "pass" is actually a faithful translation.
#
#   ./scripts/regression_lint.sh            # summary + category histogram
#   ./scripts/regression_lint.sh --list     # also list the offending files
#   TESTS=realworld ./scripts/regression_lint.sh
#
# Full findings land in /tmp/verysmol_lint.ls (file, then its lint errors).
set -u
cd "$(dirname "$0")/.."

TESTS="${TESTS:-testcases}"
LOG=/tmp/verysmol_lint.ls
list=0
[ "${1:-}" = "--list" ] && list=1

: > "$LOG"
pass=0 dirty=0

for f in "$TESTS"/*.v "$TESTS"/*.sv; do
    [ -e "$f" ] || continue
    ./build/sv2vs "$f" >/tmp/lint_ir.txt 2>/tmp/lint_err.txt || continue
    [ -s /tmp/lint_err.txt ] && continue     # translation failure: not our business
    pass=$((pass + 1))
    # One invocation (exit code and messages can't disagree), via a file not a
    # $(...) variable: array4.v alone can produce more lint output than the
    # shell can hand to the next command, failing the run with E2BIG.
    python3 scripts/vs_lint.py /tmp/lint_ir.txt >/tmp/lint_out.txt 2>&1
    # "dirty" is the exit code (errors only): the contract and question
    # channels are pending grammar edits and open questions, not defects.
    if [ $? -ne 0 ]; then
        dirty=$((dirty + 1))
        echo "$f" >> "$LOG"
        sed 's|^/tmp/lint_ir.txt|  |' /tmp/lint_out.txt >> "$LOG"
        [ $list -eq 1 ] && echo "$f"
    fi
done

echo
echo "$dirty / $pass successful translations emit structurally invalid IR"
if grep -q 'LINTER BUG' "$LOG"; then
    echo
    echo "WARNING: vs_lint.py crashed on $(grep -c 'LINTER BUG' "$LOG") file(s)."
    echo "         Those counts are about the linter, not the translator:"
    grep 'LINTER BUG' "$LOG" | sed 's/^/         /' | sort -u | head -5
fi
echo
# Counted per file, not per occurrence: array4.v alone accounts for tens of
# thousands of lines, so raw counts would say more about file size than bug
# spread. Keyed on the rule id in `error[rule-id]:`, not the message text, so
# rewording a message can't split or merge rows. Filename lines are the
# unindented ones; every finding is indented by the sed above.
echo "categories (files affected):"
awk '
    /^[^ ]/                     { file = $0; next }
    match($0, /error\[[a-z0-9-]+\]/) {
        rule = substr($0, RSTART + 6, RLENGTH - 7)
        if (!seen[file SUBSEP rule]++) files[rule]++
    }
    END { for (r in files) printf "%7d  %s\n", files[r], r }
' "$LOG" | sort -rn
echo
echo "details: $LOG"
