# stageA.py - Vicki's voice in Lucia's cutscene lines (PRIVATE, personal use only; nothing leaves this PC).
# Per scene with census Lucia segments (census\lucia-segments.tsv):
#   windows  : Lucia segments merged (gap < 0.25 s), padded 0.06 s, never past the middle to the next window
#   separate : BS-RoFormer ep317 fp16 on every dialogue channel (all but the narration channel), span +-4 s per cluster
#   convert  : Applio Vicki_v2 225e, index 0.3, rmvpe, pitch 0, protect 0.5 on the channel's own vocal stem window
#   remix    : ch' = ch*(1-env) + (ch - stem + Vicki*g)*env, g = stem voiced RMS / Vicki voiced RMS, 15 ms fades,
#              peak kept <= the original window's peak; a channel-window whose stem is < -30 dB of its mix is skipped
# Writes D:\VIctory-dev\cutvoice-work\<scene>\ : win.tsv, ch<c>_<a>.new.raw / .orig.raw (int16 48 kHz mono, samples
# [a, b) of the decoded channel), _done.txt. Resumable (skips scenes with _done.txt), sharded (worker k of n).
# Game files are never opened here (input = the decoded WAVs in D:\VIctory-dev\voice-cutscenes, read-only).
# Usage: python -E -s stageA.py <k> <n> [scene ...]
import sys, os, time, json, csv
K = int(sys.argv[1]); N = int(sys.argv[2]); ONLY = sys.argv[3:]
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(os.path.dirname(HERE), 'census', 'pipeline'))
from gate import free_mb, game_running, below_normal
below_normal()
VE = r'E:\Users\Dev\Documents\Codex\2026-10-16\do-x20\work\voice-env\Lib\site-packages'
SE = r'E:\Users\Dev\Documents\audio-analysis\venv\Lib\site-packages'
APPLIO = r'E:\Users\Dev\Documents\Codex\2026-10-16\do-x20\work\Applio'
sys.path[:0] = [APPLIO, VE, SE]
WAV = r'D:\VIctory-dev\voice-cutscenes'; OUT = os.environ.get('CUT_OUT', r'D:\VIctory-dev\cutvoice-work'); os.makedirs(OUT, exist_ok=True)
CENSUS = os.path.join(os.path.dirname(HERE), 'census')
SR = 48000; FADE = int(0.015 * SR); PAD = float(os.environ.get('CUT_PAD', '0.06')); MERGE_GAP = float(os.environ.get('CUT_GAP', '0.25')); CTX = 4.0
PROTECT = float(os.environ.get('CUT_PROTECT', '0.5'))

# ---------- work list ----------
segs = {}
for r in csv.DictReader(open(os.environ.get('CUT_SEGS', os.path.join(HERE, 'segments-all.tsv')), encoding='utf-8'), delimiter='\t'):
    segs.setdefault(r['scene'], []).append((float(r['start']), float(r['end'])))
scenes = sorted(segs, key=lambda s: -sum(b - a for a, b in segs[s]))   # longest first, interleaved across workers
if ONLY: scenes = [s for s in scenes if s in ONLY]
scenes = scenes[K::N]

def windows(sc):
    w = sorted(segs[sc]); m = []
    for a, b in w:
        if m and a - m[-1][1] < MERGE_GAP: m[-1][1] = max(m[-1][1], b)
        else: m.append([a, b])
    out = []
    for i, (a, b) in enumerate(m):
        lo = a - PAD if i == 0 else max(a - PAD, (m[i - 1][1] + a) / 2)
        hi = b + PAD if i == len(m) - 1 else min(b + PAD, (b + m[i + 1][0]) / 2)
        out.append((max(0.0, lo), hi, a, b))
    return out

import numpy as np, soundfile as sf, scipy.signal as ss, torch, yaml, inspect
# ---------- separator ----------
class YL(yaml.SafeLoader): pass
YL.add_constructor('tag:yaml.org,2002:python/tuple', lambda l, n: tuple(l.construct_sequence(n)))
cfg = yaml.load(open(r'E:\tmp\audio-separator-models\model_bs_roformer_ep_317_sdr_12.9755.yaml'), Loader=YL)
from audio_separator.separator.uvr_lib_v5.roformer.bs_roformer import BSRoformer
mdl = BSRoformer(**{k: v for k, v in cfg['model'].items() if k in set(inspect.signature(BSRoformer.__init__).parameters)})
sd = torch.load(r'E:\tmp\audio-separator-models\model_bs_roformer_ep_317_sdr_12.9755.ckpt', map_location='cpu', weights_only=False)
mdl.load_state_dict(sd.get('state_dict', sd), strict=False); mdl = mdl.cuda().eval().half(); del sd
CH = cfg['audio']['chunk_size']
def separate(x48):
    x = ss.resample_poly(x48, 147, 160).astype(np.float32); x2 = np.stack([x, x]); T = x2.shape[1]; step = CH // 2; pad = CH - step
    xp = np.pad(x2, ((0, 0), (pad, pad + CH))); acc = np.zeros_like(xp); ws = np.zeros(xp.shape[1], np.float32); win = np.hanning(CH).astype(np.float32) + 1e-3
    with torch.inference_mode():
        for s in range(0, xp.shape[1] - CH + 1, step):
            y = mdl(torch.from_numpy(xp[:, s:s + CH]).unsqueeze(0).cuda().half()).float().cpu().numpy()[0]
            if y.ndim == 3: y = y[0]
            acc[:, s:s + CH] += y * win; ws[s:s + CH] += win
    v = np.nan_to_num((acc / np.maximum(ws, 1e-6))[:, pad:pad + T]).mean(0)
    return np.pad(ss.resample_poly(v, 160, 147), (0, len(x48)))[:len(x48)].astype(np.float64)

# ---------- RVC (same settings as the 39,011 gameplay lines, protect for cutscenes) ----------
os.chdir(APPLIO); os.environ.setdefault('APPLIO_CONFIG_DIR', os.path.join(os.path.dirname(APPLIO), 'applio_config'))
import faiss
_orig = faiss.read_index; _cache = {}
faiss.read_index = lambda p, *x: _cache[p] if p in _cache else _cache.setdefault(p, _orig(p, *x))
from core import run_infer_script
import librosa
CK = os.path.join(APPLIO, 'logs', 'Vicki_v2', 'Vicki_v2_225e_48150s.pth'); INDEX = os.path.join(APPLIO, 'logs', 'Vicki_v2', 'Vicki_v2.index')
TMP = os.path.join(OUT, '_tmp%d' % K); os.makedirs(TMP, exist_ok=True)
def rvc(x):
    i = os.path.join(TMP, 'in.wav'); o = os.path.join(TMP, 'out.wav')
    sf.write(i, x.astype(np.float32), SR, subtype='FLOAT')
    run_infer_script(pitch=0, index_rate=0.3, volume_envelope=1.0, protect=PROTECT, f0_method='rmvpe', input_path=i, output_path=o,
                     pth_path=CK, index_path=INDEX, split_audio=False, f0_autotune=False, f0_autotune_strength=1.0, proposed_pitch=False,
                     proposed_pitch_threshold=155.0, export_format='WAV', embedder_model='contentvec')
    y, sr = sf.read(o, dtype='float32')
    if y.ndim > 1: y = y.mean(1)
    if sr != SR: y = librosa.resample(y, orig_sr=sr, target_sr=SR, res_type='soxr_hq')
    os.remove(o); return np.pad(y.astype(np.float64), (0, max(0, len(x) - len(y))))[:len(x)]

def act_rms(x):
    fr = x[:len(x) // 480 * 480].reshape(-1, 480); e = (fr ** 2).mean(1)
    if not len(e) or e.max() <= 0: return 0.0
    return float(np.sqrt(e[e > e.max() * 1e-3].mean()))
def lag_of(a, b, maxlag=2400):
    n = 1 << int(np.ceil(np.log2(len(a) + len(b))))
    c = np.fft.irfft(np.fft.rfft(b, n) * np.conj(np.fft.rfft(a, n)), n)
    c = np.concatenate([c[-maxlag:], c[:maxlag + 1]]); return int(np.argmax(c)) - maxlag
db = lambda x: 20 * np.log10(max(x, 1e-12))
fade = np.linspace(0, 1, FADE)

log = open(os.path.join(OUT, 'stageA-%d.log' % K), 'a', encoding='utf-8')
def P(s): print(s, flush=True); log.write(time.strftime('%H:%M:%S ') + s + '\n'); log.flush()
P('worker %d/%d: %d scenes, protect %.2f' % (K, N, len(scenes), PROTECT))
for sc in scenes:
    od = os.path.join(OUT, sc)
    if os.path.exists(os.path.join(od, '_done.txt')): continue
    while game_running() or free_mb() < 8000: time.sleep(20)
    t0 = time.time(); os.makedirs(od, exist_ok=True)
    meta = json.load(open(os.path.join(CENSUS, 'out', sc, '_done.json'), encoding='utf-8'))
    nch = int(meta['channels']); narr = meta.get('narration_ch') or 'ch%d' % (nch - 1)
    dch = [c for c in range(nch) if 'ch%d' % c != narr]
    W = windows(sc); rows = []; nconv = 0; aud = 0.0
    for c in dch:
        x16, sr = sf.read(os.path.join(WAV, sc, 'ch%d.wav' % c), dtype='int16'); x = x16.astype(np.float64) / 32768.0
        # clusters of windows -> separation spans
        spans = []
        for lo, hi, a, b in W:
            s0, s1 = max(0.0, lo - CTX), min(len(x) / SR, hi + CTX)
            if spans and s0 <= spans[-1][1]: spans[-1][1] = s1
            else: spans.append([s0, s1])
        for s0, s1 in spans:
            A, B = int(s0 * SR), int(s1 * SR); seg = x[A:B]; voc = separate(seg)
            for i, (lo, hi, a, b) in enumerate(W):
                if lo < s0 or hi > s1: continue
                p, q = int(lo * SR) - A, int(hi * SR) - A; q = min(q, len(seg))
                if q - p < 480: continue
                mix = seg[p:q]; stem = voc[p:q]; rs, rm = act_rms(stem), act_rms(mix)
                if rs == 0 or db(rs) - db(rm) < -30 or db(rs) < -60:
                    rows.append([c, i, A + p, A + q, 'skip', round(db(rs) - db(rm), 1), '', '']); continue
                V = rvc(stem); aud += (q - p) / SR; nconv += 1
                lg = lag_of(np.abs(stem), np.abs(V))   # logged only: RVC keeps timing (+-4 ms measured), a shift from noisy peaks did harm
                g = rs / max(act_rms(V), 1e-9); rest = mix - stem
                env = np.ones(q - p); f = min(FADE, (q - p) // 2); env[:f] = fade[:f] if f == FADE else np.linspace(0, 1, f); env[-f:] = env[:f][::-1]
                pk = np.abs(mix).max()
                for _ in range(8):
                    y = mix * (1 - env) + (rest + V * g) * env
                    if np.abs(y).max() <= max(pk, 1e-3) * 1.0001: break
                    g *= 0.9
                yi = np.clip(np.round(y * 32768.0), -32768, 32767).astype(np.int16)
                base = os.path.join(od, 'ch%d_%d' % (c, A + p))
                yi.tofile(base + '.new.raw'); x16[A + p:A + q].tofile(base + '.orig.raw')
                rows.append([c, i, A + p, A + q, 'ok', round(db(rs) - db(rm), 1), round(db(g), 2), lg])
    with open(os.path.join(od, 'win.tsv'), 'w', encoding='utf-8') as f:
        f.write('ch\twin\ta\tb\tstate\tstem_vs_mix_db\tgain_db\tlag\n')
        for r in rows: f.write('\t'.join(map(str, r)) + '\n')
    with open(os.path.join(od, 'win-times.tsv'), 'w', encoding='utf-8') as f:
        f.write('win\tlo\thi\tst\ten\n')
        for i, w in enumerate(W): f.write('%d\t%.3f\t%.3f\t%.2f\t%.2f\n' % ((i,) + tuple(w)))
    open(os.path.join(od, '_done.txt'), 'w').write('channels %s windows %d converted %d audio %.1f s wall %.1f s\n' % (dch, len(W), nconv, aud, time.time() - t0))
    P('%s ch %s windows %d conv %d audio %.1f s wall %.1f s free %d MB' % (sc, dch, len(W), nconv, aud, time.time() - t0, free_mb()))
P('WORKER %d DONE' % K)
