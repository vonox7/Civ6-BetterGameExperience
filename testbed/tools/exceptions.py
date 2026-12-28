"""Exceptions in a Mac binary (arm64): who throws, who catches, what each function reaches. Read only."""
import struct,re,subprocess,os,pickle,array,bisect,collections
M=os.path.expanduser("~/Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/")
D=os.path.expanduser("~/Library/Application Support/BetterGameExperience/testbed/disasm/")
class Bin:
    def __init__(s,file,bin,starts,base):
        s.b=open(D+bin,'rb').read(); s.st=sorted(pickle.load(open(D+starts,'rb'))); s.base=base; s.seg=[]; s.sec={}
        o=32
        for _ in range(struct.unpack_from('<I',s.b,16)[0]):
            c,z=struct.unpack_from('<II',s.b,o)
            if c==0x19:
                s.seg.append((s.b[o+8:o+24].strip(b'\0').decode(),)+struct.unpack_from('<QQQQ',s.b,o+24))
                for k in range(struct.unpack_from('<I',s.b,o+64)[0]):
                    q=o+72+80*k; s.sec[s.b[q:q+16].strip(b'\0').decode()]=struct.unpack_from('<QQI',s.b,q+32)
            o+=z
        s.stub={}
        for l in subprocess.run(['otool','-arch','arm64','-Iv',M+file],capture_output=True,text=True).stdout.splitlines():
            m=re.match(r'0x([0-9a-f]+)\s+\d+ (\S+)',l)
            if m: s.stub.setdefault(int(m[1],16),m[2])
        s.names={int(p[0],16):p[2] for p in map(str.split,subprocess.run(['nm','-arch','arm64',M+file],capture_output=True,text=True).stdout.splitlines()) if len(p)==3 and p[1] in 'tT'}
        va,sz,fo=s.sec['__text']; s.text=(va,va+sz)
        w=array.array('I',s.b[fo:fo+sz//4*4]); st=s.st; k=0
        s.calls=collections.defaultdict(set); s.virt=collections.Counter(); s.sites=[]
        for i,v in enumerate(w):
            a=va+4*i
            while k+1<len(st) and st[k+1]<=a: k+=1
            f=st[k]; op=v>>26
            if op in(0x25,5):
                d=v&0x3ffffff; d-=(d>>25)<<26; t=a+4*d; e=st[k+1] if k+1<len(st) else va+sz
                if t in s.stub: s.calls[f].add(s.stub[t]); s.sites.append((a,f,s.stub[t])) if 'cxa' in s.stub[t] or 'throw' in s.stub[t] else 0
                elif op==0x25 or not f<=t<e: s.calls[f].add(t)
            elif (v&0xfffffc1f) in (0xd63f0000,0xd61f0000): s.virt[f]+=1
        u=s.sec['__unwind_info'][2]; I=lambda q:struct.unpack_from('<I',s.b,u+q)[0]
        io,n=I(20),I(24); fi=[I(io+12*q+8) for q in range(n)]
        s.T={base+I(p):base+I(p+4) for p in range(fi[0],fi[-1],8)}
    def fn(s,a): return s.st[bisect.bisect_right(s.st,a)-1]
    def off(s,a):
        for n,va,vs,fo,fs in s.seg:
            if va<=a<va+fs: return fo+a-va
    def u32(s,a): return struct.unpack_from('<I',s.b,s.off(a))[0]
    def table(s,f):
        if f not in s.T: return []
        b=s.b; o=s.off(s.T[f]); r=[]
        def ul(o):
            r=z=0
            while 1:
                c=b[o];o+=1;r|=(c&127)<<z;z+=7
                if c<128:return r,o
        def sl(o):
            r=z=0
            while 1:
                c=b[o];o+=1;r|=(c&127)<<z;z+=7
                if c<128:return (r-(1<<z) if c&64 else r),o
        if b[o]!=255: return None
        tt=b[o+1];o+=2;tb=0
        if tt!=255: d,o=ul(o);tb=o+d
        cs=b[o];o+=1;L,o=ul(o);act=o+L
        while o<act:
            if cs==1: a,o=ul(o);l,o=ul(o);p,o=ul(o);ac,o=ul(o)
            else: a,l,p=struct.unpack_from('<III',b,o);o+=12;ac,o=ul(o)
            ty=[]
            if p:
                if ac==0: ty=['cleanup']
                q=act+ac-1
                while ac:
                    fl,q1=sl(q);nx,_=sl(q1)
                    ty.append('cleanup' if fl==0 else ('ALL' if struct.unpack_from('<i',b,tb-4*fl)[0]==0 else 'type') if fl>0 else 'filter')
                    if nx==0:break
                    q=q1+nx
            r.append((f+a,f+a+l,f+p if p else 0,ty))
        return r
    def reach(s,f):
        q=collections.deque([f]);par={f:None};hit=[];virt=0
        while q:
            g=q.popleft();virt+=bool(s.virt.get(g))
            for t in s.calls.get(g,()):
                if isinstance(t,str):
                    if 'throw' in t and 'nothrow' not in t: hit.append((g,t))
                elif t not in par: par[t]=g;q.append(t)
        return par,hit,virt
    def path(s,par,g):
        r=[]
        while g is not None: r.append(s.names.get(g,hex(g))[:44]);g=par[g]
        return ' < '.join(r)
def load(w):
    p=f'exc_{w}.pickle'
    if not os.path.exists(p):
        o=Bin(*({'exe':('Civ6_Exe_Child','Civ6_Exe_Child.arm64.bin','exe.starts',0x100000000),'gc':('GameCore_XP2.dll','GameCore_XP2.arm64.bin','gc.starts',0)}[w])); pickle.dump(o.__dict__,open(p,'wb'))
    o=Bin.__new__(Bin); o.__dict__=pickle.load(open(p,'rb')); return o
