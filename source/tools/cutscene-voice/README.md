# Cutscene voice tools (private)

How Lucia's cutscene lines were found and converted to Vicki's voice (2026-12-19/20). Scripts only: no game audio,
no subtitle text, no voice model or pack is kept here.

1. `textall.py`: reads the game's English subtitle tables (the line index is little-endian from +11).
2. `asr3.py`: Whisper large-v3 word times per cutscene, plus a second pass over the gaps.
3. `align_all.py` / `align4.py`: places every subtitle line on the audio (both recognisers as witnesses).
4. `score4.py`, `luc4.py`, `smooth.py`: who speaks each line (speaker embeddings, trained on cutscene lines).
5. `final4.py`: hand corrections + the cut windows; `gapadd.py`: lines found only in the gaps.
6. `stageA.py`: separate, convert (Vicki_v2 RVC), remix per channel; `CutSwap.cs`: same-size Opus packet swap;
   `merge_pack.py`: adds the ranges to the voice pack.
7. `../embed-voice.py`: carries the pack inside protagonist-swap.dll (the one-file build).
