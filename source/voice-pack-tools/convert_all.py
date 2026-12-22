"""Convert all of Lucia's lines to Vicki (personal use only). Resumable: skips outputs that exist.
usage: python convert_all.py <checkpoint.pth> <in_dir> <out_dir> <index_rate> [limit]"""
import os, sys, time
from pathlib import Path

APPLIO = Path(r"E:\Users\Dev\Documents\Codex\2026-10-16\do-x20\work\Applio")
ck, inp, out = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
index_rate = float(sys.argv[4]); limit = int(sys.argv[5]) if len(sys.argv) > 5 else 0
os.chdir(APPLIO); sys.path.insert(0, str(APPLIO))
os.environ.setdefault("APPLIO_CONFIG_DIR", str(APPLIO.parent / "applio_config"))
from core import run_infer_script

index = str(next(iter(sorted(ck.parent.glob("*.index")))))
out.mkdir(parents=True, exist_ok=True)
todo = [w for w in sorted(inp.glob("*.wav")) if not (out / w.name).exists()]
if limit: todo = todo[:limit]
print(f"{len(todo)} to convert", flush=True)
t0 = time.time(); fails = 0
for i, wav in enumerate(todo, 1):
    dst = out / wav.name
    try:
        run_infer_script(pitch=0, index_rate=index_rate, volume_envelope=1.0, protect=0.33,
                         f0_method="rmvpe", input_path=str(wav), output_path=str(dst), pth_path=str(ck),
                         index_path=index, split_audio=False, f0_autotune=False, f0_autotune_strength=1.0,
                         proposed_pitch=False, proposed_pitch_threshold=155.0, export_format="WAV",
                         embedder_model="contentvec")
    except Exception as e:
        fails += 1
        with open(out / "convert-errors.txt", "a", encoding="utf-8") as f: f.write(f"{wav.name}\t{e}\n")
    if i % 250 == 0 or i == len(todo):
        el = time.time() - t0
        print(f"{time.strftime('%H:%M:%S')} {i}/{len(todo)}  {i/el:.1f}/s  eta {(len(todo)-i)/(i/el)/60:.0f} min  fails {fails}", flush=True)
print("CONVERT COMPLETE", flush=True)
