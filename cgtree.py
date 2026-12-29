# cgtree.py file.out regex : parses callgrind out; prints self + callees (merged by fn name, inlined files merged) of matching functions
import sys,re,collections,subprocess
S=__import__('os').environ['SCRATCH']
names={}
self_=collections.Counter(); calls=collections.defaultdict(lambda:[0,0]); fn=None; cfn=None
def nm(tok):
    m=re.match(r'\((\d+)\)(?: (.*))?',tok)
    if m.group(2) is not None: names[m.group(1)]=m.group(2)
    return m.group(1)
incall=False
for l in open(sys.argv[1]):
    if l.startswith('fn='): fn=nm(l[3:].strip()); continue
    if l.startswith('cfn='): cfn=nm(l[4:].strip()); continue
    if l.startswith('calls='): incall=True; n=int(l[6:].split()[0]); continue
    if l[0] in '+-*0123456789':
        p=l.split()
        if len(p)<2: continue
        c=int(p[1])
        if incall: k=(fn,cfn); calls[k][0]+=n; calls[k][1]+=c; incall=False
        else: self_[fn]+=c
txt='\n'.join(names[k] for k in names); d=subprocess.run([S+'/tools/bin/rustfilt'],input=txt,capture_output=True,text=True).stdout.split('\n')
dn=dict(zip(names.keys(),d))
tot=sum(self_.values())
def short(s): return re.sub(r'\.llvm\.\d+','',s)[:170]
pat=re.compile(sys.argv[2]); top=int(sys.argv[3]) if len(sys.argv)>3 else 14
if len(sys.argv)>4 and sys.argv[4]=='up':
    for k in names:
        if pat.search(dn[k]):
            print('==',short(dn[k]),'self %.2fM'%(self_[k]/1e6))
            r=[(v[1],v[0],a) for (a,b),v in calls.items() if b==k]
            for c,n,a in sorted(r,reverse=True)[:top]: print('   %8.2fM %8d calls  from %s'%(c/1e6,n,short(dn[a])))
    sys.exit()
for k in names:
    if pat.search(dn[k]):
        r=[(v[1],v[0],b) for (a,b),v in calls.items() if a==k]
        inc=self_[k]+sum(c for c,n,b in r if b!=k)
        if inc<tot*0.001: continue
        print('== %s\n   self %.2fM  incl %.2fM (%.1f%%)'%(short(dn[k]),self_[k]/1e6,inc/1e6,100*inc/tot))
        for c,n,b in sorted(r,reverse=True)[:top]: print('   %8.2fM %8d calls  %s'%(c/1e6,n,short(dn[b])))
