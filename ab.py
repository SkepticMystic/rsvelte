#!/usr/bin/env python3
# ab.py N baseBin newBin args... : interleaved ABAB timing
import sys,time,os,subprocess,statistics as st
n=int(sys.argv[1]); bins=sys.argv[2:4]; args=sys.argv[4:]; W=[[],[]];C=[[],[]];M=[0,0]
for i in range(n+1):
    for k in ((0,1) if i%2 else (1,0)):
        t=time.perf_counter(); p=subprocess.Popen([bins[k]]+args,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); _,s,r=os.wait4(p.pid,0); e=time.perf_counter()-t
        if i: W[k].append(e*1e3); C[k].append((r.ru_utime+r.ru_stime)*1e3); M[k]=max(M[k],r.ru_maxrss/1024)
b,a=st.median(W[0]),st.median(W[1])
print("wall med %.0f -> %.0f ms (%.2fx) min %.0f -> %.0f (%.2fx) | cpu med %.0f -> %.0f (%.2fx) | rss %.0f -> %.0f MB"%(b,a,b/a,min(W[0]),min(W[1]),min(W[0])/min(W[1]),st.median(C[0]),st.median(C[1]),st.median(C[0])/st.median(C[1]),*M))
