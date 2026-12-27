"""Per run and turn: the wait and the part of the city-states (start of the first to start of the player behind them), from `turn_log=on`.

    python3 testbed/tools/batch_times.py <run folder>...      starts no game; city-states are the players 6 to 61
"""
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from wait_curve import turns
for d in map(Path,sys.argv[1:]):
    for s in 'cab':
        log=d/s/'RolloverProxy.log'
        if not log.exists(): continue
        ts=list(turns(log))
        if not ts: print(d.name,s,'no turns'); continue
        w=[t['wait'] for t in ts]; cs=[sum(b+g for p,b,g in t['parts'] if 6<=p<62) for t in ts]; cb=[sum(b for p,b,g in t['parts'] if 6<=p<62) for t in ts]; n=[sum(1 for p,_,_ in t['parts'] if 6<=p<62) for t in ts]
        m=lambda x:sum(x)/len(x)
        print(f"{d.name:36} {s} n={len(ts)} wait {m(w):5.0f}  cs {m(cs):5.0f} (block {m(cb):4.0f}, {m(n):.1f} states)  rest {m(w)-m(cs):5.0f} | {[(t['turn'],round(t['wait']),round(c)) for t,c in zip(ts,cs)]}")
