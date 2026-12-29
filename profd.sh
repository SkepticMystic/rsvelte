#!/bin/bash
# profd.sh <tag> <dir> <cmd...>: dwarf call graph; writes demangled .self and .incl
S=${S:-$(cd "$(dirname "$0")" && pwd)}; PERF=${PERF:-$(ls /usr/lib/linux-tools/*/perf | head -1)}
tag=$1; dir=$2; shift 2; mkdir -p $S/prof; cd $dir
$PERF record -q -e cpu-clock -F ${FREQ:-1500} --call-graph dwarf,16384 -o $S/prof/$tag.data -- "$@" > $S/prof/$tag.stdout 2> $S/prof/$tag.stderr
$PERF script -i $S/prof/$tag.data -F comm,ip,sym --no-inline 2>/dev/null | ${RUSTFILT:-rustfilt} > $S/prof/$tag.script
python3 -I $S/fold.py $S/prof/$tag.script > $S/prof/$tag.txt
rm -f $S/prof/$tag.data
