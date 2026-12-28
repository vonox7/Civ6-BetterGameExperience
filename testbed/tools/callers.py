# callers.py gc|exe <hex address>... : direct calls to a function (run dis.sh once before)
import os,sys,re,bisect,pickle
w,*t=sys.argv[1:]
f={'gc':'GameCore_XP2','exe':'Civ6_Exe_Child'}[w]
D=os.path.expanduser('~/Library/Application Support/BetterGameExperience/testbed/disasm/')
st=pickle.load(open(D+w+'.starts','rb'))

pat=re.compile(r'^\s*([0-9a-f]+)[:\t]\s*(bl?)\s+0x('+'|'.join(t)+r')\b')
for l in open(D+f+'.arm64.s'):
    if '0x' in l:
        m=pat.match(l)
        if m: a=int(m[1],16); print(m[2],m[3],'from',hex(st[bisect.bisect_right(st,a)-1]),'at',hex(a))
