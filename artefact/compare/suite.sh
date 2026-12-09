# suite.sh -- resolve $SUITE to the paths every script reads. Sourced; not
# executable.
#
# $SUITE is a bare name (a directory beside compare/) or a path, absolute or
# relative to artefact/. Nothing here validates its contents: a suite that is
# missing a file fails at the script that reads it, which names it.
SUITE=${SUITE:-loow}
ART=${ART:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}

case $SUITE in
/*) _suite_path=$SUITE ;;
*)  _suite_path=$ART/$SUITE ;;
esac
SUITE_DIR=${SUITE_DIR:-$(cd "$_suite_path" 2>/dev/null && pwd)}
[ -n "$SUITE_DIR" ] && [ -d "$SUITE_DIR" ] ||
	die "unknown suite '$SUITE' -- no directory at $_suite_path"
unset _suite_path

# Keys results/ and <name>-output/, so a suite named by path uses its basename.
SUITE_NAME=$(basename "$SUITE_DIR")

CORPUS=${CORPUS:-$SUITE_DIR/corpus}
EXPECTED=${EXPECTED:-$SUITE_DIR/expected.tsv}
RESULTS=${RESULTS:-$ART/results/$SUITE_NAME}

# What the baseline column is called in a printed table.
BASELINE=${SUITE_NAME^}
