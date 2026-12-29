#!/bin/bash
# lintall.sh <binary> <outdir>: sorted lint output of both projects under several configurations
S=${S:-$(cd "$(dirname "$0")" && pwd)}; BENCH=${BENCH:-/home/user/bench}; B=$(realpath "$1"); mkdir -p "$2"; O=$(realpath "$2")
for p in shadcn-svelte flowbite-svelte; do cd $BENCH/$p
 for c in ${CFG:-lint33 lint33-browser lint33-noenv lintall lintover}; do
  $B lint -c $S/$c.json --format json . > $O/$p.$c.raw 2>$O/$p.$c.err; echo $? > $O/$p.$c.code
  python3 -I - $O/$p.$c.raw > $O/$p.$c.txt <<'PY'
import json,sys
t=open(sys.argv[1]).read()
try:
    j=json.loads(t); print(len(j["diagnostics"])); print("\n".join(sorted(json.dumps(d,sort_keys=True) for d in j["diagnostics"])))
except Exception as e: print("NOJSON",e); print("\n".join(sorted(t.splitlines())))
PY
  rm $O/$p.$c.raw
 done; done; wc -l $O/*.txt
