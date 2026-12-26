#!/bin/bash
# dis.sh gc|exe addr : prints function containing addr
D="$HOME/Library/Application Support/BetterGameExperience/testbed/disasm"
TESTBED="$(cd "$(dirname "$0")/.." && pwd)" python3 - "$@" "$D" <<'P'
import sys,bisect,subprocess,os,pickle,mmap,re
which,addr,*rest=sys.argv[1:]; D=rest[-1]; addr=int(addr,16)
sys.path.insert(0,os.environ['TESTBED'])
c=f"{D}/{which}.starts"
if not os.path.exists(c):
    import turnprofile; pickle.dump(turnprofile.starts({'gc':'GameCore_XP2.dll','exe':'Civ6_Exe_Child'}[which]),open(c,'wb'))
t=pickle.load(open(c,'rb')); i=bisect.bisect_right(t,addr)-1; a,b=t[i],t[i+1]
f=open(f"{D}/{'GameCore_XP2' if which=='gc' else 'Civ6_Exe_Child'}.arm64.s",'rb'); m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
def pos(x):
    # binary search on lines
    lo,hi=0,len(m)
    while hi-lo>200:
        mid=(lo+hi)//2; p=m.find(b"\n",mid)+1; mm=re.match(rb"\s*([0-9a-f]+)[:\t]",m[p:p+40])
        while not mm and p<hi:
            p=m.find(b"\n",p)+1; mm=re.match(rb"\s*([0-9a-f]+)[:\t]",m[p:p+40])
        if not mm or int(mm[1],16)>=x: hi=mid
        else: lo=mid
    p=m.find(b"\n",lo)+1
    while True:
        mm=re.match(rb"\s*([0-9a-f]+)[:\t]",m[p:p+40])
        if mm and int(mm[1],16)>=x: return p
        p=m.find(b"\n",p)+1
s=m[pos(a):pos(b)].decode()
s=re.sub(r":\s+\t|\t",": ",s,); s=re.sub(r" <[^>]*(DllDestroyGameContext|DllCreateGameContext|dyld_stub_binder)[^>]*>","",s)
print(f"function {a:x}..{b:x} size {b-a:x}"); print(s)
P
