#!/usr/bin/env python3
"""merge_tables.py: during a merge with conflicts in proxy/src/patch.rs, joins the sorted address tables (MOVED, FIXUPS, ...) of both
sides: what either added stays, what either removed goes. Conflicts elsewhere in the file are left and named. Then run `cargo test`."""
import re,subprocess
f="proxy/src/patch.rs"; s=open(f).read()
row=re.compile(r"\((0x[0-9a-fx_]+)((?:, 0x[0-9a-f_]+)+)\)")
def tab(ref):
    t=subprocess.run(["git","show",f"{ref}:{f}"],capture_output=True,text=True).stdout
    return {m[1]:[tuple(int(x,16) for x in re.findall(r"0x[0-9a-f_]+",r[0])) for r in row.finditer(m[3])] for m in re.finditer(r"const (\w+): \[\((.*?)\); \d+\] = \[\n(.*?)\n\];",t,re.S)}
O,T,B=tab("HEAD"),tab("MERGE_HEAD"),tab(subprocess.run(["git","merge-base","HEAD","MERGE_HEAD"],capture_output=True,text=True).stdout.strip())
def fmt(r):
    def big(v): h="%09x"%v; return f"0x{h[0]}_{h[1:5]}_{h[5:]}"
    return "("+", ".join(big(v) if v>0xffff else "0x%02x"%v for v in r)+")"
for name in set(O)|set(T):
    o,t,b=map(lambda d:set(d.get(name,[])),(O,T,B))
    if not (o-b and t-b): 
        if o==t==b: continue
    u=(o|t)-(b-o)-(b-t); rows=sorted(u); keys=[r[0] for r in rows]
    dup=[hex(k) for k in keys if keys.count(k)>1] if len(set(keys))<len(keys) else []
    print(name,"base",len(b),"ours",len(o),"theirs",len(t),"->",len(rows),"dup",dup,"removed",len(b-o),len(b-t), "sorted before", O.get(name)==sorted(O.get(name,[])))
    lines=[]; cur="   "
    for r in rows:
        x=" "+fmt(r)+","
        if len(cur+x)>118: lines.append(cur); cur="   "
        cur+=x
    lines.append(cur)
    m=re.search(r"const "+name+r": \[\((?:[^)]*)\); \d+\] = \[\n",s); ends=s.index("\n];",m.start())
    head=re.sub(r"; \d+\]",f"; {len(rows)}]",m[0],1); start=m.start()
    # a marker just before the header belongs to this table
    s=s[:start]+head+"\n".join(lines)+s[ends:]
s=re.sub(r"<<<<<<< HEAD\n(?=const)","",s); open(f,"w").write(s); print("markers left",re.findall(r"^(?:<<<<<<<|=======|>>>>>>>).*",s,re.M))
