# THEA1200: first run of ARL

ARL runs on the THEA1200 as an Amiga program. It starts from the USB stick, with the Workbench, and shows its cover grid instead of the Workbench desktop. All of ARL is on the stick; nothing is installed on the THEA1200 itself.

## 1. On the PC

You need:

- ARL on a Linux PC or a Raspberry Pi, from a current package. (ARL on Windows and Mac can't see USB sticks yet.)
- The stick that holds the THEA1200's Workbench: the one you used for the probe. Another stick (exFAT or FAT32) works too: put it into the THEA1200 on its own and choose Options › Switch to Workbench mode once. The THEA1200 then puts its Workbench on it.
- WHDLoad games (`.lha` files or folders) in ARL, and your Kickstart ROMs. Floppy games are listed too, but can't start yet.
- The PC online once, so that ARL can fetch WHDLoad.

Steps:

1. Start ARL and plug in the stick. If ARL says "… is left untouched", choose "Look for games on …".
2. Open the Menu (the three dots at the top right, or F10). Choose Prepare stick for THEA1200…, then the stick, then ARL on the THEA1200.
3. Read the summary. If it says "This ARL has no THEA1200 program" or "ARL has not fetched WHDLoad yet", stop here and report it. Otherwise choose Start.
4. Wait for "… is ready for the THEA1200". Eject the stick.

ARL adds the folders `ARL` (the program, the game list, pictures, WHDLoad, your Kickstarts) and `Games` (one folder per game). If the stick holds the THEA1200's Workbench (`thea1200_system.vhd`), ARL also adds three lines to `S:User-Startup` on it that start ARL with the Workbench, the same lines as `execute DH2:ARL/install`. It keeps the file as it was in `S:User-Startup.pre-arl`, and the whole System disk as it was in `ARL/thea1200_system.vhd.pre-arl` on the stick.

## 2. On the THEA1200, once

1. Put the stick into the USB socket nearest the HDMI socket. Switch on.
2. In the THEA1200's menu choose Options › Device options › Boot mode › Workbench.
3. Switch off and on. If ARL's summary on the PC named only the Boot mode step, ARL starts now and you are done here.
4. Otherwise (the stick had no Workbench yet, or ARL could not change it) the Workbench appears. Open the Shell (double-click System, then System, then Shell), type `execute DH2:ARL/install` and press Return. (`DH2:` is the stick.) It answers "Done. ARL starts whenever the Workbench starts." Wait a few seconds, then switch off and on. Instead of typing you can try the icon: open USB Fixed, choose Window › Show › All Files, open the ARL drawer and double-click install; please report whether that works.

## 3. What to look at

Note anything that is not as described.

1. **Start.** ARL's grid appears by itself, instead of the Workbench desktop. Good: tabs at the top, covers fill in within a second or two.
2. **Moving.** Use the cursor keys. Good: the frame moves at once, and the title above the grid changes.
3. **Tabs and Back.** Press Tab, then Left or Right, then Return. Open a category with Return; leave it with Esc. Good: another list each time, and Esc brings you back to where you were.
4. **Details.** Press Return on a game. Good: cover, title, text, a Play button and "Back to ARL: F10".
5. **Play.** Choose Play on a game that has it (not "Can't start on THEA1200"). Good: a short screen with the cover, then the game, with picture and sound.
6. **Back with F10.** In the game, press F10 (or the key the page named). Good: back on the game's page within about a second, with no restart.
7. **Gamepad and mouse.** Try THEGAMEPAD in ARL: the D-pad, then each button. Write down what each button does, or that it does nothing. Then the mouse. Good: pointing at a cover selects it, left click opens, right click goes back.
8. **Quit.** Press F10, choose Quit to Workbench, then Quit to Workbench again. Good: the Workbench desktop appears. This also writes the times into the log.

## 4. What to send back

- The files `ARL/state/log.txt` and `ARL/state/log-previous.txt` from the stick. ARL keeps the logs of its last two starts: `log.txt` of the last one, `log-previous.txt` of the one before, so the run you checked is still there if you switched the THEA1200 off and on once more. They hold ARL's version, the Kickstart, free memory, screen mode, gamepad type, the titles of the games you started, and the measured times.
- Your notes on the 8 checks.
- A photo of the screen wherever something looks wrong.
- If you know them: the Workbench settings you use (model, memory, JIT on or off).

## 5. How to undo it

- Quit ARL to the Workbench (F10 › Quit to Workbench), open the Shell and type `execute DH2:ARL/uninstall`. From the next start the Workbench is as before.
- Or take the stick out: then nothing of ARL is on the THEA1200. Only Boot mode stays at Workbench; set it back to Carousel for the THEA1200's usual menu.
- If ARL ever stops the THEA1200 from starting: on the PC, delete the file `ARL/start` on the stick.
