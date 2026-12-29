#!/bin/bash
# prof.sh tag dir n cmd...
S=${SCRATCH:?}; PERF=/usr/lib/linux-tools/6.8.0-163-generic/perf
tag=$1; dir=$2; n=$3; shift 3; cd $dir
$PERF record -q -e cpu-clock -F ${FREQ:-2000} --call-graph dwarf,${STK:-16384} -o $S/format/$tag.data -- $S/format/loop.sh $n "$@" 2> $S/format/$tag.stderr
time $PERF script -i $S/format/$tag.data -F comm,tid,ip,sym --no-inline 2>/dev/null | $S/tools/bin/rustfilt > $S/format/$tag.script
rm -f $S/format/$tag.data
ls -la $S/format/$tag.script
