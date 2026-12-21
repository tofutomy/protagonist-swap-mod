# Protagonist Swap Mod — Alpha 2.3

> **This branch (`vicki-no-tattoo-zh`) adds, on top of upstream Alpha 2.3:**
>
> - **PR #36 fixes** (by Infinitybad, still unmerged upstream): the game's wardrobe, barber and shop outfits are re-based onto the character's body instead of being dropped by the two-thirds body guard (safehouse wardrobe changes, story and pre-load outfits, mission overlays, shared-body characters such as Andrea), plus Andy's picker group.
> - **Two Vicki entries in the picker**, both under the main cast: **Vicki** (as the game has her, with her tattoos) and **Vicki (no tattoos)** (id `vicki_notat`): her two tattoo components (`9349b1d7`, `56c8472f`) are left out of her look and of the outfits the game composes for her, while the wardrobe, shops, barber and hair keep working.
> - **Menu language: English / 中文** — a **Language** row on the F5 main screen (`language = en|zh` in `protagonist-swap.ini`).
> - **Next model button**: each lead's card has a **Next model** row — click it (or press Enter / Right) to switch to the next model in the list, round to the first again after the last.
>
> The prebuilt DLLs in `for-CNF`, `for-Darner` and `for-VODKA` are built from this branch.

Play the game with **any story character in place of Lucia or Jason**: their own face, body, hair and outfits, with the protagonist's moves, phone, missions and cutscenes unchanged.

**New: their own body.** Set **Body** to the character's own in F5 and they play on their own skeleton, at their own height and build, while the game still treats them as Lucia or Jason: the voice, fighting, health, stamina and focus carry over.

It is **one file you drop in**. It works with the **official Darner**, with **CNF** (larp) and with **VODKA**, and has its own menu on **F5** (or a key of your choice).

![Lucia playing as Vicki in a story scene, with the alpha 2.3 F5 menu open](images/vicki-story-scene-with-menu-2.3.jpg)

**Works with:** the Xbox version of the game, **1.0.2.1** only. No game files are included; you need your own copy.

**CNF** is a separate project; get it and its source code at https://github.com/larpcity/larp

**VODKA** is a separate project too; get it at https://github.com/skuza-oss/vodka

## Who you can play as

**Everyone.** All 312 of the game's story characters are in the list, for Lucia and for Jason alike. Lucia and Jason are set separately, and either can stay as themselves.

The list is in groups:

- **Main cast**: the characters from earlier versions, and the tested ones.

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
- **Experimental**: men for Lucia, women for Jason. The character goes on the protagonist's own skeleton, so some look wrong; men on Lucia have stretched hands. Lucia as Jason and Jason as Lucia are experimental the same way.

Each character comes with their own outfits, from 9 for Mandy to 45 for Cal and Raul. Most of the 312 have not been tried yet; tell us who works and who doesn't.

## Screenshots

All taken in the game with the mod, in its own story scenes and gameplay. The first three show alpha 2.3 and its smaller menu; the others show earlier versions and their menus.

| | |
|---|---|
| ![Lucia as Vicki and Jason as Raul in a park, in gameplay](images/vicki-and-raul-park-gameplay.jpg) | ![Lucia as Vicki with Jason in a story scene, with the F5 menu open](images/vicki-and-jason-story-scene.jpg) |
| Vicki and Raul in the open world | Vicki and Jason in a story scene, with the alpha 2.3 menu |
| ![Lucia as Vicki with Jason, close up in a story scene](images/vicki-and-jason-close-up.jpg) | ![Vicki and Raul in a story scene, with an earlier F5 menu open](images/vicki-and-raul-story-scene.jpg) |
| Vicki and Jason, close up in a story scene | Vicki and Raul in a story scene, with an earlier menu |
| ![Raul in place of Jason, in gameplay](images/raul-gameplay.jpg) | ![Raul and Vicki in the open world, with the F5 menu open](images/raul-and-vicki-open-world.jpg) |
| Raul in place of Jason, in gameplay | Raul and Vicki in the open world, with the F5 menu |

## Install

Download `ProtagonistSwapMod-alpha2.3.zip` from the Releases page and **unzip the whole thing**.

**CNF (larp):** drag your CNF folder onto **`Install for CNF.cmd`**. (Or double-click it and paste the folder's path.)

**VODKA:** drag your VODKA folder (the one with `vodka.exe`) onto **`Install for VODKA.cmd`**. (Or double-click it and paste the folder's path.)

**Darner (official `darner.exe`):** double-click **`Install for Darner.cmd`**.

Windows may ask whether to run a file that came from the internet: choose Run. Each installer only copies the mod file to the right place and tells you where it put it. They are plain text; open them in Notepad to see what they do.

**Updating from an earlier alpha:** install the same way; the new file replaces the old one, and your settings and saves carry over.

<details>
<summary>Installing by hand</summary>

**CNF:** copy `for-CNF\winmm.dll` into CNF's `bin` folder, next to `larp.exe`.

**Darner:** open `%LOCALAPPDATA%\darner` (paste that into the Explorer address bar), make a folder named `mods` in it if there is none, and copy `for-Darner\protagonist-swap.dll` into `mods`. If you start Darner with your own `DARNER_HOME`, the `mods` folder goes in that folder instead.

**VODKA:** make a folder named `mods` next to `vodka.exe` if there is none, and copy `for-VODKA\protagonist-swap.dll` into it.

All the files are the same mod; for CNF it has to be named `winmm.dll`.
</details>

Do **not** use it together with The Vicki Mod (`vicki-mod.dll`, `vicky-swap.dll`, its `winmm.dll`, or the old `darner-vicky.exe` build), or together with Menyoo's "Wear Appearance Mode": they all change the protagonists' look in the same places.

## How to use it

1. **Start the game and load your save.**
2. **Press F5** (Xbox controller: RB + D-pad Right) and choose who **Lucia plays as** and who **Jason plays as**: Left/Right steps through the main cast, and **Enter** (or A) opens the list of everyone, with a search. They change at once.
3. **Save the game, then load that save once.** After a change of character, the game's wardrobe only works on the new character after one load. You don't need to restart the game. The character and their own outfits in F5 work at once; only the game's wardrobe, shops and body armour need this.
4. **Dress them.** There are two ways, and the one you used last is the one that counts:
   - **One of the character's own outfits:** change the **Outfit** row under the character in F5. That outfit is kept, through saves and restarts. The Wardrobe row switches itself to **Off**.
   - **The game's wardrobe:** set **Wardrobe** to **On** in F5, then use the in-game wardrobe and shops as usual. The character wears those clothes on their own body.
5. **To keep an outfit, save it as an outfit at the in-game wardrobe**, then save the game. A hat or glasses you only put on from the quick menu is dropped by the game itself when you quit; that is how the game works, with or without the mod.

Good to know:

- **Continue loads the autosave.** A manual save made just before quitting is not what Continue opens; pick it under Load Game.
- **The pictures on the character selection screen** follow a change of character at the next load.
- **Fullscreen on CNF:** press **Alt + Enter** in the game window. The menu shows over it.
- **Going back to Lucia or Jason:** set them to herself or himself in F5. They come back in their default look; clothes and haircuts picked as the other character do not carry over, so dress them at the in-game wardrobe.

## Their own body

By default the character goes on Lucia's or Jason's skeleton. Set **Body** to the character's own in F5, then **save and load**, and they play on their own skeleton instead: their own height and proportions (Vicki stands a little taller than Lucia), no stretched hands for men on Lucia.

The game still treats them as Lucia or Jason: the protagonist's voice, fighting, phone, missions, and health, stamina and focus with their levels from the workout app.

- **A change of body applies after a load.** Pick it in F5, save, load that save.
- **Outfits come from the F5 menu.** With their own body, the character wears their own outfits (the **Outfit** row). The game's wardrobe and shops sell clothes made for Lucia's and Jason's bodies, which don't fit another skeleton, so they are not used; with Body set to Lucia's or Jason's, the wardrobe works as before.

## Moves

The **Moves** row picks how the protagonist fights: their own moves, the other protagonist's (Jason fighting like Lucia, Lucia like Jason), or, with their own body, the character's own as the game gives them. It works with any body, also for Lucia and Jason as themselves, and the wardrobe keeps working. It applies after a load.

## Swap places

Without it, a scene with the character you play as shows them twice: you, and the game's own. Set **Swap places** to **On** in F5 and the game's own one is shown as Lucia (or Jason) instead. Play as Mandy, and Mandy's place in the story is taken by Lucia.

- It shows the next time the game brings that character in: load a save, or reach the next scene with them.
- The stand-in wears Lucia's or Jason's default outfit.
- Voices stay as they are.

## The F5 menu

Lucia and Jason each have a card. Up/Down choose a row, Left/Right change it, F5 (or your menu key) closes it. The line at the bottom says what the row you are on does, and the key hints follow what you used last, keyboard or controller. While the menu is open the game does not see those keys.

- **Lucia plays as** / **Jason plays as**: the character, or Herself / Himself. Both start as themselves. Left/Right steps through the main cast; **Enter** (or A) opens the list of everyone.
- **Outfit** (under a character): that character's own outfit, from 0. Picking one keeps it. Vicki has one more after her last, **Base skin**.
- **Wardrobe** (under a character): **On**, clothes from the game's wardrobe and shops go on the character; **Off**, the character stays in the outfit above. On is the default.
- **Body** (under a character): Lucia's or Jason's skeleton (the default), or the character's own. Applies after a load. Not shown when Lucia plays as Jason or Jason as Lucia.
- **Moves**: their own, the other protagonist's, or (with the character's own body) the character's. Applies after a load.
- **Swap places**: **On**, the character you play as is shown as Lucia or Jason wherever the game has them, so the two really trade places and nobody is doubled. Off is the default.
- **Mod**: On, or Off (Lucia and Jason as the game has them).
- **Menu key**: the key that opens and closes this menu, F5 by default. Press Enter on the row, then the new key (Escape keeps the old one). Any key works except the arrows, Enter, Escape, Shift, Ctrl, Alt and the Windows keys; the key you pick is hidden from the game while the menu is open, so pick one the game doesn't use (a letter like W still moves you as it opens the menu). It is kept in `protagonist-swap.ini` as `menu_key`, where you can also set it by hand. The controller's RB + D-pad Right stays as it is.

**The list of everyone:**

| | Keyboard and mouse | Xbox controller |
|---|---|---|
| Find someone | type a few letters (Backspace deletes) | |
| Move | Up/Down, or the mouse wheel | D-pad Up/Down |
| A page at a time | Left/Right or Page Up / Page Down | D-pad Left/Right |
| Next or previous group | | Y / X |
| Choose | Enter | A |
| Back without choosing | Esc | B |

The characters you picked last are at the top, under **Recent**. A character the game gives no outfits is marked "Can't be worn". While the list is open the game sees no keys at all, so you can type.

Your choices are kept in `protagonist-swap.ini` next to the mod file and apply again at the next start.

## Removing the mod

A save made as another character keeps that character's clothes as the protagonist's outfit. Before removing the mod: open the menu, set **Mod** to OFF, save the game, load that save once, play as Lucia and as Jason once each so both show as themselves, **save again**, quit. Then delete the mod file.

## Known issues

- **Most of the 312 characters have not been tried.** The main cast are the tested ones. Some of the others may look odd, and a character the game gives no outfits can't be worn.
- **Experimental characters** (men on Lucia, women on Jason) can look wrong on the protagonist's skeleton (men on Lucia have stretched hands); their own body avoids that. The groups are sorted by the characters' names, so a few may be in the wrong group or under "Others".
- **After changing character, the wardrobe needs one save and load** before it applies outfits to the new character (step 3 above). Without it, the wardrobe shows the outfit but does not put it on, and body armour does not show on the character.
- **Jason's side is newer and less tested than Lucia's.**
- Not every outfit of every character has been checked; some may look odd.
- On CNF and VODKA, a **PlayStation controller's** D-pad may still reach the game while the menu is open (they read those pads their own way). Xbox pads and the keyboard are fine.
- On Darner in **exclusive fullscreen** the menu may not show; windowed or borderless is fine.
- If you set Lucia or Jason back to themselves on an older version and they look wrong after updating: pick any character for them once in F5, then switch back.
- **Swap places** is new: seen working with Vicki and Mandy in place of Lucia. Jason's side works the same way but has not been played yet.
- **Their own body is new.** Played with Vicki and Mandy for Lucia and Cal, Mandy and Raul for Jason. Fights, phone calls and respawns have had less play than walking around; tell us what breaks.
- **With their own body, the game's wardrobe is not used** (see "Their own body"). Dress the character from the Outfit row in F5.
- **After switching between Lucia and Jason** with their own body on both, if a bar looks wrong, save and load once.
- **A change of Body or Moves applies after a load**, not at once.

## New in alpha 2.3

- **A smaller menu:** about two thirds of the width it was, with smaller names, tucked into the top-left corner so it covers less of the scene. A long help line now wraps onto a second line.

## New in alpha 2.2

- **VODKA support:** the mod now comes with an installer for VODKA (`Install for VODKA.cmd`); it loads from VODKA's `mods` folder.
- **Pick your own menu key:** a new **Menu key** row in the menu sets the key that opens it, if F5 is taken by something else. (Thanks to Helvetica for asking.)

## New in alpha 2.1

- **Their own body:** the character plays on their own skeleton, at their own height, while the game treats them as Lucia or Jason — voice, fighting, health, stamina and focus included. Set **Body** in F5.
- **Moves:** Jason can fight like Lucia and Lucia like Jason, with any body.
- **Fixed:** with their own body, a character flickering between outfits, and Jason showing invisible in an outfit from Jason's wardrobe.

## New in alpha 2.0

- **Every story character:** the list goes from 9 characters to all 312, for Lucia and for Jason alike. (Asked for by several people: Mia, Kat, Mattia and the rest are all in.)
- **A new F5 menu:** a card each for Lucia and Jason, a help line for the row you are on, and key hints for the keyboard or the controller, whichever you used last.
- **A character list with search:** type to find someone, or scroll through everyone with the arrows, Page Up / Page Down or the mouse wheel. The ones you picked last are at the top.
- **Lucia as Jason, Jason as Lucia.**
- **Men for Lucia and women for Jason**, marked Experimental.
- **Vicki's base skin** is back, as one more outfit after her last one.

## New in alpha 1.4

- **Fixed: Jason came back without a body** (only his clothes and hair showed) when you had played as another character, set him back to himself, and loaded a save. He now comes back whole.
- **Fixed: a crash on the loading screen on some CNF builds right after installing the mod**, before any character was chosen. The mod now leaves the game completely alone until you pick a character. (Thanks to Gungus for the log and for testing the fix.)

## New in alpha 1.3

- **Swap places:** a new switch in F5. The character you play as is shown as Lucia or Jason wherever the game has them, so scenes no longer show the same character twice. (Thanks to 5L4Y3R for asking.)

## New in alpha 1.2

- **Fixed: taking out the stash bag put the character back in their default clothes and hair**, and the bag's straps did not show. The outfit you chose at the wardrobe now stays on. The same fix covers other gear the game adds on top of an outfit, such as the parachute.
- **The outfit row in F5 is named after the character** you play as ("Raul's outfit" instead of "Jason's look").

## New in alpha 1.1

- **Fixed: characters loading invisible, or as floating clothes**, and the saved outfit coming back wrong after a load.
- **Fixed: a load that never finished** after using the wardrobe.
- **A look picked in F5 is now kept**, and the menu says what the Wardrobe setting does.
- **One-click installers** for CNF and Darner.

## Planned for the next update

**The wardrobe with their own body:** each character's own outfits in the in-game wardrobe, and their hairstyles at the barber.

## Reporting a problem

Send `protagonist-swap.log` (next to the mod file): it says whether the mod found the game, placed its hooks, and every time it dressed a character.

## The Vicky Mod

This mod grew out of [The Vicky Mod](https://github.com/Sweet-Victory/vicki-mod), which stays its own mod: Vicki only, with features made just for her.

## Licence, source and credits

The mod is GPL-3.0-or-later (see `LICENSE`). The complete source is in `source\`; build it with `cargo build --release` in that folder.

- The hook mechanism is ported from Darner (`callhook`, by TrustNo1 and Darner's contributors).
- Everything else is this mod's own code, carried over from The Vicky Mod.
