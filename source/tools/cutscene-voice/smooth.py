import sys; sys.path.insert(0,r'E:\Users\Dev\Documents\Codex\2026-10-16\do-x20\work\voice-env\Lib\site-packages')
import numpy as np,re,collections,os
R=[l.rstrip('\n').split('\t') for l in open('q4.tsv',encoding='utf-8')]; by=collections.defaultdict(list)
for i,r in enumerate(R): by[r[0]].append(i)
t0=np.array([float(r[1]) for r in R]);t1=np.array([float(r[2]) for r in R]);q=np.array([float(r[4]) for r in R]);fem=np.array([float(r[5]) for r in R]);scr=np.array([r[6]!='*' for r in R]);txt=[r[7] for r in R];dur=t1-t0
lg=lambda p:np.log(np.clip(p,.003,.997)/(1-np.clip(p,.003,.997))); Z=lg(q)*np.clip(dur/1.2,.35,1.3); S=Z.copy()
for s,I in by.items():
    I=np.array(I); E=np.load(r'scored4\%s.npy'%s); assert len(E)==len(I),s
    E=E-E.mean(0)*.7; E/=np.linalg.norm(E,axis=1,keepdims=True); K=E@E.T; np.fill_diagonal(K,-1); w=np.clip(dur[I],.2,2.5)
    for a in range(len(I)):
        o=np.argsort(-K[a])[:6]; o=o[K[a][o]>.25]
        if len(o): ww=np.maximum(K[a][o],0)**2*w[o]; S[I[a]]=.55*Z[I[a]]+.45*(ww*np.clip(Z[I[o]],-5,5)).sum()/ww.sum()*1.3
    g=collections.defaultdict(list)                                  # repeated takes
    for a in I:
        if scr[a] and len(txt[a])>14: g[re.sub(r'[^a-z]','',txt[a].lower())].append(a)
    for v in g.values():
        if len(v)>1: S[v]=np.average(S[v],weights=np.clip(dur[v],.3,3))
    L=[a for a in I if scr[a]]; j=0                                   # unfinished sentences
    while j<len(L):
        k=j
        while k+1<len(L) and t0[L[k+1]]-t1[L[k]]<1.0 and re.search(r"(,|[a-z'])$",txt[L[k]].strip()) : k+=1
        if k>j: v=L[j:k+1]; S[v]=np.average(S[v],weights=np.clip(dur[v],.3,3))
        j=k+1
F=1/(1+np.exp(-S)); me=re.compile(r"(I'm|It's|is|name's) Lucia|Lucia Caminos|^Lucia's fine")
for i in range(len(R)):
    if scr[i] and re.search(r'\bLucia\b',txt[i]) and not me.search(txt[i]) and R[i][0]!='164af0000': F[i]=0
    if fem[i]<.12 and q[i]<.97: F[i]=min(F[i],.1)
solo=0; few=0; solo_s=[]; mixed=[]
for s_,I in by.items():
    L=[a for a in I if scr[a] and fem[a]>.5 and dur[a]>1.0]
    if len(L)<3: frac=None
    else: frac=sum(dur[a] for a in L if F[a]>.5)/sum(dur[a] for a in L)
    if frac is not None and frac>=.85 and len(L)>=4:                 # she is the only woman talking here
        solo_s.append(s_)
        for a in I:
            if scr[a] and fem[a]>.55 and F[a]<=.5 and not (re.search(r'\bLucia\b',txt[a]) and not me.search(txt[a])): F[a]=.7; solo+=1
    else:
        pk=[a for a in I if scr[a] and F[a]>.5]
        if pk: mixed.append(s_)
        if sum(dur[a] for a in pk)<2.5:
            for a in pk:
                if F[a]<.9: F[a]=.3; few+=1
print('only-woman scenes',len(solo_s),'lines added',solo,'| stray picks dropped',few,'| mixed scenes',len(mixed)); open('mixed.txt','w').write('\n'.join(mixed))
tr={l.split('|')[3].strip():'Lucia' in l.split('|')[2] for l in open('OPENING-SCENE-LINES.md',encoding='utf-8') if l.startswith('| ') and ':' in l.split('|')[1]}
I=[i for i in by['164af0000'] if txt[i] in tr]; y=np.array([tr[txt[i]] for i in I]); p=F[I]>.5
print('opening: Lucia %d/%d, wrong %d/%d'%((p&y).sum(),y.sum(),(p&~y).sum(),(~y).sum()),[txt[i] for i,a,b in zip(I,p,y) if a!=b])
n=[i for i in range(len(R)) if scr[i] and re.search(r'\bLucia\b',txt[i]) and not me.search(txt[i]) and fem[i]>.5]; print('other women saying Lucia, before the name rule: wrongly Lucia %d/%d (was %d)'%((S[n]>0).sum(),len(n),(q[n]>.5).sum()))
P=(F>.5)&scr; print('Lucia lines',P.sum(),'min %.1f'%(dur[P].sum()/60),'scenes',len({R[i][0] for i in np.where(P)[0]}),'unsure',((F>.2)&(F<.8)&scr).sum(),'changed vs raw',((F>.5)!=(q>.5))[scr].sum())
with open('f4.tsv','w',encoding='utf-8') as o:
    for i,r in enumerate(R): o.write('\t'.join(r[:4]+['%.3f'%q[i],'%.3f'%fem[i],'%.3f'%F[i],r[6],r[7]])+'\n')
