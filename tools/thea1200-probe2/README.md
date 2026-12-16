# THEA1200 probe 2

**Withdrawn (2026-12-16):** it tests the floppy-change-plus-restart route, which the user rejected; do not send it. See `docs/research/thea1200-route-b.md` §1.6.

The device test of the first version of `docs/research/thea1200-route-b.md`: can an Amiga program in Workbench mode put an ADF into DF0: and start it, and what happens afterwards. It writes only text files into `ARL-Probe2` on the stick; the emulator's floppy change and the restart end with the Workbench session.

| In `arl-thea1200-probe2.zip` | What it is |
|---|---|
| `probe2` | AmigaDOS script, 10 commands (shown in full in the research document) |
| `ARL-Probe2/arl-test.adf` | Test floppy made by `build.py`: OFS, volume `ARL-Test`, only `S/Startup-Sequence` (shown in `build.py`) |
| `ARL-Probe2/arl-reboot` | 44 bytes made by `build.py`: `movea.l 4.w,a6` / `jmp -726(a6)` (exec `ColdReboot()`) |
| `ARL-Probe2/host-disk` | Unchanged from Host-Tools 2.10, with `GPL-3.0.txt` and `SOURCE.txt` |

## Steps

1. Unpack the ZIP to the top level of the stick that holds the THEA1200's Workbench (the stick then shows `probe2` and the folder `ARL-Probe2`).
2. Start Workbench mode, open the Shell (`System → System → Shell`) and type `execute DH2:probe2`.
3. The Amiga restarts by itself after a few seconds. Note what you see: the text "ARL test: the test disk has started from DF0:" (A), or Workbench (B; then look for a disk icon `ARL-Test`).
4. Hold HOME for two seconds and choose Start Workbench. Note again: the test text (A) or Workbench (B).
5. Switch off the THEA1200, take out the stick and send the three text files from `ARL-Probe2` (`info.txt`, `disk.txt`, `boot.txt` if there is one) and your two notes.

## Build

`python3 build.py --lha <lhasa or LHa for UNIX>` downloads Host-Tools 2.10 (SHA-256 checked) and writes `build/arl-thea1200-probe2.zip` and `build/Host-Tools-2.10-source.tar.gz`; publish both together. Host-Tools (© Dimitris Panokostas, https://github.com/BlitterStudio/host-tools) is GPL-3.0-or-later; the other files are part of ARL (EUPL-1.2).
