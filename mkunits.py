import os,sys,shutil
src,dst=sys.argv[1:3]
n=0
for r,d,f in os.walk(src):
    d[:]=[x for x in d if x not in('node_modules','.git','.svelte-kit')]
    for x in f:
        if x.endswith('.svelte'):
            p=os.path.join(r,x); u=os.path.join(dst,"%04d-%s"%(n,x)); n+=1
            os.makedirs(u); shutil.copy(p,os.path.join(u,'input.svelte'))
print(n)
