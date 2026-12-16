# THEA1200 probe

The test of `docs/research/thea1200-route.md` §6, packed so that only one line has to be typed. Read-only on the device; it writes only text files into `ARL-Probe` on the stick.

| In `arl-thea1200-probe.zip` | What it is |
|---|---|
| `probe` | AmigaDOS script: runs `host-config`, `host-run sh arl-probe.sh`, then `Type S:Startup-Sequence`; shows both return codes |
| `ARL-Probe/arl-probe.sh` | The Linux script of §6, byte for byte; writes `arl-probe.txt` next to itself |
| `ARL-Probe/host-config`, `ARL-Probe/host-run` | Unchanged programs from Host-Tools 2.10 |
| `ARL-Probe/GPL-3.0.txt`, `ARL-Probe/SOURCE.txt` | Their licence and where their source code is |

## Steps

1. Unpack the ZIP to the top level of the USB stick that holds the THEA1200's Workbench (the stick then shows `probe` and the folder `ARL-Probe`).
2. Put the stick into the THEA1200 and start Workbench mode.
3. Open the Shell (`System → System → Shell`) and type `execute DH2:probe`.
4. Wait for "Done. Switch off the THEA1200, then take out the stick." and note the two `RC=` lines above it.
5. Switch off the THEA1200, then take out the stick.
6. On a PC, send the text files from `ARL-Probe` (`arl-config.txt`, `arl-run.txt`, `arl-wb.txt`, `arl-probe.txt`) and the two `RC=` lines.

## Reading the result

| `arl-run.txt` | `host-run RC=` | Meaning |
|---|---|---|
| `UAEResource not found!` | 2 | No `uae.resource`: no Host-Tools at all |
| `native path translation failed: DH2:ARL-Probe/arl-probe.sh` | 10 | `DH2:` is not host-visible; next try: the files on a second stick (`DH3:`) |
| `Failed to run on host: sh` | 10 | Host execution refused (Native Code off or removed, as on THEA500) → route closed |
| `Command not found on host` | 10 | Pipe sessions work but there is no `sh` |
| nothing | 0 | Started. Proof is `arl-probe.txt`; without it the result is negative |

`arl-config.txt` shows whether `host-config` works and the value of `native_code`. `arl-wb.txt` shows whether RGL's Workbench runs `S:User-Startup`.

## Build and publish

`python3 build.py --lha <lhasa or LHa for UNIX>` downloads Host-Tools 2.10 (SHA-256 checked) and writes `build/arl-thea1200-probe.zip` and `build/Host-Tools-2.10-source.tar.gz`; both are assets of the release `thea1200-probe-1` (`gh release upload thea1200-probe-1 build/*.zip build/*.tar.gz --clobber`). Host-Tools (© Dimitris Panokostas, https://github.com/BlitterStudio/host-tools) is GPL-3.0-or-later; the other files are part of ARL (EUPL-1.2).
