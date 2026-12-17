# THEA1200: the next run of ARL

ARL runs on the THEA1200 as an Amiga program, from the USB stick, with the Workbench. The same stick also serves the THEA1200 Carousel. New since the last run: every game ends with F10, WHDLoad games start from their `.lha` files, floppy games start too, and ARL adds itself to the Workbench's start on its own.

## 1. On the PC

You need ARL from today's package on Linux or a Raspberry Pi, the stick from the last run, and your games in ARL (WHDLoad `.lha` files or folders, floppy games as `.adf` or `.m3u`). The PC should be online once, so that ARL can fetch WHDLoad and the WHDLoad installs for floppy games.

1. Plug in the stick.
2. Prepare it, either way:
   - In ARL's window: Menu (the three dots at the top right) › Prepare stick for THEA1200… › your stick. Leave "Prepare it for" at Both and "Floppy games for ARL" at AmigaDOS disks. Choose Start.
   - Or in a terminal, type `arl prepare-stick`, then the stick's number and Enter.
3. Wait for "… is ready for the THEA1200". It should say "ARL starts by itself when the THEA1200 starts in Workbench mode." If it lists a step left on the THEA1200 instead, do that step. Eject the stick.

## 2. On the THEA1200

1. Put the stick into the USB socket nearest the HDMI socket and switch on with Boot mode Workbench (Options › Device options › Boot mode). ARL's grid appears.
2. Start several games of each kind: WHDLoad games, and floppy games. A WHDLoad game first shows "Unpacking …" with a bar, then starts.
3. In each game press F10. It should be back on the game's page in ARL within about a second. In a floppy game with several disks, F9 puts in the next disk.
4. If a game does not come back: hold HOME on the side of the THEA1200 for 2 seconds, then choose to restart Workbench. ARL starts again. Note the game's name.
5. If you have time: Donkey Kong and Cybernetix again.
6. Try the mouse in ARL: pointing at a cover selects it, left click opens, right click goes back.
7. To finish: F10, Quit to Workbench, Quit to Workbench again. This writes the log.
8. Switch to Boot mode Carousel and switch off and on. The Carousel should list the same games and start them. Note if it also lists something called ARL.

If RGL's THEA1200-tools are installed on the Workbench, ARL switches the JIT off while a game runs. Without them nothing changes.

## 3. What to send back

- `ARL/state/log.txt` and `ARL/state/log-previous.txt` from the stick. They now hold WHDLoad's messages, the unpacking times and the timings of each step.
- Per game you tried: came back with F10, needed HOME, or did not start (and what the screen said).
- Anything that looked wrong, with a photo if you can.

## 4. How to undo it

In ARL: F10, Quit to Workbench. Open the Shell (System › System › Shell) and type `execute DH2:ARL/uninstall`. Or set Boot mode back to Carousel: then ARL does not start.
