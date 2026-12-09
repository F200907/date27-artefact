#!/usr/bin/env bash
# Entry point for the sv2vs test suite: did I break anything?
#
#   ./scripts/test.sh                # full suite (all layers)
#   ./scripts/test.sh unit           # just the fast unit layer (~1 s)
#   ./scripts/test.sh gate           # the hard pass/fail gates only
#   ./scripts/test.sh unit golden    # any explicit list of layers
#
# Orchestrates the per-layer scripts (scripts/unit.sh, scripts/regression_*.sh),
# each of which stays runnable on its own. This one decides what to run and
# prints a per-layer verdict plus an overall exit code.
#
# Two kinds of layer:
#
#   gate    binary pass/fail; a failure fails the whole run (exit 1).
#           -> unit, golden, reject
#   report  count-based corpus run with a known non-zero baseline (see
#           docs/testing.md). Prints the number to eyeball against it but
#           never fails the run by itself: "571 failures" is the expected
#           state, not a regression the exit code can judge.
#           -> lint, testcases, realworld
#
# Groups you can pass instead of individual layers:
#   fast    = unit
#   gate    = unit golden reject
#   corpus  = lint testcases realworld
#   all     = gate + corpus            (the default)
#
# Environment knobs are passed straight through to the underlying scripts:
#   UPDATE_GOLDEN=1   re-bless golden/*.vs (only affects the golden layer)
#   TESTS=<dir>       corpus dir for the lint layer (default testcases)
#   EXEC=<path>       sv2vs binary          (default ./build/sv2vs)
#   VS_CHECK=<path>   bmc_nuxmv grammar checker for golden layer 2
#
# To run the unit layer with a name filter (edit loop), call it directly:
#   ./scripts/unit.sh [-v] [filter]
set -u
cd "$(dirname "$0")/.."

EXEC="${EXEC:-./build/sv2vs}"
LOGDIR="${TMPDIR:-/tmp}/sv2vs-test.$$"
mkdir -p "$LOGDIR"
trap 'rm -rf "$LOGDIR"' EXIT

# name -> kind ("gate" | "report"), and name -> command.
declare -A KIND CMD
KIND[unit]=gate;       CMD[unit]="./scripts/unit.sh"
KIND[golden]=gate;     CMD[golden]="./scripts/regression_golden.sh"
KIND[reject]=gate;     CMD[reject]="./scripts/regression_reject.sh"
KIND[lint]=report;     CMD[lint]="./scripts/regression_lint.sh"
KIND[testcases]=report; CMD[testcases]="./scripts/regression_iverilog.sh"
KIND[realworld]=report; CMD[realworld]="./scripts/regression_realworld.sh"

# One representative summary line per layer, so the recap is a single grep.
declare -A SUMMARY_RE
SUMMARY_RE[unit]='^unit: '
SUMMARY_RE[golden]='regression: OK|GOLDEN (FAIL|MISMATCH|MISSING)|grammar conformance'
SUMMARY_RE[reject]='regression: OK|^REJECT '
SUMMARY_RE[lint]='structurally invalid IR'
SUMMARY_RE[testcases]='failures / '
SUMMARY_RE[realworld]='failures / '

ALL_LAYERS="unit golden reject lint testcases realworld"

expand() {
    case "$1" in
        all|"")   echo "$ALL_LAYERS" ;;
        gate)     echo "unit golden reject" ;;
        corpus)   echo "lint testcases realworld" ;;
        fast)     echo "unit" ;;
        iverilog) echo "testcases" ;;
        *)        echo "$1" ;;
    esac
}

layers=""
if [ "$#" -eq 0 ]; then
    layers="$ALL_LAYERS"
else
    for a in "$@"; do
        exp=$(expand "$a")
        for l in $exp; do
            if [ -z "${KIND[$l]+x}" ]; then
                echo "test.sh: unknown layer '$a'" >&2
                echo "  layers: $ALL_LAYERS" >&2
                echo "  groups: all fast gate corpus" >&2
                exit 2
            fi
            layers="$layers $l"
        done
    done
fi

if [ ! -x "$EXEC" ]; then
    echo "test.sh: no sv2vs binary at '$EXEC'."
    echo "         build it first:  ./scripts/cmake.sh && ./scripts/compile.sh"
    exit 1
fi

overall_fail=0
declare -A STATUS SUMM

for l in $layers; do
    echo
    echo "--- ${KIND[$l]}: $l ---"
    log="$LOGDIR/$l.log"
    # stream output live AND capture it for the recap.
    ${CMD[$l]} 2>&1 | tee "$log"
    rc=${PIPESTATUS[0]}

    if [ "${KIND[$l]}" = "gate" ]; then
        if [ "$rc" -eq 0 ]; then STATUS[$l]="PASS"; else STATUS[$l]="FAIL"; overall_fail=1; fi
    else
        # report layers never gate; surface their headline number instead.
        STATUS[$l]="(report)"
    fi

    SUMM[$l]=$(grep -E "${SUMMARY_RE[$l]}" "$log" | tail -1 | sed 's/^ *//')
done

echo
echo "--- summary ---"
for l in $layers; do
    printf '  %-10s %-9s %s\n' "$l" "${STATUS[$l]}" "${SUMM[$l]}"
done
echo
if [ "$overall_fail" -eq 0 ]; then
    echo "OK: all gate layers passed."
    echo "(report layers are baselines to compare against docs/testing.md, not pass/fail)"
else
    echo "FAIL: a gate layer regressed (see above)."
fi
exit $overall_fail
