#!/usr/bin/env bash
# Fast unit tests: tiny programs, each pinning ONE property of the translation.
#
# The regression scripts check exit codes over 1112 files and take minutes, so
# a bug that emits confident nonsense passes them. These run in about a second
# and check what came out. Run them after every edit, the corpus when done.
#
#   ./scripts/unit.sh              # all tests
#   ./scripts/unit.sh naming       # only tests whose name matches 'naming'
#   ./scripts/unit.sh -v naming    # ...and print the IR of each
#
# A test is tests/<area>_<what>.sv with directives in its LEADING comment
# block (parsing stops at the first non-comment line):
#
#   // assert: <substring>   output must contain this (after whitespace squeeze)
#   // deny:   <substring>   output must NOT contain this
#   // expect: <substring>   translation must FAIL, with this in stderr
#                            (same spelling as reject/*.v, which the negative
#                            suite regression_reject.sh already uses)
#   // xfail:  <why>         known bug, expected to fail: reported XFAIL, not a
#                            failure. XPASS means delete the directive. The
#                            test file owns the reproducer.
#   // flags:  <flags>       extra CLI flags (e.g. --simulator-order), spliced
#                            in before the filename. Shared with
#                            regression_golden.sh's golden/*.sv reader -- same
#                            directive, same leading-comment-only rule.
#
# Unless `// error:` is present, a test must also translate cleanly and pass
# scripts/vs_lint.py, so every test doubles as a structural check.
set -u
cd "$(dirname "$0")/.."

EXEC=./build/sv2vs
LINT="python3 scripts/vs_lint.py"
verbose=0
[ "${1:-}" = "-v" ] && { verbose=1; shift; }
filter="${1:-}"
nl=$'\n'

pass=0 fail=0 xfail=0 xpass=0
failed_names=""

squeeze() { tr -s ' \n' ' '; }

for t in tests/*.sv; do
    name=$(basename "$t" .sv)
    [ -n "$filter" ] && case "$name" in *"$filter"*) ;; *) continue ;; esac

    # Directives, in one pass over the leading comment block: reading the whole
    # file with four seds would also honour a `// assert:` further down (e.g.
    # one commented out for reference), and cost four processes per test.
    asserts= denies= experr= expwarn= xfail_reason= flags=
    while IFS= read -r line; do
        case "$line" in
            "// assert: "*) asserts="$asserts${asserts:+$nl}${line#// assert: }" ;;
            "// deny: "*)   denies="$denies${denies:+$nl}${line#// deny: }" ;;
            "// expect: "*) experr="${line#// expect: }" ;;
            "// warn: "*)   expwarn="${line#// warn: }" ;;
            "// xfail: "*)  xfail_reason="${line#// xfail: }" ;;
            "// flags: "*)  flags="${line#// flags: }" ;;
            "//"*) ;;                 # other comment: keep scanning
            *) break ;;               # first non-comment line ends the block
        esac
    done < "$t"

    out=$($EXEC $flags "$t" 2>/tmp/unit_err.txt); rc=$?
    err=$(</tmp/unit_err.txt)
    flat=$(printf '%s' "$out" | squeeze)
    why=""

    if [ -n "$experr" ]; then
        if [ $rc -eq 0 ]; then
            why="expected rejection ('$experr'), but it translated"
        else
            case "$err" in *"$experr"*) ;;
                *) why="rejected for the wrong reason: want '$experr', got '$err'" ;;
            esac
        fi
    elif [ $rc -ne 0 ]; then
        why="translation failed: ${err:-exit $rc}"
    else
        # A clean translation is silent unless it declares the warning it
        # means to emit. Without `// warn:` any stderr at all is a failure,
        # so a new diagnostic can never appear unannounced.
        if [ -n "$expwarn" ]; then
            case "$err" in *"$expwarn"*) ;;
                *) why="expected warning '$expwarn', got '${err:-no stderr}'" ;;
            esac
        elif [ -n "$err" ]; then
            why="translation warned unexpectedly: $err"
        fi
        if [ -z "$why" ]; then
            # Fail on the linter's exit code ("errors only"): the contract and
            # question channels report pending grammar edits and open questions.
            lint=$(printf '%s\n' "$out" | $LINT - 2>&1)
            if [ $? -ne 0 ]; then
                errs=$(printf '%s\n' "$lint" | grep 'error\[' | head -3)
                why="lint: $(printf '%s' "$errs" | tr '\n' ';')"
            fi
        fi
    fi

    if [ -z "$why" ] && [ -n "$asserts" ]; then
        while IFS= read -r want; do
            [ -z "$want" ] && continue
            case "$flat" in *"$want"*) ;; *) why="missing: $want"; break ;; esac
        done <<< "$asserts"
    fi
    if [ -z "$why" ] && [ -n "$denies" ]; then
        while IFS= read -r bad; do
            [ -z "$bad" ] && continue
            case "$flat" in *"$bad"*) why="present but must not be: $bad"; break ;; esac
        done <<< "$denies"
    fi

    if [ -n "$xfail_reason" ]; then
        if [ -n "$why" ]; then
            xfail=$((xfail + 1))
            printf 'XFAIL %-34s %s\n' "$name" "$xfail_reason"
        else
            xpass=$((xpass + 1))
            printf 'XPASS %-34s (fixed? drop the xfail: line)\n' "$name"
        fi
    elif [ -n "$why" ]; then
        fail=$((fail + 1))
        failed_names="$failed_names $name"
        printf 'FAIL  %-34s %s\n' "$name" "$why"
    else
        pass=$((pass + 1))
        [ $verbose -eq 1 ] && printf 'ok    %s\n' "$name"
    fi
    [ $verbose -eq 1 ] && [ -n "$out" ] && printf '%s\n' "$out" | sed 's/^/        /'
done

echo
echo "unit: $pass passed, $fail failed, $xfail known-broken, $xpass unexpectedly fixed"
[ -n "$failed_names" ] && echo "failed:$failed_names"
# XPASS is not a failure, but it should be noticed and the directive removed.
[ $fail -eq 0 ] || exit 1
exit 0
