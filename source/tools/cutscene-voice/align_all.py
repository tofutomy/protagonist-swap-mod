# align_all.py <k> <n> - subtitle alignment for every census scene (read-only inputs). Writes lines\<scene>.tsv and
# align-<k>.tsv (scene, words, table, shared 4-grams, share of 4-grams, lines placed, covered words).
import sys, json, re, collections, difflib, glob, os, ctypes, time
ctypes.windll.kernel32.SetPriorityClass(ctypes.c_void_p(-1), 0x4000)
K, N = int(sys.argv[1]), int(sys.argv[2]); D = r'C:\VIctory\research\voice\cutspeaker'; os.makedirs(D + r'\lines', exist_ok=True)
CON = {"gonna":"going to","wanna":"want to","gotta":"got to","outta":"out of","gimme":"give me","lemme":"let me","kinda":"kind of","whatre":"what are","whatcha":"what you","til":"until","em":"them","cause":"because","cuz":"because","ok":"okay","alright":"all right","aint":"aint","yall":"you all","dunno":"dont know","ya":"you"}
def norm(s):
    s = re.sub(r'\[[^\]]*\]', ' ', re.sub(r'~[^~]*~', ' ', s)).lower().replace('\u2019', "'"); s = re.sub(r"in'(?![a-z])", 'ing', s).replace("'", ''); r = []
    for w in re.findall(r'[a-z0-9]+', s): r += CON.get(w, w).split()
    return r
T = collections.defaultdict(list); G = collections.defaultdict(set)
for l in open(r'D:\VIctory-dev\subs\en-all.tsv', encoding='utf-8'):
    c = l.rstrip('\n').split('\t')
    if c[0] == 'entry' or len(c) < 4: continue
    for pi, p in enumerate(c[3].split('~m~')):
        n = norm(p)
        if n: T[c[0]].append((c[2], pi, n, re.sub(r'~[^~]*~', '', p).strip()))
        for i in range(len(n) - 3): G[tuple(n[i:i + 4])].add(c[0])
S = sorted(glob.glob(r'C:\VIctory\research\voice\cutscene-army\census\out\*\segs.jsonl'))[K::N]; o = open(D + r'\align-%d.tsv' % K, 'w'); t0 = time.time()
for f in S:
    sc = os.path.basename(os.path.dirname(f)); W = []
    for l in open(f, encoding='utf-8'):
        l = re.sub(r'"emb": \[[^\]]*\]', '"emb": 0', l); d = json.loads(l); w = norm(d['text'])
        for i, x in enumerate(w):
            if d.get('ch', 'ch0') == 'ch0': W.append((x, d['st'] + (d['en'] - d['st']) * i / len(w), d['st'] + (d['en'] - d['st']) * (i + 1) / len(w)))
    W.sort(key=lambda t: t[1]); X = [w[0] for w in W]; gr = {tuple(X[i:i + 4]) for i in range(len(X) - 3)}; c = collections.Counter()
    for g in gr:
        for t in G.get(g, ()): c[t] += 1
    if not c: o.write('%s\t%d\t-\t0\t0\t0\t0\n' % (sc, len(X))); continue
    tb, sh = c.most_common(1)[0]; pos = collections.defaultdict(list); cov = set(); res = []
    tabs = [t for t, v in c.most_common(3) if t == tb or v >= max(4, sh * .25)]
    for i, x in enumerate(X): pos[x].append(i)
    for t in tabs:
        for k, pi, n, txt in T[t]:
            b = (0, 0, 0); v = collections.Counter(i - j for j, w in enumerate(n) for i in pos.get(w, ()))
            for off, _ in v.most_common(6):
                for st in range(max(0, off - 1), off + 2):
                    for ln in range(max(1, len(n) - 2), len(n) + 3):
                        if st >= len(X): continue
                        r = difflib.SequenceMatcher(None, n, X[st:st + ln], autojunk=False).ratio()
                        if r > b[0]: b = (r, st, min(len(X), st + ln))
            if b[0] >= (0.5 if len(n) > 5 else 0.6 if len(n) > 3 else 0.8): res.append((W[b[1]][1], W[b[2] - 1][2], b[0], k, pi, txt)); cov |= set(range(b[1], b[2]))
    res.sort()
    with open(D + r'\lines\%s.tsv' % sc, 'w', encoding='utf-8') as g:
        for r in res: g.write('%.2f\t%.2f\t%.2f\t%s\t%d\t%s\n' % r)
    o.write('%s\t%d\t%s\t%d\t%.2f\t%d\t%d\n' % (sc, len(X), '+'.join(tabs), sh, sh / len(gr), len(res), len(cov))); o.flush()
print('worker', K, 'scenes', len(S), 'secs %.0f' % (time.time() - t0))
