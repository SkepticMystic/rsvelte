#!/bin/bash
# tog.sh <bin> <mode> <pattern> <tag> [input]: self costs only inside a function, named demangled, such as rsvelte_svelte_compile::lower::lower_with_facts
S=${WORK:?}
valgrind --tool=callgrind --collect-atstart=no "--toggle-collect=$3" --callgrind-out-file=$S/cg/tog.$4.out --main-stacksize=100000000 $1 one $2 1 ${5:-$S/units/shadcn-svelte} > $S/cg/tog.$4.log 2>&1
grep Collected $S/cg/tog.$4.log
