# asr3.py <k> <n> <scene...|@list> - Whisper large-v3 word times, then a second search of every gap (no voice filter, the script's
# still-missing lines as the hint). Writes words3\<scene>.json: [word, start, end, pass, prob]. Waits while the game runs.
import sys, os, re, json, time, difflib, collections
sys.path.insert(0, r'C:\VIctory\research\voice\cutscene-army\census\pipeline')
import common; from common import np, sf, to16k, free_mb, game_running, below_normal
from faster_whisper import WhisperModel
below_normal(); D = r'C:\VIctory\research\voice\cutspeaker'; os.makedirs(D + r'\words3', exist_ok=True)
src = open(D + r'\align_all.py', encoding='utf-8').read(); exec(src[src.index('CON ='):src.index('T = collections')])
K, N = int(sys.argv[1]), int(sys.argv[2]); S = open(sys.argv[3][1:]).read().split() if sys.argv[3][0] == '@' else sys.argv[3:]
T = collections.defaultdict(list)
for l in open(r'D:\VIctory-dev\subs\en-all.tsv', encoding='utf-8'):
    c = l.rstrip('\n').split('\t')
    if len(c) > 3: T[c[0]].append(c[3])
TB = {}
for k in range(9):
    if os.path.exists(D + r'\align-%d.tsv' % k):
        for l in open(D + r'\align-%d.tsv' % k): c = l.split('\t'); TB[c[0]] = c[2].split('+')
wm = WhisperModel(r'E:\models\faster-whisper-large-v3', device='cuda', compute_type='float16')
for sc in S[K::N]:
    o = D + r'\words3\%s.json' % sc
    if os.path.exists(o): continue
    while game_running() or free_mb() < 8000: time.sleep(20)
    t0 = time.time(); x, sr = sf.read(r'D:\VIctory-dev\voice-cutscenes\%s\ch0.wav' % sc, dtype='float32'); x = to16k(x, sr); dur = len(x) / 16000
    segs, _ = wm.transcribe(x, language='en', beam_size=5, word_timestamps=True, vad_filter=True, vad_parameters=dict(threshold=.3, min_silence_duration_ms=400, speech_pad_ms=300), condition_on_previous_text=False)
    W = [[n, round(float(w.start), 2), round(float(w.end), 2), 1, round(float(w.probability), 2)] for s in segs for w in s.words for n in norm(w.word)]
    X = ' '.join(w[0] for w in W); miss = []
    for t in TB.get(sc, [])[:1]:
        for s in T[t]:
            for p in s.split('~m~'):
                n = norm(p)
                if n and ' '.join(n) not in X: miss.append(re.sub(r'~[^~]*~|\[[^\]]*\]', '', p).strip())
    miss = list(dict.fromkeys(m for m in miss if m)); hint = ' '.join(miss)[:700]; p = 0; add = []
    for w in W + [['', dur, 0]]:
        if w[1] - p > .45:
            a, b = max(0, p - .1), min(dur, w[1] + .1); y = x[int(a * 16000):int(b * 16000)]; n = len(y) // 800; e = (y[:n * 800].reshape(-1, 800) ** 2).mean(1)
            if (e > 1e-4).sum() >= 4:
                s2, _ = wm.transcribe(y, language='en', beam_size=5, word_timestamps=True, vad_filter=False, condition_on_previous_text=False, initial_prompt=hint or None)
                for s in s2:
                    if s.no_speech_prob > .85: continue
                    for q in s.words:
                        for m in norm(q.word): add.append([m, round(a + float(q.start), 2), round(min(b, a + float(q.end)), 2), 2, round(float(q.probability), 2)])
        p = max(p, w[2])
    json.dump(sorted(W + add, key=lambda w: w[1]), open(o, 'w')); print(sc, '%.0fs audio' % dur, 'words', len(W), '+', len(add), '%.0fs' % (time.time() - t0), flush=True)
print('done')
