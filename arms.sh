#!/bin/bash
# arms.sh <rsvelte-dev> <units> <task> [rounds]
S=${S:-$(cd "$(dirname "$0")" && pwd)}; mkdir -p $S/work
$1 benchmark $2 --task $3 rounds=${4:-7} json=$S/work/arm.$$.json >/dev/null 2>&1
python3 -I - $S/work/arm.$$.json "$3" <<'PY'
import json,sys
j=json.load(open(sys.argv[1]))
print("%-40s"%sys.argv[2], "docs",j.get("documents"),"skipped",j.get("skipped"),"out",j.get("output_bytes"), {a["name"]:round(a["median_ms"],1) for a in j["arms"]}, "min serial", min([min(a.get("rounds_ms",a.get("wall_ms",[0]))) for a in j["arms"] if a["name"]=="serial"]))
PY
