#!/usr/bin/env bash
# run-all.sh -- both experiments, one command.
#
#   ./run-all.sh          # case study + four arms on the sample list
#   ./run-all.sh full     # case study + four arms on the whole corpus
#
# Everything generated lands in results/. Exits non-zero if either experiment
# disagrees with its checked-in expectations.
set -u
cd "$(dirname "$0")"
. lib/tools.sh
require_tools

mode=${1:-quick}
case "$mode" in quick|full) ;; *) die "usage: $0 [quick|full]" ;; esac

ARMS='preemptive cooperative loow loow-det'
# Which corpus and baseline the comparison half runs against (compare/suite.sh).
# The results directory is keyed on the basename, so a suite given as a path
# lands where the scripts put it.
SUITE=${SUITE:-loow}; export SUITE
suite_name=$(basename "$SUITE")

rule() { printf '\n%s\n%s\n%s\n\n' "$(printf '=%.0s' {1..78})" "$1" \
                                   "$(printf '=%.0s' {1..78})"; }
rc=0

rule "1/2  Case study: the one-hot decoder, three scheduling regimes"
./onehot/run.sh || rc=1

i=0
for arm in $ARMS; do
	i=$((i + 1))
	rule "2/2  Comparison, arm $i of 4: $arm ($mode)"
	./compare/run.sh "$arm" "$mode" || rc=1
done

rule "Summary: the four arms side by side"
./compare/summary.sh $(for arm in $ARMS; do printf 'results/%s/%s-%s.tsv ' "$suite_name" "$arm" "$mode"; done) || rc=1

rule "Verdict"
if [ "$rc" -eq 0 ]; then
	echo "Both experiments reproduced. Generated files are under results/."
else
	echo "Something disagreed -- see above. Generated files are under results/." >&2
fi
exit "$rc"
