#!/usr/bin/env python3
# scale.py <rsvelte> [filter] : time ratio per doubling, for one dimension at a time
import sys,os,subprocess,time,re
S=__import__('os').environ['SCRATCH']+'/format/scale'
R=sys.argv[1]; flt=sys.argv[2] if len(sys.argv)>2 else ''
def nest(o,c,n,mid): return o*n+mid+c*n
def script(b,extra=''): return '<script lang="ts">\n'+b+'\n</script>\n'+extra
D={}
def d(name,start,cap=None):
    def w(f): D[name]=(f,start,cap); return f
    return w
@d('siblings: block <p>',1000)
def _(n): return '\n'.join('<p class="a">some text %d</p>'%i for i in range(n))
@d('siblings: inline <b>, no space',1000)
def _(n): return '<p>'+''.join('<b>x%d</b>'%i for i in range(n))+'</p>'
@d('inline run: text+el+mustache',1000)
def _(n): return '<p>'+' '.join('word <b>x%d</b> {v%d}'%(i,i) for i in range(n))+'</p>'
@d('inline run: mustaches only',1000)
def _(n): return '<p>'+''.join('{v%d}'%(i) for i in range(n))+'</p>'
@d('text words',5000)
def _(n): return '<p>'+' '.join('word%d'%i for i in range(n))+'</p>'
@d('depth: block div',50,2000)
def _(n): return nest('<div>','</div>',n,'x')
@d('depth: inline span',50,2000)
def _(n): return nest('<span>','</span>',n,'x')
@d('depth: inline span + siblings',50,2000)
def _(n): return nest('<span>a <b>y</b> ',' c</span>',n,'x')
@d('depth: div with attrs',50,2000)
def _(n): return nest('<div class="a b c" id="x" onclick={() => foo(1)}>text ','</div>',n,'x')
@d('depth: component',50,2000)
def _(n): return nest('<Foo a={1} b="x">','</Foo>',n,'x')
@d('depth: {#if}',50,2000)
def _(n): return nest('{#if a}<i>t</i>','{/if}',n,'x')
@d('depth: {#each}',50,2000)
def _(n): return nest('{#each a as b}<i>t</i>','{/each}',n,'x')
@d('depth: {#if} inside inline',50,1000)
def _(n): return nest('<span>{#if a}t','{/if}</span>',n,'x')
@d('depth: {#snippet}',50,1000)
def _(n): return ''.join('<Foo>{#snippet s%d(a, b)}t'%i for i in range(n))+'x'+'{/snippet}</Foo>'*n
@d('chain: {:else if}',500)
def _(n): return '{#if a}x'+''.join('{:else if b%d === 1}<p>y</p>'%i for i in range(n))+'{/if}'
@d('depth: {:else}{#if}',50,1000)
def _(n): return nest('{#if a}x{:else}','{/if}',n,'y')
@d('attributes on one element',500)
def _(n): return '<div '+' '.join('data-a%d="v%d"'%(i,i) for i in range(n))+'>x</div>'
@d('expr attributes on one element',500)
def _(n): return '<Foo '+' '.join('a%d={b.c(%d)}'%(i,i) for i in range(n))+'>x</Foo>'
@d('class words in one attr',5000)
def _(n): return '<div class="'+' '.join('cls-%d'%(i) for i in range(n))+'">x</div>'
@d('class words + mustaches in one attr',1000)
def _(n): return '<div class="'+' '.join('cls-%d {x%d}'%(i,i) for i in range(n))+'">x</div>'
@d('html comments',1000)
def _(n): return '\n'.join('<!-- c%d --><p>a</p>'%i for i in range(n))
@d('js comments in template exprs',500)
def _(n): return '\n'.join('<p>{/* c%d */ a}</p>'%i for i in range(n))
@d('<pre> lines',2000)
def _(n): return '<pre>'+'\n'.join('line %d  x'%i for i in range(n))+'</pre>'
@d('css rules',500)
def _(n): return '<p>x</p><style>'+'\n'.join('.a%d > b { color: red; margin: 0 1px 2px }'%i for i in range(n))+'</style>'
@d('css declarations in a rule',1000)
def _(n): return '<p>x</p><style>a {'+'\n'.join('--v%d: 1px;'%i for i in range(n))+'}</style>'
@d('css selectors in a rule',1000)
def _(n): return '<p>x</p><style>'+', '.join('.a%d b'%i for i in range(n))+'{color:red}</style>'
@d('css nesting depth',50,800)
def _(n): return '<p>x</p><style>'+nest('.a { color: red; ','}',n,'')+'</style>'
@d('css value commas',1000)
def _(n): return '<p>x</p><style>a { transition: '+', '.join('p%d 1s'%i for i in range(n))+'}</style>'
@d('css calc depth',20,400)
def _(n): return '<p>x</p><style>a { width: '+nest('calc(1px + ',')',n,'2px')+'}</style>'
@d('css comments',500)
def _(n): return '<p>x</p><style>'+'\n'.join('/* c%d */ .a%d { color: red; /* d */ }'%(i,i) for i in range(n))+'</style>'
@d('script statements',1000)
def _(n): return script('\n'.join('const a%d = foo(b, %d);'%(i,i) for i in range(n)))
@d('imports',500)
def _(n): return script('\n'.join('import { a%d, b%d } from "./m%d.js";'%(i,i,i) for i in range(n)))
@d('import specifiers',1000)
def _(n): return script('import { '+', '.join('a%d'%i for i in range(n))+' } from "x";')
@d('js line comments',1000)
def _(n): return script('\n'.join('// c%d\nlet a%d = 1; // t'%(i,i) for i in range(n)))
@d('jsdoc comments',500)
def _(n): return script('\n'.join('/**\n * c%d\n * @param a foo\n */\nfunction f%d(a: string) { return a }'%(i,i) for i in range(n)))
@d('array numbers',2000)
def _(n): return script('const a = ['+', '.join(str(i) for i in range(n))+'];')
@d('array strings',2000)
def _(n): return script('const a = ['+', '.join('"s%d"'%i for i in range(n))+'];')
@d('array objects',1000)
def _(n): return script('const a = ['+', '.join('{ a: %d, b: "x" }'%i for i in range(n))+'];')
@d('object props',1000)
def _(n): return script('const a = { '+', '.join('p%d: %d'%(i,i) for i in range(n))+'};')
@d('member chain .a.b.c',500)
def _(n): return script('const a = x'+''.join('.p%d'%i for i in range(n))+';')
@d('call chain .a().b()',200)
def _(n): return script('const a = x'+''.join('.p%d(%d)'%(i,i) for i in range(n))+';')
@d('call chain with arrows',100)
def _(n): return script('const a = x'+''.join('.p%d((a) => a.b(%d))'%(i,i) for i in range(n))+';')
@d('call chain with block arrows',100)
def _(n): return script('x'+''.join('.p%d((a) => { return a; })'%(i) for i in range(n))+';')
@d('binary a + b + c',500)
def _(n): return script('const a = '+' + '.join('v%d'%i for i in range(n))+';')
@d('binary mixed && ||',500)
def _(n): return script('const a = '+' || '.join('(v%d && w%d)'%(i,i) for i in range(n))+';')
@d('ternary chain',50,1600)
def _(n): return script('const a = '+''.join('c%d ? v%d : '%(i,i) for i in range(n))+'z;')
@d('ternary depth in consequent',20,800)
def _(n): return script('const a = '+nest('c ? ',' : z',n,'y')+';')
@d('template literal exprs',500)
def _(n): return script('const a = `'+''.join('t${v%d}'%i for i in range(n))+'`;')
@d('template literal depth',8,256)
def _(n): return script('const a = '+nest('`t${','}`',n,'x')+';')
@d('nested calls f(f(',8,512)
def _(n): return script('const a = '+nest('foo(',')',n,'x')+';')
@d('nested calls f(a, f(a,',8,512)
def _(n): return script('const a = '+nest('foo(a, ',')',n,'x')+';')
@d('nested callbacks block',8,256)
def _(n): return script(nest('foo(a, () => { ',' });',n,'x;'))
@d('nested callbacks block, first arg',8,256)
def _(n): return script(nest('foo(() => { ',' }, 100);',n,'x;'))
@d('nested callbacks expr',8,256)
def _(n): return script('const a = '+nest('foo(a, (b) => ',')',n,'x')+';')
@d('nested callbacks expr, one arg',8,256)
def _(n): return script('const a = '+nest('foo((b) => ',')',n,'x')+';')
@d('nested callbacks expr, first arg',8,256)
def _(n): return script('const a = '+nest('foo((b) => ',', 1)',n,'x')+';')
@d('nested call object arg',8,256)
def _(n): return script('const a = '+nest('foo({ a: ',' })',n,'x')+';')
@d('nested call array arg',8,256)
def _(n): return script('const a = '+nest('foo([',' ])',n,'x')+';')
@d('nested chain in callback',8,256)
def _(n): return script('const a = '+nest('foo.bar().map((b) => ',').baz()',n,'x')+';')
@d('nested chain in callback, block',4,128)
def _(n): return script('const a = '+nest('foo.bar().map((b) => { return ','; }).baz()',n,'x')+';')
@d('nested new Promise',8,256)
def _(n): return script('const a = '+nest('new P((r) => ',')',n,'x')+';')
@d('nested arrow chain',8,512)
def _(n): return script('const a = '+nest('(b) => ','',n,'x')+';')
@d('nested object literal',8,512)
def _(n): return script('const a = '+nest('{ a: ',' }',n,'x')+';')
@d('nested array literal',8,512)
def _(n): return script('const a = '+nest('[','] ',n,'x')+';')
@d('nested array literal, 2 elems',8,512)
def _(n): return script('const a = '+nest('[1, ','] ',n,'x')+';')
@d('nested parens binary',8,512)
def _(n): return script('const a = '+nest('a * (b + ',')',n,'x')+';')
@d('nested await call',8,256)
def _(n): return script('const a = '+nest('await foo(',')',n,'x')+';')
@d('nested assignment a = b = c',8,512)
def _(n): return script(nest('a = ','',n,'x')+';')
@d('nested if stmts',8,512)
def _(n): return script(nest('if (a) { ',' }',n,'x;'))
@d('else-if stmts',50,3200)
def _(n): return script('if (a) {x;}'+''.join(' else if (b%d) {y;}'%i for i in range(n)))
@d('nested functions',8,512)
def _(n): return script(nest('function f() { ',' }',n,'x;'))
@d('ts union members',500)
def _(n): return script('type A = '+' | '.join('"s%d"'%i for i in range(n))+';')
@d('ts nested generics',8,256)
def _(n): return script('type A = '+nest('Array<','>',n,'x')+';')
@d('ts nested object types',8,256)
def _(n): return script('type A = '+nest('{ a: ',' }',n,'x')+';')
@d('ts conditional type chain',20,1280)
def _(n): return script('type A<T> = '+''.join('T extends c%d ? v%d : '%(i,i) for i in range(n))+'z;')
@d('ts interface members',1000)
def _(n): return script('interface A { '+' '.join('p%d: string;'%i for i in range(n))+' }')
@d('$props destructure',500)
def _(n): return script('let { '+', '.join('p%d = %d'%(i,i) for i in range(n))+' }: Props = $props();')
@d('snippet heads',500)
def _(n): return '\n'.join('{#snippet s%d(a, b)}<p>x</p>{/snippet}'%i for i in range(n))
@d('{@const} tags',300)
def _(n): return '{#if a}'+'\n'.join('{@const c%d = foo(a, b)}'%i for i in range(n))+'<p>x</p>{/if}'
@d('template handlers with blocks',300)
def _(n): return '\n'.join('<button onclick={() => { a = %d; b(); }}>x</button>'%i for i in range(n))
@d('template: nested ternary markup expr',8,256)
def _(n): return '<p>{'+nest('a ? ',' : z',n,'y')+'}</p>'
@d('elements with 40 long attrs nesting',4,64)
def _(n): return nest('<Foo '+' '.join('aaaaaaaaaa%d={bbbbbbbbbb.cccccccc(%d)}'%(i,i) for i in range(40))+'>','</Foo>',n,'x')
import statistics
def t(path):
    best=1e9
    for i in range(4):
        a=time.perf_counter(); p=subprocess.run([R,'format','--check','--threads=1',path],stdout=subprocess.PIPE,stderr=subprocess.PIPE,cwd=S); b=time.perf_counter()-a
        best=min(best,b)
        if b>1.5: break
    return best*1000,p
open(S+'/.oxfmtrc.json','w').write('{}')
open(S+'/base.svelte','w').write('<p>x</p>\n'); base=t('base.svelte')[0]
rows=[]
for name,(f,start,cap) in D.items():
    if flt and flt not in name: continue
    n=start; pts=[]; err=''
    while True:
        s=f(n); p=re.sub('[^a-z0-9]+','_',name.lower())+'.svelte'
        open(S+'/'+p,'w').write(s)
        ms,r=t(p); ms-=base
        if r.returncode not in (0,1): err='exit %d %s'%(r.returncode,(r.stderr.decode(errors='replace').strip().splitlines() or [''])[0][:100]); break
        pts.append((n,ms,len(s)))
        if ms>250 or n*2>(cap or 200000): break
        n*=2
    ratios=['%.2f'%(pts[i][1]/pts[i-1][1]) for i in range(1,len(pts)) if pts[i-1][1]>1.0]
    last=pts[-1] if pts else (0,0,1)
    flag=' <<<' if ratios and max(float(x) for x in ratios[-2:])>2.6 else ''
    print('%-42s n=%-7d %8.1f ms %7.0f ns/B  ratios %s %s%s'%(name,last[0],last[1],last[1]*1e6/last[2],' '.join(ratios[-5:]),err,flag),flush=True)
