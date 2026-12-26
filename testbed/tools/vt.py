# vt.py gc|exe rttiname : vtables of the class
import os,struct,sys
G=os.path.expanduser("~")+"/Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/MacOS/"
def load(w):
    d=open(G+{'gc':'GameCore_XP2.dll','exe':'Civ6_Exe_Child'}[w],'rb').read()
    if d[:4]==b'\xca\xfe\xba\xbe':
        for i in range(struct.unpack('>I',d[4:8])[0]):
            c,s,o,z,a=struct.unpack('>5I',d[8+20*i:28+20*i])
            if c==0x100000c: d=d[o:o+z];break
    segs=[];off=32
    for _ in range(struct.unpack('<I',d[16:20])[0]):
        c,n=struct.unpack('<II',d[off:off+8])
        if c==0x19:
            name=d[off+8:off+24].rstrip(b'\0'); segs.append((name,)+struct.unpack('<4Q',d[off+24:off+56]))
        off+=n
    return d,segs
def va(segs,o):
    for n,v,vs,fo,fs in segs:
        if fo<=o<fo+fs: return v+o-fo
def fo(segs,a):
    for n,v,vs,f,fs in segs:
        if v<=a<v+fs: return f+a-v
def refs(d,segs,a):
    out=[]
    for n,v,vs,f,fs in segs:
        if n in(b'__TEXT',b'__LINKEDIT'): continue
        b=struct.pack('<Q',a)[:5]; p=f-1   # ignore the high bits (tags)
        while 0<=(p:=d.find(b,p+1,f+fs)):
            if (p-f)%8==0: out.append(v+p-f)
    return out
if __name__=='__main__':
    d,segs=load(sys.argv[1])
    p=d.find(b'\0'+sys.argv[2].encode()+b'\0')+1; a=va(segs,p); print('name',hex(a))
    for t in refs(d,segs,a):
        ti=t-8; print(' typeinfo',hex(ti))
        for r in refs(d,segs,ti):
            o=fo(segs,r); print('  vtable',hex(r+8),[hex(x&0xffffffffff) for x in struct.unpack('<24Q',d[o+8:o+8+192])])
