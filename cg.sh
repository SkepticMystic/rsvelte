#!/bin/bash
# cg.sh tag dir cmd...
S=${SCRATCH:?}; tag=$1; cd $2; shift 2
export RSVELTE_NO_HANDOFF=1
valgrind --tool=callgrind --callgrind-out-file=$S/format/cg.$tag.out "$@" > $S/format/cg.$tag.log 2>&1
callgrind_annotate --inclusive=yes --threshold=99.9 $S/format/cg.$tag.out 2>/dev/null | $S/tools/bin/rustfilt | cut -c1-260 > $S/format/cg.$tag.incl
callgrind_annotate --inclusive=no --threshold=95 $S/format/cg.$tag.out 2>/dev/null | $S/tools/bin/rustfilt | cut -c1-260 > $S/format/cg.$tag.self
grep "PROGRAM TOTALS" $S/format/cg.$tag.self
