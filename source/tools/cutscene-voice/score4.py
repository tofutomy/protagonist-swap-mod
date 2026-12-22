# score_all.py <k> <n> - whole-line voice scores (CPU). In: lines\<scene>.tsv. Out: scored\<scene>.tsv + .npy (resumable)
import sys, os, re
K, N = int(sys.argv[1]), int(sys.argv[2]); D = r'C:\VIctory\research\voice\cutspeaker'
sys.path.insert(0, r'C:\VIctory\research\voice\cutscene-army\census\pipeline')
import common; from common import np, sf, embed, to16k, below_normal, free_mb
below_normal(); m, NAMES, CENT = common.probe(); os.makedirs(D + r'\scored4', exist_ok=True)
S = open(D + r'\todo.txt').read().split()[K::N]
for sc in S:
    o = D + r'\scored4\%s.tsv' % sc
    if os.path.exists(o) or not os.path.exists(D + r'\lines4\%s.tsv' % sc): continue
    if free_mb() < 8000: print('low RAM, stop'); break
    L = [l.rstrip('\n').split('\t') for l in open(D + r'\lines4\%s.tsv' % sc, encoding='utf-8')]
    keep = [[float(l[0]), float(l[1]), float(l[2]), l[4], l[5], l[6]] for l in L]
    keep.sort(); x, sr = sf.read(r'D:\VIctory-dev\voice-cutscenes\%s\ch0.wav' % sc, dtype='float32'); x = to16k(x, sr); E = []; R = []
    for r in keep:
        y = x[int(max(0, r[0] - .05) * 16000):int((r[1] + .05) * 16000)]
        if len(y) < 1600 or abs(y).max() < 1e-3: continue
        e = embed(np.tile(y, 16000 // len(y) + 1)[:16000] if len(y) < 16000 else y[:160000]); p = m.predict_proba(e[None])[0]
        E.append(e); R.append('\t'.join(['%.2f' % r[0], '%.2f' % r[1], '%.2f' % r[2]] + ['%.3f' % q for q in p] + [r[3], r[4], r[5]]))
    np.save(o[:-4] + '.npy', np.array(E)); open(o + '.t', 'w', encoding='utf-8').write('\n'.join(['start\tend\tmatch\t' + '\t'.join(NAMES) + '\tkey\tpart\ttext'] + R) + '\n'); os.replace(o + '.t', o)
print('worker', K, 'done')
