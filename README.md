# Protagonist Swap Mod — 2.5 (Chinese menu / Vicki no-tattoo branch)

> **This branch (`vicki-no-tattoo-zh`) adds, on top of upstream 2.5:**
>
> - **Two Vicki entries in the picker**, both under the main cast: **Vicki** (as the game has her, with her tattoos) and **Vicki (no tattoos)** (id `vicki_notat`): her two tattoo components (`9349b1d7`, `56c8472f`) are left out of her look and of the outfits the game composes for her, while the wardrobe, shops, barber and hair keep working.
> - **Next model button**: each lead's card has a **Next model** row — click it (or press Enter / Right) to switch to the next model in the list, round to the first again after the last.
> - **Menu language: English / 中文** — a **Language** row on the F5 main screen (`language = en|zh` in `protagonist-swap.ini`).
> - The wardrobe/outfit fixes that were on this branch earlier (PR #36) are dropped: upstream 2.5's own instant wardrobe and per-character profiles replace them.



Play the game with **any story character in place of Lucia or Jason**: their own face, body, hair and outfits, with the protagonist's moves, phone, missions and cutscenes unchanged.

This private edition adds three things to the public alpha 2.4:

- **Vicki's voice.** While Lucia plays as Vicki, Lucia's lines are spoken in Vicki's voice, in gameplay and in the cutscenes (211 scenes).
- **The instant wardrobe.** After a switch in F5, the game's wardrobe, clothes shops and body armour work on the new character right away. No save and load needed.
- **Outfits per character.** Each character keeps the outfit they wore. Switch to someone else and back, and they come back dressed as you left them.

It is **one file you drop in**. It works with **VODKA** and **Larp More Better**, and has its own menu on **F5** (or a key of your choice).

**Works with:** the Xbox version of the game, **1.0.2.1** only. No game files are included; you need your own copy.

**VODKA** is a separate project; get it at https://github.com/skuza-oss/vodka

**Larp More Better** is a separate project too; get it at https://github.com/larp-more-better/larp-more-better

## Who you can play as

**Everyone.** All 312 of the game's story characters are in the list, for Lucia and for Jason alike. Lucia and Jason are set separately, and either can stay as themselves.

The list is in groups:

- **Main cast**: the tested characters.

  | In place of Lucia | In place of Jason |
  |---|---|
  | Vicki | Cal |
  | Mandy | Boobie Ike |
  | Bae-Luxe | Dre'Quan |
  | Roxy | Raul |
  | | Brian Heder |

  The other protagonist is at the end of this group (Jason for Lucia, Lucia for Jason), marked Experimental.

- **Women** (for Lucia) or **Men** (for Jason): everyone else of the protagonist's own kind.
- **Others**: characters whose name does not say which they are.
- **Experimental**: men for Lucia, women for Jason. The character goes on the protagonist's own skeleton, so some look wrong; men on Lucia have stretched hands.

## Install

Download **`protagonist-swap.dll`** from this repository's **Releases** page (about 800 MB: the voice is inside it). Close the game, then put it in the runtime's `mods` folder, replacing the old one:

| Runtime | Goes into |
|---|---|
| **VODKA** | `mods\` next to `vodka.exe` |
| **Larp More Better** | `mods\` in the main folder (the one with `bin\`), or `bin\mods\` |

Or put the DLL next to **`Install for VODKA.cmd`** / **`Install for Larp More Better.cmd`** and drag your runtime's folder onto the installer. It copies the file to the right place and keeps your old one as `protagonist-swap.dll.before-private`.

**For outfits per character**, open `protagonist-swap.ini` (next to the mod file, made at the first start) and set:

```
wardrobe_profiles = on
```

The mod writes `capture` there by default, which only remembers outfits and never gives them back.

**Remove:** put your normal `protagonist-swap.dll` back. The game files are never changed.

Do **not** use it together with The Vicki Mod, the public Protagonist Swap DLL, or Menyoo's "Wear Appearance Mode": they all change the protagonists' look in the same places.

## How to use it

1. **Start the game and load your save.**
2. **Press F5** (Xbox controller: RB + D-pad Right) and choose who **Lucia plays as** and who **Jason plays as**: Left/Right steps through the main cast, and **Enter** (or A) opens the pictures of everyone, with a search. They change at once.
3. **Dress them.** Use the game's wardrobe, clothes shops and barber as usual, right after the switch. Or pick one of the character's own outfits on the **Outfit** row in F5.
4. **Switch freely.** With `wardrobe_profiles = on`, every character keeps what they wore. The outfits are kept in the `protagonist-swap-wardrobe` folder next to the mod file.
5. **Vicki's voice:** set Lucia to **Vicki** and **Vicki voice** to **On** in Lucia's card.

Good to know:

- **Continue loads the autosave.** A manual save made just before quitting is not what Continue opens; pick it under Load Game.
- **The pictures on the character switch screen (RB)** update by themselves a few seconds after a switch.
- **Going back to Lucia or Jason:** set them to herself or himself in F5.

## Their own body

Set **Body** to the character's own in F5, then **save and load**, and they play on their own skeleton: their own height and proportions. The game still treats them as Lucia or Jason. With their own body, dress them from the **Outfit** row in F5; the game's wardrobe is not used.

## Moves

The **Moves** row picks how the protagonist fights: their own moves, the other protagonist's, or, with their own body, the character's own. It applies after a load.

## Swap places

Set **Swap places** to **On** in F5 and the game's own copy of the character you play as is shown as Lucia (or Jason) instead, so nobody is doubled in scenes.

## The F5 menu

Lucia and Jason each have a card. Up/Down choose a row, Left/Right change it, F5 (or your menu key) closes it.

- **Lucia plays as** / **Jason plays as**: the character, or Herself / Himself. **Enter** (or A) opens the grid of everyone, with the game's own portraits for the main characters and initials for the rest.
- **Outfit**: that character's own outfit, from 0. Vicki has one more after her last, **Base skin**.
- **Wardrobe**: **On**, clothes from the game's wardrobe and shops go on the character; **Off**, the character stays in the outfit above.
- **Vicki voice** (Lucia's card, when she plays as Vicki): On or Off.
- **Body**, **Moves**, **Swap places**, **Mod**, **Menu key**: as in the public version.

Your choices are kept in `protagonist-swap.ini` next to the mod file.

## Known issues

- **Larp More Better has not been tested yet.** VODKA 0.7.7 has.
- **Outfits per character are kept within one play session.** After a save and reload they are not given back yet; the characters start from what the save holds.
- **The saved-outfit list at the wardrobe** is still shared between characters; only what each one wears is kept per character.
- **Right after a switch,** the game sometimes puts the previous character's clothes back for a moment; the mod puts the right ones back on within a second or two.
- **Lucia's grunts and breaths** are not in Vicki's voice yet.
- **Most of the 312 characters have not been tried.**

## New in this edition

- **Instant wardrobe:** the wardrobe, shops and body armour work right after a switch, with no save and load.
- **Outfits per character,** with a guard that puts the right clothes back if the game swaps them right after a switch.
- **Larp More Better support:** an installer for it; the mod loads from its `mods` folder.
- **Vicki's voice** in gameplay and in 211 cutscenes, built into the DLL.
- Everything in the public **alpha 2.4**: the picture-grid character menu.

## Reporting a problem

Look at `protagonist-swap.log` (next to the mod file): it says whether the mod found the game, placed its hooks, and every switch and dress. Lines starting with `instant:`, `profile:` and `guard:` are the new wardrobe.

## Licence, source and credits

The code is GPL-3.0-or-later (see `LICENSE`). The complete source is in `source\`. That covers the code only; it gives no rights to any game audio or voices.

- The hook mechanism is ported from Darner (`callhook`, by TrustNo1 and Darner's contributors).
- Everything else is this mod's own code.
