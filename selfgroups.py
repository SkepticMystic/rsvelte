import sys,re,subprocess,collections
names={};selfc=collections.Counter();pend=False;fn=None
def nm(s):
    m=re.match(r'\((\d+)\)(?: (.*))?$',s)
    if m.group(2): names[m.group(1)]=m.group(2)
    return m.group(1)
for l in open(sys.argv[1],errors='replace'):
    l=l.rstrip('\n')
    if l.startswith('fn='): fn=nm(l[3:])
    elif l.startswith('cfn='): nm(l[4:])
    elif l.startswith('calls='): pend=True
    elif l and (l[0].isdigit() or l[0] in '+-*'):
        p=l.split()
        if len(p)<2: continue
        if pend: pend=False
        else: selfc[fn]+=int(p[1])
ids=list(names)
dem=subprocess.run(['rustfilt'],input='\n'.join(names[i] for i in ids),text=True,capture_output=True).stdout.split('\n')
names={i:d for i,d in zip(ids,dem)}
tot=sum(selfc.values())
groups=[('malloc/free/realloc',r'mi_|malloc|finish_grow|do_reserve|grow_one|grow_amort'),('memcpy/cmp',r'mem(cpy|cmp|set|move)|strlen'),('hashbrown',r'hashbrown'),('oxc_codegen',r'oxc_codegen'),('oxc_parser',r'oxc_parser|oxc_regular'),('oxc_semantic',r'oxc_semantic'),('validation',r'lower::validation'),('warnings',r'semantic::warnings'),('strip',r'strip::'),('lower::client',r'lower::client'),('lower::script',r'lower::script'),('lower other',r'compile::lower'),('render_plan',r'render_plan'),('builder',r'compile::build'),('svelte_syntax parse',r'svelte_syntax'),('semantic resolve',r'semantic::resolve'),('semantic analyze',r'semantic::analyze'),('semantic hir',r'compiler_syntax_tree'),('identifiers',r'identifiers'),('ts_tree',r'typescript_tree'),('ts semantic',r'typescript_semantic'),('ts print',r'typescript_compile::print'),('kernel',r'rsvelte_kernel'),('clone_in',r'clone_in'),('ast_visit',r'ast_visit'),('drop',r'drop_glue')]
g=collections.Counter();top=collections.defaultdict(list)
for i,c in selfc.items():
    n=names[i]
    for k,r in groups:
        if re.search(r,n): break
    else: k='other'
    g[k]+=c; top[k].append((c,n))
for k,c in g.most_common(): 
    print('%-22s %8.1fM %5.1f%%'%(k,c/1e6,100*c/tot))
    if len(sys.argv)>2 and re.search(sys.argv[2],k):
        for c,n in sorted(top[k],reverse=True)[:20]: print('        %7.1fM %s'%(c/1e6,n[:150]))
