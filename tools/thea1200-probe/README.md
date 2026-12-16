# THEA1200 probe

A one-click test for the THEA1200: do Amiberry's Host-Tools (`host-config`, `host-run`) work on the device, and what is inside it? It answers the open questions of `docs/research/platforms.md` §1 and `docs/research/thea1200-route.md` §6 and §8. It changes nothing on the device.

## Steps

1. Download `arl-thea1200-probe.zip` from https://github.com/benb-creator/AmigaRocketLauncher/releases/tag/thea1200-probe-1.
2. On your PC, unpack it to the top level of the USB stick that holds the THEA1200's Workbench. The stick then shows a folder `ARL-Probe` and a file `ARL-Probe.info`.
3. Put the stick into the THEA1200 and start Workbench mode (Options → Switch to Workbench mode).
4. Open the stick's icon on the Workbench screen, open `ARL-Probe`, double-click `Probe`. A window shows the progress. Wait until the message "Done…" appears (up to 5 minutes) and choose OK.
5. Switch the THEA1200 off, then take the stick out.
6. Copy the `ARL-Probe` folder from the stick to your PC and send it to us (at least `result.txt`).

## Reading the result

`result.txt` has one part per open question, headed `==== [Q…]`. After each command it shows `RC=` (the return code).

| In `result.txt` under "host-run" | Meaning |
|---|---|
| `RC=0`, then "Yes: linux-done.txt exists." and the Linux part | **Positive**: native code runs on the THEA1200 |
| `Failed to run on host: sh`, `RC=10`, then "No: linux-started.txt is missing" | **Negative**: Native Code is off or removed (as on THEA500 Mini); the `host-run` route is closed |
| `UAEResource not found!`, `RC=2` (also under host-config) | **Negative**: no Host-Tools support at all |
| `native path translation failed` or `path not found`, `RC=10` | The stick is not visible to Linux as a folder |
| `Command not found on host: sh`, `RC=10` | Host commands run, but there is no `sh` |
| "It started but did not finish in time" | Positive; the Linux part is in `linux.txt` (possibly incomplete) |

No `result.txt` at all means the script did not start; then the description of what the screen showed is the result. `host-config` (needs only `uae.resource`) and the Amiga-side parts (Q9, Q13–Q16) are useful in every case.

## Questions it answers

| Q | Question | Source | Side |
|---|---|---|---|
| Q1 | Do `host-config`, `host-path`, `host-run` work; value of `native_code` | route §8.1, §6 | Amiga |
| Q2 | Userland armhf or aarch64 | platforms §1 Hardware; route §8.2, §5 | Linux |
| Q3 | Kernel version, SoC | platforms §1 Hardware, OS | Linux |
| Q4 | C library and version | platforms §1 OS; route §8.2 | Linux |
| Q5 | RAM, internal storage | platforms §1 Hardware | Linux |
| Q6 | Display stack (fbdev/DRM/Mali), SDL version | platforms §1 OS; route §8.2, §5 | Linux |
| Q7 | Emulator binary, version, command line, environment, configs and ROM locations, how programs are started | platforms §1 OS; route §5 | Linux |
| Q8 | Stick partitions, mount options (noexec), Workbench image names and format | platforms §1 USB stick, Workbench; route §8.3, §5 | both |
| Q9 | Does Workbench run `S:User-Startup` | route §8.3 | Amiga |
| Q10 | Where per-program and Workbench settings and recent items are kept | route §8.4 | both |
| Q11 | Input devices: keyboard attachment, THEMOUSE ID | platforms §1 Input devices | Linux |
| Q12 | Audio and network devices | route §8.2, §4 | Linux |
| Q13 | RTG driver, screen mode, `picture.datatype` version, 3D libraries | route §8.6; platforms §1 OS | Amiga |
| Q14 | Version of RGL's WHDLoad copy (whether it runs outside the booter is not tested) | route §8.7 | Amiga |
| Q15 | Kickstart files on the stick after first use | platforms §1 Kickstart ROMs | both |
| Q16 | Kickstart/Workbench versions, CPU, memory, volumes, assigns | platforms §1 Model presets | Amiga |

Not answered by the probe: Boot mode without a stick (route §8.5), GPL source (§8.8), ROM licence, firmware or UART routes.

## What it does on the device

- Amiga side (`Probe`, run by `C:IconX` in its own drawer): uses only Workbench 3.1 commands and four unchanged Host-Tools 2.10 programs from `ARL-Probe/Host-Tools/C`. Writes `result.txt` and `host-config.txt` into `ARL-Probe`; only if the tools cannot run from the stick, it copies them to `RAM:ARL-Probe` (gone at power-off). Starts the Linux side with `host-run sh probe.sh ARL-Probe.id`, waits for it, appends its report and runs `host-run sync`.
- Linux side (`probe.sh`): read-only; writes only `linux-started.txt`, `linux.txt` and `linux-done.txt` into `ARL-Probe`. `host-run` passes absolute host paths and starts the script detached in the emulator's working directory, so the script finds its folder from its own path or the marker argument, else by searching the mounts for `ARL-Probe.id`. It tolerates missing tools (BusyBox) and Windows line endings. Values that look like keys, passwords, serial numbers or MAC addresses are replaced by `<redacted>`. ROM files are listed by name and size only.

## Build, test, publish

```sh
LHA=/path/to/lha python3 build.py --cache /workspace/arl-cache/host-tools   # → build/arl-thea1200-probe.zip, build/Host-Tools-2.10-source.tar.gz
ARL_BUSYBOX=/path/to/busybox python3 -m unittest test_probe              # icons, Amiga script, Linux side under sh, bash and BusyBox
python3 make_icons.py <dir>                                                # writes the icons and prints them parsed back
gh release create thea1200-probe-1 build/arl-thea1200-probe.zip build/Host-Tools-2.10-source.tar.gz --prerelease --title "THEA1200 probe" --notes-file <steps>
```

`build.py` downloads Host-Tools 2.10 and checks its SHA-256; it needs an LHA extractor (lhasa or LHa for UNIX). Tested on 2026-12-16 in Amiberry 8.5.0 (headless, Kickstart 3.1, no Workbench, so only the shell's internal commands and the Host-Tools ran) with Native Code on and off, which gave the positive and negative rows above.

## Licences

Host-Tools 2.10 (© Dimitris Panokostas) is GPL-3.0-or-later (https://github.com/BlitterStudio/host-tools). The ZIP ships four unchanged binaries with the GPL text, the upstream README and `SOURCE.txt`; the release also carries `Host-Tools-2.10-source.tar.gz` (the v2.10 tag). The other files are part of ARL (EUPL-1.2).
