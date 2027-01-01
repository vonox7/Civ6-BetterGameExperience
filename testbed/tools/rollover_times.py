import re,sys,datetime as d
"""Turn times from the host's network log, as the game wrote them (whole seconds), and pauses of 3 s or more:

    python3 testbed/tools/rollover_times.py <net_message_debug.log>
"""
last=None;turn=None;t0=None;prev=''
for l in open(sys.argv[1],errors='replace'):
    m=re.match(r'\[(\d+-\d+-\d+ \d+:\d+:\d+)\]\s+(.*)',l)
    if not m: continue
    t=d.datetime.fromisoformat(m[1]); x=m[2]
    if 'Turn Phase: End of Game Turn' in x: t0=t
    if t0 and last and (t-last).seconds>=3: print('   pause',(t-last).seconds,'s in turn',turn,'|',prev[:110],'->',x[:110])
    if x.startswith('Game Turn: '): turn=x[11:]
    if t0 and re.match(r'Player 0 set TurnActive 1',x): print('turn',turn,'rollover',(t-t0).seconds,'s'); t0=None
    last=t;prev=x
