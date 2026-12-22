# luc4.py - final "is it Lucia" score per line. Truth = the opening scene list the user checked. Self-trained on
# cutscene lines, 5 scene folds x 3 regularisations; men = hard negatives. Writes q4.tsv.
import sys; sys.path.insert(0,r'E:\Users\Dev\Documents\Codex\2026-10-16\do-x20\work\voice-env\Lib\site-packages')
import numpy as np,glob,os,re
from sklearn.linear_model import LogisticRegression
M=[];E=[]
for f in sorted(glob.glob(r'scored4\*.tsv')):
    s=os.path.basename(f)[:-4]; e=np.load(f[:-4]+'.npy'); L=[l.rstrip('\n').split('\t') for l in open(f,encoding='utf-8')][1:]
    for l,v in zip(L,e): M.append([s,float(l[0]),float(l[1]),float(l[2]),[float(x) for x in l[3:8]],l[8],l[10]]); E.append(v)
E=np.array(E); P=np.array([m[4] for m in M]); sc=np.array([m[0] for m in M]); dur=np.array([m[2]-m[1] for m in M]); fem=P[:,2:].sum(1)
ok=[l.split('|') for l in open('OPENING-SCENE-LINES.md',encoding='utf-8') if l.startswith('| ') and ':' in l.split('|')[1]]
truth={r[3].strip():('Lucia' in r[2]) for r in ok}; idx=[i for i in range(len(M)) if sc[i]=='164af0000' and M[i][6] in truth]
y=np.array([truth[M[i][6]] for i in idx]); idx=np.array(idx); anch=np.zeros(len(M),bool); anch[idx[y]]=True; nope=np.zeros(len(M),bool); nope[idx[~y]]=True
F=fem>.5; mu=E[F].mean(0); X=E-mu; X/=np.linalg.norm(X,axis=1,keepdims=True); c=X[anch].mean(0); c/=np.linalg.norm(c); s=X@c
pos=anch|(F&(s>.45)&(dur>1)&(P[:,2]>.4)); neg=nope|(F&(s<0)&(P[:,2]<.15)&(dur>1)); men=(fem<.15)&(dur>.8)
us=np.unique(sc); fo=np.array([np.searchsorted(us,x)%5 for x in sc]); rng=np.random.default_rng(1); q=np.zeros(len(E))
for it in range(6):
    men_s=men&(rng.random(len(E))<.25); Q=[]
    for C in ((3,) if it<5 else (.5,3,20)):
        r=np.zeros(len(E))
        for k in range(5):
            t=(fo!=k)&(pos|neg|men_s); m=LogisticRegression(C=C,max_iter=3000,class_weight='balanced').fit(E[t]*10,pos[t]); r[fo==k]=m.predict_proba(E[fo==k]*10)[:,1]
        Q.append(r)
    q=np.mean(Q,0); pos=anch|((q>.9)&(dur>1)&(fem>.4)); neg=nope|(F&(q<.1)&(dur>1)&~anch)
print('lines',len(M),'opening scene, judged by models that never saw it: Lucia found %d/%d, others wrongly taken %d/%d'%((q[idx[y]]>.5).sum(),y.sum(),(q[idx[~y]]>.5).sum(),(~y).sum()))
print('  missed:',[M[i][6] for i in idx[y] if q[i]<=.5],' wrong:',[M[i][6] for i in idx[~y] if q[i]>.5])
L=q>.5; scr=np.array([m[5]!='*' for m in M]); print('Lucia lines',(L&scr).sum(),'min %.1f'%(dur[L&scr].sum()/60),'scenes',len(set(sc[L&scr])),'| leftover pieces',(L&~scr).sum(),'| unsure .15-.85',((q>.15)&(q<.85)&scr).sum())
print('score hist',np.histogram(q[scr],10,(0,1))[0].tolist())
with open('q4.tsv','w',encoding='utf-8') as o:
    for m,a,b in zip(M,q,fem): o.write('%s\t%.2f\t%.2f\t%.2f\t%.3f\t%.3f\t%s\t%s\n'%(m[0],m[1],m[2],m[3],a,b,m[5],m[6]))
