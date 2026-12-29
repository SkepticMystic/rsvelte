#!/bin/bash
# chains.sh <absolute rsvelte path>: instructions by length of `x.a.b.c` (mc) and `x.a().b()` (cc), and by template depth
mkdir -p "${SCRATCH:?}/format/deep"; cd "$SCRATCH/format/deep" || exit 1
export RSVELTE_NO_HANDOFF=1
python3 -I - <<'PY'
for n in (3,10,500,1000,2000,4000):
    open(f'mc{n}.svelte','w').write('<script lang="ts">\nconst a = x'+''.join('.p%d'%i for i in range(n))+';\n</script>\n')
    open(f'cc{n}.svelte','w').write('<script lang="ts">\nconst a = x'+''.join('.p%d(%d)'%(i,i) for i in range(n))+';\n</script>\n')
k={'component':('<Comp a="b">','</Comp>'),'divattrs':('<div class="a b c" id="x" data-foo="bar">','</div>'),'if':('{#if a}','{/if}')}
for n,(o,c) in k.items():
    for d in (200,400,800,1600): open(f'{n}{d}.svelte','w').write('\n'.join([o]*d)+'\nx\n'+'\n'.join([c]*d)+'\n')
PY
for f in mc3 mc10 mc500 mc1000 mc2000 mc4000 cc3 cc10 cc500 cc1000 cc2000 cc4000 {component,divattrs,if}{200,400,800,1600}; do
  valgrind --tool=callgrind --callgrind-out-file=cg.$f.out "$1" format --threads=1 --check $f.svelte > log.$f 2>&1
  echo "$f $(grep Collected log.$f | sed 's/.*: //')"
done
