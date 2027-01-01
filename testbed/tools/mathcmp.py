import ctypes,sys,math,zlib,array,platform
win=sys.platform=='win32'
L=ctypes.CDLL('ucrtbase' if win else '/usr/lib/libSystem.B.dylib')
def fn(n,t,k):
    f=getattr(L,n); f.restype=t; f.argtypes=[t]*k; return f
F,D=ctypes.c_float,ctypes.c_double
powf,expf,logf,pow_,exp=fn('powf',F,2),fn('expf',F,1),fn('logf',F,1),fn('pow',D,2),fn('exp',D,1)
f32=lambda x:F(x).value
fx=lambda s:math.floor(s)*256+int((s-math.floor(s))*256)
def run(tag):
    out={}
    out['culture']=[int(pow_(m,f32(e))) for e in (1.3,1.25,1.5,1.2) for m in range(1,20001)]
    out['growth']=[fx(powf(n,e)) for e in (1.5,1.3,1.4,1.2,1.25,1.6) for n in range(0,2001)]
    r=[expf(q/256) for q in range(-8*256,8*256)]
    out['damage_raw']=[ctypes.c_uint32.from_buffer_copy(F(x)).value for x in r]
    out['damage']=[math.floor(f32(f32(x*s)+.5)) for x in r for s in range(1,80)]
    out['strength']=[int(powf(f32(f32(p*f32(.01))*v),n)) for p in range(0,205,5) for v in range(-20,21) for n in range(1,12)]
    out['cost']=[int(exp(a/100*b)*c) for a in range(1,16) for b in range(0,70) for c in range(1,400)]
    out['barb']=[fx(expf(f32(f32(.04)*i))) for i in range(-150,151)]
    out['ai_raw']=[ctypes.c_uint32.from_buffer_copy(F(powf(f32(b),n))).value for b in (.97,.95,.9) for n in range(0,400)]
    out['log']=[int(logf(n)) for n in range(1,100000)]
    with open('mathcmp_%s.txt'%tag,'w') as g:
        for k,v in out.items(): g.write(k+' '+' '.join(map(str,v))+'\n')
run('win' if win else 'mac')
if win:
    L._set_FMA3_enable(0); run('win0'); print('done', platform.processor())
