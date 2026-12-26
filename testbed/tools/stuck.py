import re,sys,collections
t=open(sys.argv[1],errors='replace').read()
F=[]
for m in re.finditer(r'DIAG (\d+\.\d+) frame dt=([\d.]+) took=[\d.]+ \| (.*?) \[(.*?)\] \[(.*?)\] \|',t):
    F.append((float(m[1]),float(m[2]),m[3],m[4],m[5]))
F.sort()
T=collections.Counter();blk=collections.Counter()
for a,b in zip(F,F[1:]):
    if 'busy=0' not in a[2]: continue
    d=b[0]-a[0]
    ids=[x.split(',')[0].split(':')[0] for x in a[3].split()]
    k=' '.join(ids[:4]) or ('-empty, back' if a[4].strip() else '-both empty')
    T[k]+=d
print('total',sum(T.values()))
for k,v in T.most_common(25): print(f'{v:8.0f} ms  {k}')
seen=set();n=0
for a in F:
    if 'busy=0' in a[2] and a[3].strip():
        e=a[3].split()[0]
        if e not in seen:
            seen.add(e); n+=1
            if n<14: print(round(a[0]),a[3][:260],'||',a[4][:120])
