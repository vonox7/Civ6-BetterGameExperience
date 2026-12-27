"""On which turns did two games of a match draw different random numbers? The resolutions of the World Congress come from the same numbers, at the end of its turn.

    python3 testbed/tools/rand_turns.py <run folder> <first turn>"""
import sys,pathlib,collections
run=pathlib.Path(sys.argv[1]); t0=int(sys.argv[2])
d=[]
for g in 'ab':
    c=collections.defaultdict(list)
    for l in (run/g/'Logs/RandCalls.csv').read_text(errors='replace').splitlines()[1:]:
        p=[x.strip() for x in l.split(',')]
        if p[0].isdigit(): c[int(p[0])].append(tuple(p[1:]))
    d.append(c)
for t in sorted(set(d[0])|set(d[1])):
    if t<t0: continue
    a,b=d[0][t],d[1][t]
    n=next((i for i,(x,y) in enumerate(zip(a,b)) if x!=y),None if len(a)==len(b) else min(len(a),len(b)))
    w=[r for r in a if 'ongress' in ' '.join(r) or 'esolution' in ' '.join(r)]
    print(t,len(a),len(b),'same' if a==b else f'first difference at {n}: {a[n:n+1]} {b[n:n+1]}',w[:2])
