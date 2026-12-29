import sys,re,collections
self_=collections.Counter(); incl=collections.Counter(); n=0; st=[]
def norm(s):
    s=re.sub(r'::h[0-9a-f]{16}$','',s); s=re.sub(r'\.llvm\.\d+','',s); return s[:170]
def flush():
    global n
    if not st: return
    n+=1; self_[st[0]]+=1
    for f in set(st): incl[f]+=1
for l in open(sys.argv[1],errors='replace'):
    if not l.strip(): flush(); st=[]; continue
    if l[0] not in ' \t': continue
    p=l.strip().split(' ',1)
    st.append(norm(p[1]) if len(p)>1 else '?')
flush()
print("samples",n); print("== SELF")
for f,c in self_.most_common(70): print("%6.2f%% %s"%(100*c/n,f))
print("== INCLUSIVE")
for f,c in incl.most_common(260): print("%6.2f%% %s"%(100*c/n,f))
