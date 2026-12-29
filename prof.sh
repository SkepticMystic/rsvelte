#!/bin/bash
# prof.sh <tag> <dir> <cmd...>: perf record, then write self/children reports to $S/prof/<tag>.*
S=${S:-$(cd "$(dirname "$0")" && pwd)}; PERF=${PERF:-$(ls /usr/lib/linux-tools/*/perf | head -1)}
tag=$1; dir=$2; shift 2; mkdir -p $S/prof; cd $dir
$PERF record -q -e cpu-clock -F 4999 --call-graph fp -o $S/prof/$tag.data -- "$@" > $S/prof/$tag.stdout 2> $S/prof/$tag.stderr
$PERF report -i $S/prof/$tag.data --no-children --percent-limit 0.4 --stdio -g none 2>/dev/null | grep -v '^#' | grep -v '^$' > $S/prof/$tag.self
$PERF report -i $S/prof/$tag.data --children --percent-limit 0.8 --stdio -g none 2>/dev/null | grep -v '^#' | grep -v '^$' > $S/prof/$tag.incl
wc -l $S/prof/$tag.self
