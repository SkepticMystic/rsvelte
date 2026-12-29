# edges.py <callgrind.out> <regex of caller>: inclusive cost of callees per caller (demangled), merged over inlines
import sys,re,subprocess,collections
names={}
calls=collections.Counter(); cnt=collections.Counter(); selfc=collections.Counter()
def nm(s):
    m=re.match(r'\((\d+)\)(?: (.*))?$',s)
    if m.group(2): names[m.group(1)]=m.group(2)
    return m.group(1)
fn=None;cfn=None;pend=None
for l in open(sys.argv[1],errors='replace'):
    l=l.rstrip('\n')
    if l.startswith('fn='): fn=nm(l[3:])
    elif l.startswith('cfn='): cfn=nm(l[4:])
    elif l.startswith('calls='):
        pend=int(l[6:].split()[0])
    elif l and (l[0].isdigit() or l[0] in '+-*'):
        p=l.split()
        if len(p)<2: continue
        c=int(p[1])
        if pend is not None:
            calls[(fn,cfn)]+=c; cnt[(fn,cfn)]+=pend; pend=None
        else: selfc[fn]+=c
ids=list(names)
dem=subprocess.run(['rustfilt'],input='\n'.join(names[i] for i in ids),text=True,capture_output=True).stdout.split('\n')
names={i:d for i,d in zip(ids,dem)}
rx=re.compile(sys.argv[2])
lim=int(sys.argv[3]) if len(sys.argv)>3 else 25
for i in ids:
    if not rx.search(names[i]): continue
    out=[(c,cnt[k],names[k[1]]) for k,c in calls.items() if k[0]==i]
    tot=sum(o[0] for o in out)+selfc[i]
    print('== %s  self %.2fM  total(edges) %.2fM'%(names[i][:180],selfc[i]/1e6,tot/1e6))
    for c,n,d in sorted(out,reverse=True)[:lim]: print('   %9.2fM %9dx  %s'%(c/1e6,n,d[:170]))
