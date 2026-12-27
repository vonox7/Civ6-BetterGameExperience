import re,sys,os,collections
R=os.path.expanduser("~/Library/Application Support/BetterGameExperience/testbed/runs/")+sys.argv[1]
for g in 'abd':
    f=f'{R}/{g}/Logs/net_message_debug.log'
    if not os.path.exists(f): continue
    t=None; turns=[]; c=collections.OrderedDict(); v=collections.OrderedDict(); ty=''
    for l in open(f,errors='replace'):
        if m:=re.search(r'Game Turn Ended: (\d+)',l): t=int(m[1]); turns.append(t)
        if m:=re.search(r'out of sync \((data hash|delta data) mismatch\).*AutoArchive=(\S+) (\S+)',l):
            ty=m[2]; c.setdefault((t,m[1]),collections.Counter())[ty]+=1
        if m:=re.search(r'Variable Out Of Sync\s*:\s*(\S+)',l): v.setdefault(t,collections.Counter())[ty+'.'+m[1]]+=1
    print(g,'turns ended',len(set(turns)),turns[:1],turns[-1:])
    for k,x in c.items(): print('  ',k,dict(x))
    for k,x in v.items(): print('   var',k,dict(x))
