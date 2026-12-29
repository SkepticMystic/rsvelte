import sys,re,collections
runs=int(sys.argv[2]); hz=float(sys.argv[3]) if len(sys.argv)>3 else 2000
B=[
('format: parse','rsvelte_svelte_syntax::parse::formatter'),
('format: parse2','rsvelte_svelte_syntax::parse::parse_'),
('format: layout print (Document::print)','format_element::document::Document>::print'),
('format: flat analysis','flat::Analyzer'),
('format: rsvelte printer','rsvelte_svelte_format::printer::print'),
('format: rest of task','rsvelte_svelte_format::task::format'),
('host format() rest','HostFormatter>::format'),
('SourceFormatter rest','SourceFormatter>::format'),
('read file','Source>::read_file'),
('read file','read_from_file'),
('walk: send plan','mpmc'),
('walk: resolve plan','resolve_format_plan'),
('walk: visit rest','WalkVisitor as ignore'),
('walk: ignore rules','should_skip_entry'),
('walk: ignore rules','matched_ignore'),
('walk: add_child','add_child'),
('walk: readdir','ReadDir'),
('walk: rest','ignore::walk'),
('main thread','WalkRunner'),
('worker: par_bridge rest','par_bridge'),
('worker: rayon rest','rayon_core'),
('loader/start/exit','_start'),
]
c=collections.Counter(); k=collections.Counter(); oth=collections.Counter(); n=0; st=[]; comm=''
def flush():
    global n
    if not st or not comm.startswith('rsvelte'): return
    n+=1; s='\n'.join(st)
    # send within walk vs recv in worker
    for name,pat in B:
        if pat in s:
            if name=='walk: send plan':
                name='walk: send plan' if 'ignore::walk' in s else ('worker: recv/lock' if 'rayon' in s or 'par_bridge' in s else 'channel other')
            break
    else: name='other'; oth[' < '.join(st[:4])]+=1
    c[name]+=1
    if any(x in s for x in ('do_syscall_64','asm_exc_page','irqentry','sysvec','entry_SYSCALL')): k[name]+=1
for l in open(sys.argv[1],errors='replace'):
    if not l.strip(): flush(); st=[]; continue
    if l[0] not in ' \t': comm=l.split()[0]; continue
    p=l.strip().split(' ',1); st.append(p[1] if len(p)>1 else '?')
flush()
print("samples",n,"cpu ms/run %.1f"%(n/hz*1000/runs))
for a,b in c.most_common(): print("%6.1f%% %7.1f ms  kernel %6.1f ms  %s"%(100*b/n,b/hz*1000/runs,k[a]/hz*1000/runs,a))
for a,b in oth.most_common(12): print('   ',b,a)
