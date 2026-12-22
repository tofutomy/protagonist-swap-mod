# align4.py <k> <n> - final line placement: big-recogniser words (gap finds deduped) + small-recogniser words as a second
# witness, against the scene's script. Leftover speech that matches no script line is kept as its own piece ("*").
# Writes lines4\<scene>.tsv: start end score source key part text
import sys, json, re, collections, difflib, os, ctypes
ctypes.windll.kernel32.SetPriorityClass(ctypes.c_void_p(-1), 0x4000)
K, N = int(sys.argv[1]), int(sys.argv[2]); D = r'C:\VIctory\research\voice\cutspeaker'; os.makedirs(D + r'\lines4', exist_ok=True)
src = open(D + r'\align_all.py', encoding='utf-8').read(); exec(src[src.index('CON ='):src.index('T = collections')])
T = collections.defaultdict(list); G = collections.defaultdict(set)
for l in open(r'D:\VIctory-dev\subs\en-all.tsv', encoding='utf-8'):
    c = l.rstrip('\n').split('\t')
    if c[0] == 'entry' or len(c) < 4: continue
    for pi, p in enumerate(c[3].split('~m~')):
        n = norm(p)
        if n: T[c[0]].append((c[2], pi, n, re.sub(r'~[^~]*~', '', p).strip()))
        for i in range(len(n) - 3): G[tuple(n[i:i + 4])].add(c[0])
def place(X, W, n):
    pos = collections.Counter(i - j for j, w in enumerate(n) for i in IDX[id(X)].get(w, ())); out = []
    for off, _ in pos.most_common(10):
        b = (0, 0, 0)
        for st in range(max(0, off - 1), off + 2):
            for ln in range(max(1, len(n) - 2), len(n) + 3):
                if st + ln > len(X): continue
                r = difflib.SequenceMatcher(None, n, X[st:st + ln], autojunk=False).ratio()
                if r > b[0]: b = (r, st, st + ln)
        if b[0] >= (.5 if len(n) > 5 else .6 if len(n) > 3 else .8) and W[b[2] - 1][2] - W[b[1]][1] < 1.5 + .75 * len(n): out.append((W[b[1]][1], W[b[2] - 1][2], b[0], b[1], b[2]))
    return out
S = open(D + r'\todo.txt').read().split()[K::N]; st = open(D + r'\align4-%d.tsv' % K, 'w')
for sc in S:
    R = json.load(open(D + r'\words3\%s.json' % sc)); A = [w for w in R if w[3] == 1]
    A += [w for w in R if w[3] == 2 and w[2] - w[1] >= .04 and w[4] > .15 and not any(min(w[2], a[2]) - max(w[1], a[1]) > .3 * (w[2] - w[1]) for a in A)]; A.sort(key=lambda w: w[1])
    B = []
    for l in open(r'C:\VIctory\research\voice\cutscene-army\census\out\%s\segs.jsonl' % sc, encoding='utf-8'):
        d = json.loads(re.sub(r'"emb": \[[^\]]*\]', '"emb": 0', l)); w = norm(d['text'])
        if d.get('ch', 'ch0') == 'ch0': B += [[x, d['st'] + (d['en'] - d['st']) * i / len(w), d['st'] + (d['en'] - d['st']) * (i + 1) / len(w)] for i, x in enumerate(w)]
    B.sort(key=lambda w: w[1]); XA = [w[0] for w in A]; XB = [w[0] for w in B]; IDX = {}
    for X in (XA, XB):
        IDX[id(X)] = collections.defaultdict(list)
        for i, x in enumerate(X): IDX[id(X)][x].append(i)
    c = collections.Counter(t for X in (XA, XB) for g in {tuple(X[i:i + 4]) for i in range(len(X) - 3)} for t in G.get(g, ()))
    top = c.most_common(4); tabs = [t for t, v in top if v >= max(3, top[0][1] * .2)] if top else []; C = []
    for t in tabs:
        for k, pi, n, txt in T[t]:
            for X, W, s in ((XA, A, 'big'), (XB, B, 'small')):
                for a, b, r, i, j in place(X, W, n): C.append((r * min(8, len(n)) ** .5 - (.1 if s == 'small' else 0), a, b, r, s, k, pi, txt))
    C.sort(reverse=True); keep = []
    for q in C:
        if q[2] - q[1] < .12: continue
        if all(min(q[2], z[2]) - max(q[1], z[1]) < .3 * min(q[2] - q[1], z[2] - z[1]) for z in keep): keep.append(q)
    cov = lambda w: any(min(w[2], z[2]) - max(w[1], z[1]) > .4 * (w[2] - w[1]) for z in keep); left = []; nm = sum(cov(w) for w in A)
    for w in A:
        if w[2] - w[1] < .04 or cov(w): left.append(None); continue
        if left and left[-1] and w[1] - left[-1][2] < .45: left[-1][2] = w[2]; left[-1][0].append(w[0])
        else: left.append([[w[0]], w[1], w[2]])
    ex = [(l[1], l[2], 0, 'big', '*', 0, ' '.join(l[0])) for l in left if l and l[2] - l[1] >= .15]
    rows = sorted([(q[1], q[2], q[3], q[4], q[5], q[6], q[7]) for q in keep] + ex)
    with open(D + r'\lines4\%s.tsv' % sc, 'w', encoding='utf-8') as g:
        for r in rows: g.write('%.2f\t%.2f\t%.2f\t%s\t%s\t%d\t%s\n' % r)
    st.write('%s\t%d\t%d\t%d\t%d\t%d\n' % (sc, len(A), nm, len(keep), sum(q[4] == 'small' for q in keep), len(ex)))
st.close()
