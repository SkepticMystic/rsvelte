#!/usr/bin/env python3
# t.py N cmd... : median/min wall, median user+sys, peak rss
import sys,time,os,resource,subprocess,statistics as st
n=int(sys.argv[1]); cmd=sys.argv[2:]; w=[];c=[];m=0
for i in range(n+1):
    t=time.perf_counter(); p=subprocess.Popen(cmd,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); _,s,r=os.wait4(p.pid,0); e=time.perf_counter()-t
    if i: w.append(e*1e3); c.append((r.ru_utime+r.ru_stime)*1e3); m=max(m,r.ru_maxrss)
print("wall med %7.1f min %7.1f | cpu med %7.1f | rss %5.0f MB | exit %s"%(st.median(w),min(w),st.median(c),m/1024,os.waitstatus_to_exitcode(s)))
