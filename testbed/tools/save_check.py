import zlib,struct,sys,hashlib
for f in sys.argv[1:]:
    d=open(f,'rb').read(); k=-1
    while (k:=d.find(b'\x00\x00\x01\x00\x78',k+1))>=0:
        raw=b'';p=k;c=[]
        while p+4<=len(d):
            n=struct.unpack('<I',d[p:p+4])[0]
            if n>0x10000: break
            raw+=d[p+4:p+4+n]; p+=4+n; c.append(n)
            if n<0x10000: break
        z=zlib.decompressobj(-15)
        try: out=z.decompress(raw[2:]); print(f[-20:],len(d),'at',k,'to',p,'chunks',len(c),'raw',len(out),'eof',z.eof,'rest',z.unused_data.hex(),'adler %08x'%zlib.adler32(out),hashlib.md5(out).hexdigest()[:8], raw[:2].hex())
        except Exception as e: print(f[-20:],k,e,len(raw))
