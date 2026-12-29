import sys,re,subprocess,collections
def load(p):
    names={};selfc=collections.Counter();pend=False;fn=None
    def nm(s):
        m=re.match(r'\((\d+)\)(?: (.*))?$',s)
        if m.group(2): names[m.group(1)]=m.group(2)
        return m.group(1)
    for l in open(p,errors='replace'):
        l=l.rstrip('\n')
        if l.startswith('fn='): fn=nm(l[3:])
        elif l.startswith('cfn='): nm(l[4:])
        elif l.startswith('calls='): pend=True
        elif l and (l[0].isdigit() or l[0] in '+-*'):
            q=l.split()
            if len(q)<2: continue
            if pend: pend=False
            else: selfc[fn]+=int(q[1])
    ids=list(names)
    dem=subprocess.run(['rustfilt'],input='\n'.join(names[i] for i in ids),text=True,capture_output=True).stdout.split('\n')
    out=collections.Counter()
    for i,d in zip(ids,dem): out[d]+=selfc[i]
    return out
a,b=load(sys.argv[1]),load(sys.argv[2])
ta,tb=sum(a.values()),sum(b.values())
print('total %.1fM -> %.1fM x%.2f'%(ta/1e6,tb/1e6,tb/ta))
ex=[(b[k]-2*a[k],k) for k in b]
for e,k in sorted(ex,reverse=True)[:7]:
    if e>0.02*tb: print('   excess %6.1fM (%4.1f%%) %.1f->%.1fM %s'%(e/1e6,100*e/tb,a[k]/1e6,b[k]/1e6,k[:170]))
