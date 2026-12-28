# Definite-initialisation of 4-byte stack words: reports loads of a word no path (or not every path) stored,
# in functions that never pass that stack area's address before.
import re,os,sys
D=os.path.expanduser("~/Library/Application Support/BetterGameExperience/testbed/disasm/GameCore_XP2.arm64.s")
SZ={'q':16,'d':8,'x':8,'s':4,'w':4}
def num(s): return int(s,16) if s else 0
def funcs():
    cur=[]
    for l in open(D,errors='replace'):
        m=re.match(r'\s*([0-9a-f]+):\s+(\S+)\s*(.*)',l)
        if not m: continue
        a=int(m[1],16); op=m[2]; ar=m[3].split(';')[0].split('<')[0].strip()
        if cur and op=='sub' and ar.startswith('sp, sp') or (cur and op=='stp' and ar.endswith(']!') and '[sp' in ar):
            if cur[-1][1] in('ret','b','bl','br','udf','nop','blr','brk'): yield cur; cur=[]
        cur.append((a,op,ar))
    yield cur
def analyse(f):
    idx={x[0]:i for i,x in enumerate(f)}
    n=len(f)
    if n>4000: return []
    size=0
    m=re.match(r'sp, sp, #(0x[0-9a-f]+)',f[0][2]) if f[0][1]=='sub' else None
    if not m: return []
    size=num(m[1])
    ops=[]
    for a,op,ar in f:
        st=[];ld=[];taken=None
        mm=re.search(r'\[sp(?:, #(-?0x[0-9a-f]+))?\](!?)',ar)
        if mm and not mm[2]:
            o=num(mm[1]); regs=[r.strip() for r in ar[:mm.start()].split(',') if r.strip()]
            k=[SZ.get(r[0],0) if not r.startswith('xzr') and not r.startswith('wzr') else (8 if r[0]=='x' else 4) for r in regs]
            if op in('str','stp','stur'): 
                for z in k: st+=range(o//4,(o+z+3)//4); o+=z
            elif op in('strb','strh','sturb','sturh'): st+=[o//4]
            elif op in('ldr','ldp','ldur'):
                for r,z in zip(regs,k): ld+=[(w,r) for w in range(o//4,(o+z+3)//4)]; o+=z
        m2=re.match(r'(x\d+), sp(?:, #(0x[0-9a-f]+))?$',ar)
        if op in('add','mov') and m2: taken=num(m2[2])//4
        ops.append((st,ld,taken))
    W=size//4; ALL=(1<<W)-1
    IN=[ALL]*n; IN[0]=0; work=[0]; seen={0}
    while work:
        i=work.pop(); st,ld,tk=ops[i]; o=IN[i]
        for w in st:
            if w<W: o|=1<<w
        if tk is not None: o|=ALL&~((1<<max(tk,0))-1)
        a,op,ar=f[i]; suc=[]
        if op not in('ret','b','br'): suc.append(i+1)
        if op=='b' or op.startswith('b.') or op in('cbz','cbnz','tbz','tbnz'):
            t=re.findall(r'0x([0-9a-f]+)',ar)
            if t and int(t[-1],16) in idx: suc.append(idx[int(t[-1],16)])
        for s in suc:
            if s>=n: continue
            v=IN[s]&o
            if v!=IN[s] or s not in seen: IN[s]=v; seen.add(s); work.append(s)
    r=[]
    for i in seen:
        for w,reg in ops[i][1]:
            if w<W and not IN[i]>>w&1: r.append((f[i][0],f[i][1],f[i][2],w*4))
    return r
lo,hi=int(sys.argv[1],16),int(sys.argv[2],16)
for f in funcs():
    if not f or f[0][0]<lo or f[0][0]>=hi: continue
    r=analyse(f)
    if r:
        d={}
        for a,op,ar,w in r: d.setdefault((a,op,ar),[]).append(hex(w))
        print(hex(f[0][0]),'; '.join(f'{a:x} {op} {ar} words {",".join(v)}' for (a,op,ar),v in list(d.items())[:4]))
