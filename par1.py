import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from api import *
S = os.environ['SCRATCH']      # holds pkg/rsvelte-project-mapper-0/package.json
TSRS = os.environ['TSRS']      # the @tsrs/linux-x64-gnu `tsrs` binary
TSC = os.environ['TSC']        # the @typescript/typescript-linux-x64 7.1.2 lib/tsc
root = os.environ['BENCH']     # the flowbite-svelte checkout
for exe in (TSRS,TSC):
  for k in (1,2,4,1,2,4):
    a=Async(exe,root)
    t=time.time(); r=a.req('createSnapshot',{'openProjects':[root+'/tsconfig.json']})
    o=time.time()-t
    p=r['projects'][0]; pid=p.get('handle') or p.get('id')
    n=[f for f in a.req('getSourceFileNames',{'snapshot':r['snapshot'],'project':pid}) if '/node_modules/' not in f and f.startswith(root)]
    c0=cpu(a.p.pid); t=time.time()
    ids=[a.send('getSemanticDiagnostics',{'snapshot':r['snapshot'],'project':pid,'files':n[i::k]}) for i in range(k)]
    res=[a.wait(i) for i in ids]
    print(exe[-5:],'k',k,'open %.3f check wall %.3f cpu %d ms'%(o,time.time()-t,cpu(a.p.pid)-c0), len(n), sum(len(x or ()) for x in res))
    a.close()
