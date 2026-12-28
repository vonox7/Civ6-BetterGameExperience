import sys,re,subprocess
f=sys.argv[1]
for a in sys.argv[2:]:
    addr,n=a.split(':'); addr=int(addr,16); n=int(n)
    r=subprocess.run(['grep','-n','-m1','^ *%x:'%addr,f],capture_output=True,text=True).stdout
    ln=int(r.split(':')[0])
    print('---',a); print(subprocess.run(['sed','-n','%d,%dp'%(max(1,ln-(n//4)),ln+n),f],capture_output=True,text=True).stdout.replace('_DllDestroyGameContext','D'))
