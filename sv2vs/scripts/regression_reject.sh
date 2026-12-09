#!/bin/sh
# Negative regression: every file in reject/ must be refused. These are
# constructs the IR cannot represent faithfully (dead generate branches, a net
# keeping only one of its drivers, an `always` block with no kind at all), and
# would otherwise translate to silently wrong output.
#
# Each file declares its expected error as a comment on the first line:
#   // expect: <substring of the error message>
# A file passes when sv2vs exits nonzero *and* stderr contains that
# substring, so a rejection for an unrelated reason still counts as failure.
set -u
cd "$(dirname "$0")/.."

fail=0
n=0

for f in reject/*.v; do
    n=$((n + 1))
    want=$(sed -n '1s|^// expect: ||p' "$f")
    if [ -z "$want" ]; then
        echo "REJECT NO-EXPECTATION: $f (needs a '// expect: ...' first line)"
        fail=1
        continue
    fi

    got=$(./build/sv2vs "$f" 2>&1 >/dev/null)
    if [ $? -eq 0 ]; then
        echo "REJECT ACCEPTED: $f (expected to fail with '$want')"
        fail=1
        continue
    fi
    case "$got" in
        *"$want"*) ;;
        *)
            echo "REJECT WRONG-REASON: $f"
            echo "  expected: $want"
            echo "  got:      $got"
            fail=1
            ;;
    esac
done

if [ $fail -eq 0 ]; then
    echo "reject regression: OK ($n files)"
fi
exit $fail
