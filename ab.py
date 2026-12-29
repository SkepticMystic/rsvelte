#!/usr/bin/env python3
# ab.py N dir pattern threads bin[:ENV=V,...]... : interleaved
import sys,time,os,subprocess,statistics as st
n=int(sys.argv[1]); d=sys.argv[2]; pat=sys.argv[3]; th=sys.argv[4]; bins=sys.argv[5:]
C=__import__('os').environ['SCRATCH']+'/oxfmtrc.json'
R={b:([],[]) for b in bins}
for i in range(n+1):
    for b in (bins if i%2 else bins[::-1]):
        parts=b.split("@"); env=dict(os.environ,**dict(e.split("=") for e in parts[1:]))
        t=time.perf_counter(); p=subprocess.Popen([parts[0],"format","-c",C,"--check","--threads="+th,pat],cwd=d,env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); _,s,r=os.wait4(p.pid,0); e=time.perf_counter()-t
        if i: R[b][0].append(e*1e3); R[b][1].append((r.ru_utime+r.ru_stime)*1e3)
base=st.median(R[bins[0]][0]); bm=min(R[bins[0]][0]); bc=st.median(R[bins[0]][1])
for b in bins:
    w,c=R[b]; print("%-14s t%s %-28s wall med %6.1f (%.3f) min %6.1f (%.3f) | cpu med %6.1f (%.3f) min %6.1f"%(os.path.basename(d),th,"/".join(b.split("/")[-2:])[-28:],st.median(w),st.median(w)/base,min(w),min(w)/bm,st.median(c),st.median(c)/bc,min(c)))
