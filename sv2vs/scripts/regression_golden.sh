#!/bin/sh
# Golden-output regression, two layers:
#   1. exact-diff golden/*.sv against blessed golden/*.vs (regenerate with
#      UPDATE_GOLDEN=1 after an intentional emitter change; review the diff
#      before committing);
#   2. if the bmc_nuxmv grammar checker is built, run every passing
#      testcase's IR through it, guaranteeing grammatically valid VS.
# The checker binary lives at ../bmc_nuxmv/target/debug/vs_check (layer 2
# skips with a note if absent); override with VS_CHECK=/path/to/vs_check.
#
# Exit code: layer 1 is always fatal on mismatch. Layer 2 has a known
# non-zero baseline (emitter defects: negative literals, `$`/escaped names),
# so by default it only reports its UNPARSEABLE count; set GRAMMAR_STRICT=1
# to make any UNPARSEABLE file fatal.
set -u
cd "$(dirname "$0")/.."

fail=0            # layer 1: fatal
grammar_strict="${GRAMMAR_STRICT:-0}"

# extra CLI flags a golden/*.sv declares via a leading `// flags: <flags>`
# comment (same directive as unit.sh), so the blessed .vs and the file it's
# compared against always come from the same invocation.
flags_of() {
    while IFS= read -r line; do
        case "$line" in
            "// flags: "*) printf '%s' "${line#// flags: }"; return ;;
            "//"*) ;;                 # other comment: keep scanning
            *) return ;;              # first non-comment line ends the block
        esac
    done < "$1"
}

for sv in golden/*.sv; do
    exp="${sv%.sv}.vs"
    flags=$(flags_of "$sv")
    got=$(./build/sv2vs $flags "$sv" 2>/tmp/golden_err.txt)
    if [ -s /tmp/golden_err.txt ]; then
        echo "GOLDEN FAIL (stderr): $sv"
        cat /tmp/golden_err.txt
        fail=1
        continue
    fi
    if [ "${UPDATE_GOLDEN:-0}" = "1" ]; then
        printf '%s\n' "$got" > "$exp"
        echo "updated $exp"
        continue
    fi
    if [ ! -f "$exp" ]; then
        echo "GOLDEN MISSING: $exp (run UPDATE_GOLDEN=1 $0)"
        fail=1
        continue
    fi
    if [ "$got" != "$(cat "$exp")" ]; then
        echo "GOLDEN MISMATCH: $sv"
        printf '%s\n' "$got" | diff -u "$exp" - | head -20
        fail=1
    fi
done

VS_CHECK="${VS_CHECK:-../bmc_nuxmv/target/debug/vs_check}"
if [ -x "$VS_CHECK" ]; then
    checked=0
    unparseable=0
    for f in testcases/*.v golden/*.sv; do
        # Via a temp file, not `printf '%s\n' "$out"`: array4.v's ~10 MB of IR
        # exceeds ARG_MAX as a printf argument (E2BIG), spuriously reporting
        # UNPARSEABLE. vs_check takes a path, so feed it the file directly.
        ./build/sv2vs "$f" >/tmp/golden_ir.txt 2>/tmp/golden_err.txt || continue
        [ -s /tmp/golden_err.txt ] && continue  # translation failures: other scripts' business
        checked=$((checked + 1))
        if ! "$VS_CHECK" /tmp/golden_ir.txt >/dev/null 2>/tmp/golden_parse.txt; then
            echo "UNPARSEABLE IR: $f"
            head -3 /tmp/golden_parse.txt
            unparseable=$((unparseable + 1))
            [ "$grammar_strict" = "1" ] && fail=1
        fi
    done
    echo "grammar conformance: $unparseable UNPARSEABLE / $checked checked (see docs/testing.md)"
    if [ "$unparseable" -gt 0 ] && [ "$grammar_strict" != "1" ]; then
        echo "  (informational: set GRAMMAR_STRICT=1 to make these fatal)"
    fi
else
    echo "note: $VS_CHECK not built, grammar check skipped"
    echo "      (build it with: cd bmc_nuxmv && cargo build)"
fi

if [ $fail -eq 0 ]; then
    echo "golden regression: OK"
fi
exit $fail
