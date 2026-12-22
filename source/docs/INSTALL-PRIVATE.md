# Installing the private build (2.4, one file)

1. Download `protagonist-swap.dll` from the newest private release of this repository.
2. Close the game.
3. Copy it into `<your VODKA folder>\mods\`, replacing the old `protagonist-swap.dll`.
4. Start VODKA. Press F5: set **Lucia** to Vicki and **Vicki voice** to On (kept from before if your `protagonist-swap.ini` already says so).

Check (optional): `mods\vicki-voice.log` has a line `PACK ...protagonist-swap.dll (inside the DLL)` and `RANGES .../... original CRC ok`.

Remove: put your normal `protagonist-swap.dll` back. Nothing else was added or changed.

The old multi-file installer (install.ps1, for the 2.2 package with a separate vicki-voice.pack) is in the git history up to commit 338c1c9.
