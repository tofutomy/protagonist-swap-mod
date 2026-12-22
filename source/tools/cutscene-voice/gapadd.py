import sys; sys.path.insert(0,r'C:\VIctory\research\voice\cutscene-army\census\pipeline')
import common; from common import np,sf,embed,to16k,below_normal
import re,json,collections,difflib,os
from sklearn.linear_model import LogisticRegression
below_normal(); src=open('align_all.py',encoding='utf-8').read(); exec(src[src.index('CON ='):src.index('T = collections')])
f=open('final4.py',encoding='utf-8').read(); exec(f[f.index('def ids'):f.index("rows=[]; nl")])
T=collections.defaultdict(list)
for l in open(r'D:\VIctory-dev\subs\en-all.tsv',encoding='utf-8'):
    c=l.rstrip('\n').split('\t')
    if len(c)>3 and c[0]!='entry':
        for p in c[3].split('~m~'):
            n=norm(p)
            if n: T[c[0]].append((n,re.sub(r'~[^~]*~','',p).strip()))
TB={}
for k in range(9):
    if os.path.exists('align-%d.tsv'%k):
        for l in open('align-%d.tsv'%k): c=l.split('\t'); TB[c[0]]=c[2].split('+')
idx=collections.defaultdict(list)
for i,r in enumerate(R): idx[r[0]].append(i)
E=[];Y=[]
for s,I in idx.items():
    e=np.load(r'scored4\%s.npy'%s); lab={(round(v[0],2),key(v[3])):v[2] for v in by[s]}
    for a,i in enumerate(I):
        if R[i][7]=='*': continue
        E.append(e[a]); Y.append(lab[(round(float(R[i][1]),2),key(R[i][8]))])
E=np.array(E);Y=np.array(Y); m=LogisticRegression(C=5,max_iter=4000,class_weight='balanced').fit(E*10,Y); P5,N5,_=common.probe()
out=[]; ncand=0
for s in idx:
    W=json.load(open(r'wordsS\%s.json'%s)); W=[w for w in W if w[2]-w[1]>=.04]; X=[w[0] for w in W]
    if not X: continue
    have=collections.Counter(key(v[3]) for v in by[s] if not v[5]); C=[]
    for t in TB.get(s,[])[:2]:
        for n,txt in T[t]:
            if len(' '.join(n))<5 or have[key(txt)]: continue
            for i in range(len(X)):
                for ln in range(max(1,len(n)-1),len(n)+2):
                    if i+ln>len(X) or W[i+ln-1][2]-W[i][1]>1+.6*len(n) or W[i+ln-1][2]-W[i][1]<.11*len(n): continue
                    r=difflib.SequenceMatcher(None,n,X[i:i+ln],autojunk=False).ratio()
                    if r>=(.8 if len(n)>2 else .99): C.append((r*len(n)**.5,W[i][1],W[i+ln-1][2],np.mean([w[4] for w in W[i:i+ln]]),txt))
    C.sort(reverse=True); keep=[]
    for c in C:
        if any(min(c[2],k[2])-max(c[1],k[1])>0 for k in keep) or any(not v[5] and min(c[2],v[1])-max(c[1],v[0])>.25*(c[2]-c[1]) for v in by[s]): continue
        keep.append(c)
    if not keep: continue
    x,sr=sf.read(r'D:\VIctory-dev\voice-cutscenes\%s\ch0.wav'%s,dtype='float32'); x=to16k(x,sr)
    for c in keep:
        y=x[int(c[1]*16000):int(c[2]*16000)]
        if len(y)<2400 or (y**2).mean()<1e-5: continue
        ncand+=1; e=embed(np.tile(y,16000//len(y)+1)[:16000] if len(y)<16000 else y)[None]; q=m.predict_proba(e*10)[0,1]; fm=P5.predict_proba(e)[0][2:].sum()
        out.append((s,round(float(c[1]),2),round(float(c[2]),2),round(float(q),2),round(float(fm),2),round(float(c[3]),2),c[4]))
json.dump(out,open('gapcand.json','w')); print('script lines found only in the gaps:',len(out))
hit=[o for o in out if o[3]>.5 or (o[4]>.55 and o[3]>.25)]; print('possible Lucia:',len(hit))
for o in hit: print(*o)

