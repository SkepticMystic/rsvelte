"""Clients of `tsc --api` in both protocols, to replay what rsvelte sends."""
import subprocess, json, struct, threading, time, os
class Sync:
    def __init__(s, exe, cwd, args=(), env=None):
        s.p=subprocess.Popen([exe,'--api','--cwd',cwd,'--useCaseSensitiveFileNames=true','--runExternalCode',*args],stdin=subprocess.PIPE,stdout=subprocess.PIPE,cwd=cwd,env=env)
        s.req('initialize',None)
    def b(s,d):
        n=len(d)
        if n<256: return bytes([0xc4,n])+d
        if n<65536: return b'\xc5'+struct.pack('>H',n)+d
        return b'\xc6'+struct.pack('>I',n)+d
    def rb(s):
        r=s.p.stdout; t=r.read(1)[0]
        n={0xc4:1,0xc5:2,0xc6:4}[t]; n=int.from_bytes(r.read(n),'big'); return r.read(n)
    def raw(s,m,payload):
        w=s.p.stdin; w.write(b'\x93\x01'+s.b(m.encode())+s.b(payload)); w.flush()
        r=s.p.stdout; h=r.read(1); assert h==b'\x93',h
        k=r.read(1)[0]
        if k==0xcc: k=r.read(1)[0]
        mm=s.rb(); pl=s.rb()
        if k not in(4,): 
            if k!=4 : pass
        return k,mm,pl
    def req(s,m,p):
        k,mm,pl=s.raw(m,json.dumps(p).encode() if not isinstance(p,bytes) else p)
        s.kind=k
        return pl
    def close(s): s.p.stdin.close(); s.p.kill(); s.p.wait()
class Async:
    def __init__(s, exe, cwd, args=(), env=None):
        s.p=subprocess.Popen([exe,'--api','--async','--cwd',cwd,'--useCaseSensitiveFileNames=true','--runExternalCode',*args],stdin=subprocess.PIPE,stdout=subprocess.PIPE,cwd=cwd,env=env)
        s.n=0; s.lock=threading.Lock(); s.done={}; s.cv=threading.Condition()
        threading.Thread(target=s.loop,daemon=True).start()
        s.req('initialize',None)
    def loop(s):
        r=s.p.stdout
        while True:
            n=None
            while True:
                l=r.readline()
                if not l: return
                if l==b'\r\n': break
                if l.lower().startswith(b'content-length'): n=int(l.split(b':')[1])
            m=json.loads(r.read(n))
            with s.cv:
                s.done[m.get('id')]=(m,time.time()); s.cv.notify_all()
    def send(s,m,p):
        with s.lock:
            s.n+=1; i=s.n
            if isinstance(p,bytes): body=('{"jsonrpc":"2.0","id":%d,"method":"%s","params":'%(i,m)).encode()+p+b'}'
            else: body=json.dumps({'jsonrpc':'2.0','id':i,'method':m,'params':p}).encode()
            s.p.stdin.write(b'Content-Length: %d\r\n\r\n'%len(body)+body); s.p.stdin.flush()
        return i
    def wait(s,i):
        with s.cv:
            while i not in s.done: s.cv.wait()
            m,t=s.done.pop(i)
        if 'error' in m: raise Exception(m['error'])
        return m.get('result')
    def req(s,m,p): return s.wait(s.send(m,p))
    def close(s): s.p.stdin.close(); s.p.kill(); s.p.wait()
def cpu(pid):
    f=open(f'/proc/{pid}/stat').read().rsplit(')',1)[1].split()
    return (int(f[11])+int(f[12]))*10
