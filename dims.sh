cd "${WORK:?}"
mode=$1; n=$2; shift 2
for d in "$@"; do for k in $n $((n*2)); do bin/base synth $d $k > dim/$d.$k.svelte; valgrind --tool=callgrind --callgrind-out-file=dim/$d.$k.out --main-stacksize=100000000 bin/base one $mode 1 dim/$d.$k.svelte >/dev/null 2>&1; done; echo "== $d $n"; python3 -I growth.py dim/$d.$n.out dim/$d.$((n*2)).out; done
