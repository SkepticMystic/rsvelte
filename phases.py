import re,sys
pats=[('parse','computation::Parsed as .*compute|syntax::parse::parse_as|syntax::parse::parse '),
]
f=sys.argv[1]
lines=open(f).read().split('\n')
import collections
best={}
total=None
for l in lines:
    m=re.match(r'\s*([\d,]+)\s+(.*)',l)
    if not m: continue
    n=int(m.group(1).replace(',',''))
    r=m.group(2)
    if 'PROGRAM' in r: total=n; continue
    i=r.find('.rs:'); 
    name=(r[i+4:] if i>=0 else r).strip()
    if name.endswith("'2"): continue
    best[name]=max(best.get(name,0),n)
thr=float(sys.argv[2]) if len(sys.argv)>2 else 0.5
flt=re.compile(sys.argv[3]) if len(sys.argv)>3 else None
for k,v in sorted(best.items(),key=lambda x:-x[1]):
    if v/total*100<thr: break
    if flt and not flt.search(k): continue
    print('%6.2f%% %12d %s'%(v/total*100,v,k[:200]))
