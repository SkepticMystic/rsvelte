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
  print(exe[-6:])
  a=Sync(exe,root); r=T(a,'L','createSnapshot',{'openProjects':[O],'fileSystem':fs}); 
  r2=T(a,'L again (createSnapshot)','createSnapshot',{'openProjects':[O],'fileSystem':fs}); a.close()
  a=Sync(exe,root); r=T(a,'L+check','createSnapshot',{'openProjects':[O,C],'fileSystem':fs}); a.close()
  a=Sync(exe,root); r=T(a,'check','createSnapshot',{'openProjects':[C],'fileSystem':fs});
  r=T(a,'update +L','updateSnapshot',{'snapshot':r['snapshot'],'changes':{'openProjects':[O]}}) ; 
  try: print([p['configFileName'][-25:] for p in r['projects']])
  except Exception as e: print(r)
  a.close()
