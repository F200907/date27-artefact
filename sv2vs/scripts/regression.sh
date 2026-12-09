#!/usr/bin/env bash

if [ -z ${TESTS+x} ]; then
	echo "TESTS is unset"
	exit 1
fi

EXEC=./build/sv2vs
TMP_OUT=/tmp/icr_reg.out
TMP_LOGS=/tmp/verysmol.ls

touch $TMP_OUT && rm $TMP_OUT
touch $TMP_LOGS && rm $TMP_LOGS

n=0
fails=0

for f in "$TESTS"/*; do
	n=$((n + 1))
	echo -en "Processing '$f'...\r"
	$EXEC "$f" >/dev/null 2>$TMP_OUT
	err=$?
	if [ ! -s $TMP_OUT ] && [ ! $err -eq 0 ]; then
		echo "$f                                       "
	fi
	if [ -s $TMP_OUT ] || [ ! $err -eq 0 ]; then

		echo "$f" >>$TMP_LOGS
		cat $TMP_OUT >>$TMP_LOGS
		echo >>$TMP_LOGS
		fails=$((fails + 1))
	fi
done
echo
echo "$fails failures / $n total"
