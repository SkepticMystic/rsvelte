import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from api import *
S = os.environ['SCRATCH']      # holds pkg/rsvelte-project-mapper-0/package.json
TSRS = os.environ['TSRS']      # the @tsrs/linux-x64-gnu `tsrs` binary
TSC = os.environ['TSC']        # the @typescript/typescript-linux-x64 7.1.2 lib/tsc
root = os.environ['BENCH']     # the flowbite-svelte checkout
over={'extends':root+'/tsconfig.json','contentMappers':[{'package':'rsvelte-project-mapper-0','extensions':['.svelte'],'options':{'declared':['.svelte']}}]}
check={'extends':root+'/tsconfig.json','compilerOptions':{'noEmit':True},'contentMappers':[]}
O=root+'/.rsvelte.project.json'; C=root+'/.rsvelte.tsconfig.json'
fs={'kind':'layer','files':{O:json.dumps(over),C:json.dumps(check)},'symlinks':{root+'/node_modules/rsvelte-project-mapper-0':{'target':S+'/pkg/rsvelte-project-mapper-0','host':True}}}
def kids(pid):
    out=subprocess.run(['ps','--ppid',str(pid),'-o','pid='],capture_output=True,text=True).stdout.split()
    return [int(x) for x in out]
def T(a,name,m,p):
    k0=sum(cpu(k) for k in kids(a.p.pid)); c0=cpu(a.p.pid); t=time.time(); r=a.req(m,p); w=time.time()-t
    print('  %-38s wall %6.0f  cpu tsc %5d mapper %5d (%d mappers)'%(name,w*1e3,cpu(a.p.pid)-c0,sum(cpu(k) for k in kids(a.p.pid))-k0,len(kids(a.p.pid))))
    return json.loads(r) if isinstance(r,bytes) and r else r
for exe in (TSRS,TSC):
  for k in (1,2,4):
    a=Async(exe,root)
    r=T(a,'open async','createSnapshot',{'openProjects':[O],'fileSystem':fs})
    p=r['projects'][0]; pid=p.get('handle') or p.get('id')
    n=[f for f in a.req('getSourceFileNames',{'snapshot':r['snapshot'],'project':pid}) if '/node_modules/' not in f and f.startswith(root)]
    c0=cpu(a.p.pid); t=time.time()
    ids=[a.send('getSemanticDiagnostics',{'snapshot':r['snapshot'],'project':pid,'files':n[i::k]}) for i in range(k)]
    peak=0
    res=[a.wait(i) for i in ids]
    print(exe[-5:],'k',k,'check wall %.0f cpu %d ms'%((time.time()-t)*1e3,cpu(a.p.pid)-c0), len(n), sum(len(x or ()) for x in res), open(f'/proc/{a.p.pid}/status').read().split('VmHWM:')[1].split('\n')[0].strip())
    a.close()
