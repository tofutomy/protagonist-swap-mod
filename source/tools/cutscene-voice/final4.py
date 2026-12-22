# final4.py - review corrections (read by hand in context, 2026-12-20) + cut windows for every scene except the opening one.
import sys; sys.path.insert(0,r'E:\Users\Dev\Documents\Codex\2026-10-16\do-x20\work\voice-env\Lib\site-packages')
import numpy as np, soundfile as sf, re, collections, ctypes
ctypes.windll.kernel32.SetPriorityClass(ctypes.c_void_p(-1),0x4000)
def ids(s):
    o=set()
    for p in s.split():
        a,_,b=p.partition('-'); o|=set(range(int(a),int(b or a)+1))
    return o
OFF=ids('''1741 1742 1752 1753 1863 1866 1867 1874-1876 1886 1888 1889 1893 1977 1990-1992 2000 2177 2179 2180 2200 2202 2208 2211 2215 1415 1416 1419 1423-1425 1441-1445 1451
2983 3049 3014 3069 3408 3410 3413 3429 3991 3992 3995 4001 4004 4005 3949 3950 3952 3960 4197 4704 4705 4709-4711 4713 5948 6539 7148 7154 7855 7863 7865 6288
9175 9181 9187 9202 9241 9242 9289-9295 9325 9326 9374 9376 9386 9388 9422 8872 8873 8877 8878 8885 8901 8917 8926 8928 8923 8972 8973 9021 9029 9041 9043 9044 9050 9052 9054 9056 9063-9066 9070-9072 9085 9154 8799 8827 11843 11614
11908 11910 12339 12341-12343 12349 12369 12370 12389 12390 12395 12396 12702 12799 12802 12793 12735 12853 13096 13097 12998 13133 13135 13146 13148 13170 13435 13441 13445 13449 13452 13457 13460 13462 13467 13470
13498 13509 13520 13602 13606 13607 13608 13611 13622-13625''')
ON=ids('''116 121 152 285 848 849 851 853 854 857 861 864 871 1584 1590 3308 3337 3339 3341 3343 3362 3409 3561 3996 4006 4007 4010 4706 5577 5578 5584 5595 5596 5602 5603 5613 6061 6062 6740 7871 7881 7893 7907 8536 8560 8902
9198 9201 9243 9264 9269 9273 9281 9284 9434 11615 13383 13396 13397 13408''')
R=[l.rstrip('\n').split('\t') for l in open('f4.tsv',encoding='utf-8')]; key=lambda t:re.sub(r'[^a-z]','',t.lower())[:40]
off={(R[i][0],key(R[i][8])) for i in OFF}; on={(R[i][0],key(R[i][8])) for i in ON}; by=collections.defaultdict(list); ch=0
for i,r in enumerate(R):
    f=float(r[6]); L=f>.5 if r[7]!='*' else False; k=(r[0],key(r[8]))
    if r[7]!='*' and k in off and k not in on: ch+=L; L=False
    elif r[7]!='*' and k in on: ch+=not L; L=True
    by[r[0]].append([float(r[1]),float(r[2]),L,r[8],r[7]=='*' and f>.85 and float(r[5])>.5,r[7]=='*'])
rows=[]; nl=nx=0; tot=0; skipped=0
for s,v in by.items():
    if s=='164af0000': continue
    v.sort(key=lambda r:r[0])
    for r in v:                                           # unscripted bits right next to her lines in the same voice
        if r[4] and any(q[2] and not q[5] and -.2<max(q[0]-r[1],r[0]-q[1])<.8 for q in v): r[2]=True; nx+=1
    if not any(r[2] for r in v): continue
    x,sr=sf.read(r'D:\VIctory-dev\voice-cutscenes\%s\ch0.wav'%s,dtype='float32'); dur=len(x)/sr; h=sr//100; e=10*np.log10((x[:len(x)//h*h].reshape(-1,h)**2).mean(1)+1e-10)
    def trim(a,b):
        i,j=int(a*100),min(len(e),int(b*100)+1); z=e[i:j]
        if j-i<8: return a,b
        ok=np.where(z>max(z.max()-28,-58))[0]
        if not len(ok): return a,b
        return max(a,(i+ok[0]-5)/100),min(b,(i+ok[-1]+6)/100)
    def quiet(a,b):
        a=max(0,a);b=min(dur,b); i,j=int(a*100),int(b*100)
        return (a+b)/2 if j-i<2 else (i+int(np.argmin(e[i:j]))+.5)/100
    oth=[(r[0],r[1]) for r in v if not r[2] and r[1]-r[0]>.1]; run=[]
    for r in v:
        if not r[2]: continue
        nl+=not r[5]; a,b=trim(r[0],r[1])
        if run and a-run[-1][1]<.6 and not any(min(o[1],a)-max(o[0],run[-1][1])>.06 for o in oth): run[-1][1]=max(run[-1][1],b); run[-1][2]+=' '+r[3]
        else: run.append([a,b,r[3]])
    for k,(a,b,t) in enumerate(run):
        pe=max([o[1] for o in oth if o[1]<=a+.1]+([run[k-1][1]] if k else [])+[0]); ns=min([o[0] for o in oth if o[0]>=b-.1]+([run[k+1][0]] if k+1<len(run) else [])+[dur])
        A=quiet(max(a-.25,min(pe,a)-.04),a+.04); B=quiet(b-.04,min(b+.3,max(ns,b)+.04))
        if rows and rows[-1][0]==s and A<rows[-1][2]: A=rows[-1][2]+.001
        if B-A<.15: skipped+=1; continue
        rows.append([s,A,B,t]); tot+=B-A
with open('segs-final.tsv','w',encoding='utf-8') as o:
    o.write('scene\tstart\tend\ttext\n')
    for l in list(open('segs-open2.tsv',encoding='utf-8'))[1:]: o.write(l.rstrip('\n')+'\n')
    for r in rows: o.write('%s\t%.3f\t%.3f\t%s\n'%tuple(r))
print('corrections applied',ch,'| Lucia script lines',nl,'+ unscripted bits',nx,'+ opening scene 41 | sections',len(rows)+34,'| %.1f min'%(tot/60+1.3),'| scenes',len({r[0] for r in rows})+1,'| too short',skipped)
d=np.array([r[2]-r[1] for r in rows]); print('section length median %.1f max %.1f, >20 s: %d'%(np.median(d),d.max(),(d>20).sum()))
