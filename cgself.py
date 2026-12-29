import sys,re,collections,subprocess
S=__import__('os').environ['SCRATCH']
names={}; self_=collections.Counter(); fn=None; incall=False
def nm(tok):
    m=re.match(r'\((\d+)\)(?: (.*))?',tok)
    if m.group(2) is not None: names[m.group(1)]=m.group(2)
    return m.group(1)
for l in open(sys.argv[1]):
    if l.startswith('fn='): fn=nm(l[3:].strip()); continue
    if l.startswith('cfn='): nm(l[4:].strip()); continue
    if l.startswith('calls='): incall=True; continue
    if l[0] in '+-*0123456789':
        p=l.split()
        if len(p)<2: continue
        if incall: incall=False
        else: self_[fn]+=int(p[1])
txt='\n'.join(names[k] for k in names); d=subprocess.run([S+'/tools/bin/rustfilt'],input=txt,capture_output=True,text=True).stdout.split('\n')
dn=dict(zip(names.keys(),d)); c=collections.Counter()
for k,v in self_.items(): c[re.sub(r"'\d+$",'',re.sub(r'\.llvm\.\d+','',dn[k]))]+=v
tot=sum(c.values()); print('total %.1fM'%(tot/1e6))
for k,v in c.most_common(int(sys.argv[2]) if len(sys.argv)>2 else 45): print('%6.2f%% %8.2fM %s'%(100*v/tot,v/1e6,k[:190]))
