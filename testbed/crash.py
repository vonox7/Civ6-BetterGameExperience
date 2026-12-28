import json,sys
for f in sys.argv[1:]:
    t=open(f).read(); h,b=t.split('\n',1); j=json.loads(b)
    print('##',f.split('/')[-1],j['exception'].get('type'),j['exception'].get('subtype'),j.get('termination',{}).get('indicator'))
    im=j['usedImages']
    for th in j['threads']:
        if th.get('triggered'):
            print(' thread',th.get('name'))
            for fr in th['frames'][:14]:
                i=im[fr['imageIndex']]; print('  ',i.get('name'),hex(fr['imageOffset']),(fr.get('symbol')or'')[:60])
