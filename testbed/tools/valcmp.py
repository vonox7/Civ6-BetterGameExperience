"""valcmp.py w,a,b: the AI's valuation tables in the logs of these games (build of branch valuation-log), compared turn by turn."""
import re,collections,sys
from pathlib import Path
T=str(Path.home()/'Library/Application Support/BetterGameExperience/testbed')+'/'
D={}
for g in sys.argv[1].split(','):
    d=collections.defaultdict(list)
    for l in open(f'{T}{g}/bge/RolloverProxy.log',errors='replace'):
        m=re.search(r'^\[(\d+)\] valuation (\d+): (.*)',l)
        if m: d[int(m[2])].append((int(m[1]),m[3]))
    D[g]=d
gs=list(D)
for p in sorted(D[gs[0]]):
    ns=[len(D[g][p]) for g in gs]; n=min(ns)
    # align from the end
    bad=[]
    for k in range(n):
        v=[D[g][p][k][1] for g in gs]
        if len(set(v))>1: bad.append((k,v,D[gs[0]][p][k][0]))
    print(p,ns,'different',len(bad))
    for k,v,t in bad[-2:]:
        print('   -%d'%k,t); [print('     ',g,x[:600]) for g,x in zip(gs,v)]
