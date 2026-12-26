import re,sys
t=open(sys.argv[1],errors='replace').read()
ev=[]
for m in re.finditer(r'DIAG (\d+\.\d+) (drained|ask|frame)([^\n]*?)(?=\[\d{10}\]|DIAG|\n)',t):
    ev.append((float(m[1]),m[2],m[3]))
ev.sort()
rows=[];last=None;fr=[]
for a,k,r in ev:
    if k=='drained':
        d=float(re.match(r'\s*([\d.]+)',r)[1])
        if d>4: last=(a,d); fr=[]
    elif k=='frame' and last:
        b=re.search(r'back=(\d+)',r); dt=re.search(r'dt=([\d.]+)',r); fr.append((a,int(b[1]) if b else -1,float(dt[1]) if dt else 0))
    elif k=='ask' and last:
        rows.append((last[0],last[1],a-last[0],fr)); last=None
for a,d,w,f in rows:
    b=[x[1] for x in f]; stuck=sum(1 for i in range(1,len(b)) if b[i]==b[i-1] and b[i]>0)
    print(f"{a/1e3:.2f} compute {d:7.1f} wait {w:7.1f} frames {len(f):3} stuck {stuck:3} longest {max([x[2] for x in f] or [0]):.0f}  {b[:14]}")
print('sum compute',sum(r[1] for r in rows),'wait',sum(r[2] for r in rows),'n',len(rows),'span',rows[-1][0]-rows[0][0])
