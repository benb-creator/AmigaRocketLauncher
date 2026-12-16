# ARL as a kiosk on Raspberry Pi OS Lite

The Pi boots straight into ARL, full screen through KMS/DRM, without desktop or display server. ARL
mounts USB sticks itself (Pi OS Lite has no automounter), ejects them safely, and offers shut down
and restart. ARL hands the screen to Amiberry for a game and takes it back afterwards.

## Files

| File | Installed as | What it does |
|---|---|---|
| `arl-kiosk@.service` | `/usr/lib/systemd/system/arl-kiosk@.service` (by the package) | Starts `/usr/bin/arl` at boot on tty1 as the user named by the instance (`arl-kiosk@pi.service`), with `ARL_KIOSK=1`; restarts it after a crash; a login prompt takes tty1 when ARL is quit or keeps failing |
| `50-arl-kiosk.rules` | `/usr/share/polkit-1/rules.d/50-arl-kiosk.rules` (by the package) | Lets the group `arl-kiosk` mount, unmount and power off USB drives and shut down or restart without a password. The service runs outside a login session, where polkit would ask for an administrator |
| `amiga-rocket-launcher.desktop` | `/usr/share/applications/` | The menu entry on a desktop |
| `deb/postinst`, `prerm`, `postrm` | the package's scripts | Create the group `arl-kiosk`; on removal stop and disable the service for every user |

No udev rule is needed: udisks2 mounts on ARL's request, and the device files for screen, input and
sound are open to the groups `video`, `render`, `input` and `audio`, which the first user of Pi OS
has.

## What ARL does on a kiosk

ARL is a kiosk when `ARL_KIOSK` is set to anything but `0` (the service sets `1`), or, without that
variable, when its standard input is a virtual console (`/dev/tty1`, for example after a console
autologin that starts `arl`). Then, every 1.5 seconds:

- Partitions of removable drives (on USB or an SD card, or marked removable by the kernel) that have
  a file system and are not mounted are mounted with `udisksctl mount`, at `/media/<user>/<label>`.
- Each partition is mounted at most once while it is plugged in: one that was ejected, unmounted by
  hand or failed to mount stays so until it is pulled out and put in again.
- A drive that also holds a file system of the system (`/`, `/boot/firmware`) is left alone, so a
  Pi started from a stick does not mount that stick's other partitions. See "Games partition on the
  boot drive" below.

Eject (also on a desktop): `udisksctl unmount` of every volume of the drive, then
`udisksctl power-off` of the drive. Without `udisksctl` ARL falls back to `umount`. A busy volume is
reported as busy; a drive the system runs from is not ejected. If power-off fails the volumes are
still unmounted, and the stick can be pulled out.

Shut down and restart: `systemctl --no-ask-password poweroff` and `reboot`; offered only on a kiosk.

## Setup

On Raspberry Pi OS Lite (64-bit, Bookworm or Trixie) as written by Raspberry Pi Imager; `pi` stands
for the user created there. Lite boots to the console (raspi-config: System Options › Boot › Console).

1. The package for the Pi's release, `amiga-rocket-launcher_<version>+bookworm_arm64.deb` or
   `…+trixie_arm64.deb` (`packaging/README.md`):

   ```sh
   sudo apt install ./amiga-rocket-launcher_*_arm64.deb
   ```

   It installs ARL with Amiberry to `/opt/amiga-rocket-launcher`, the link `/usr/bin/arl`, this
   service as `/usr/lib/systemd/system/arl-kiosk@.service`, the polkit rule as
   `/usr/share/polkit-1/rules.d/50-arl-kiosk.rules`, and creates the group `arl-kiosk`. apt also
   installs `udisks2` and `polkitd` (recommended by the package). exFAT and NTFS sticks use the
   kernel's drivers; `ntfs-3g` is optional.

2. The user's groups: `id pi` lists `video`, `render`, `input` and `audio`; if one is missing:
   `sudo usermod -aG video,render,input,audio pi`. Then the group of the polkit rule:

   ```sh
   sudo usermod -aG arl-kiosk pi
   ```

3. The service:

   ```sh
   sudo systemctl enable arl-kiosk@pi.service
   sudo reboot
   ```

   The login prompt on tty1 makes way for ARL by itself (`Conflicts=getty@tty1.service`).

Without the package (a build of your own): install the tree in `/opt/amiga-rocket-launcher`, link
`/usr/bin/arl` to its `arl`, `sudo groupadd --system arl-kiosk`, and install the two files of this
folder to `/etc/polkit-1/rules.d/` and `/etc/systemd/system/` (then `sudo systemctl daemon-reload`).

An update of the package leaves a running ARL alone; it runs the new version after
`sudo systemctl restart arl-kiosk@pi`.

### Optional: quiet boot

In `/boot/firmware/cmdline.txt` (one line) replace `console=tty1` with `console=tty3` and add
`quiet loglevel=3 logo.nologo vt.global_cursor_default=0`. The console then shows no boot messages
and no cursor between ARL and Amiberry.

### Games partition on the boot drive

ARL does not mount partitions of the drive the system runs from. Mount such a partition through
`/etc/fstab` below `/media`, where ARL finds it as a volume (it cannot be ejected, which is right for
the boot drive):

```sh
sudo mkdir -p /media/arl/GAMES
echo 'LABEL=GAMES /media/arl/GAMES exfat defaults,nofail,noatime,uid=1000,gid=1000 0 0' | sudo tee -a /etc/fstab
```

## Check by hand on a Pi

| Step | Expected |
|---|---|
| Boot | ARL full screen without logging in; no desktop runs (`systemctl get-default` is `multi-user.target`) |
| Plug in a FAT32 stick, then an exFAT stick | Each appears within about 2 s; `findmnt` lists `/media/pi/<label>` |
| Menu › Eject drive › the stick | Toast "can be removed now"; the stick's light goes out; `lsblk` no longer lists it |
| Put it in again | Mounted again and listed |
| Eject while a game is being copied to it | Refused as busy |
| Start a game, quit it with the chord | Amiberry full screen, then ARL again |
| Menu › Quit › Restart; then Shut down | The Pi restarts into ARL; then powers off |
| Menu › Quit | A login prompt on tty1 |
| `sudo kill -SEGV $(pidof arl)` over SSH | ARL is back within a few seconds |
| Pi started from a stick with a games partition (fstab above) | The games are listed; the stick is not offered for eject |

## Troubleshooting

- Log: `journalctl -b -u arl-kiosk@pi`; ARL's own log is in `~/.local/state/amiga-rocket-launcher/log/`.
- A shell: over SSH, or log in on tty2 (Ctrl+Alt+F2). `sudo systemctl stop arl-kiosk@pi` frees tty1.
- Sticks are not mounted: `sudo -u pi udisksctl mount --block-device /dev/sda1 --no-user-interaction`
  does what ARL does. "Not authorized" means the group or the polkit rule is missing (step 4);
  "Error connecting to the udisks daemon" means udisks2 is not running.
- Shut down fails: `sudo -u pi systemctl --no-ask-password poweroff` shows polkit's answer.
- Black screen: `systemctl status arl-kiosk@pi`; a desktop or another program holding the screen
  (`sudo fuser -v /dev/dri/card*`) keeps ARL from it.
- `Environment=ARL_KIOSK=0` (`sudo systemctl edit arl-kiosk@pi`) turns the kiosk behaviour off: no
  mounting, no shut down or restart; eject stays.

## Undo

```sh
sudo apt remove amiga-rocket-launcher
sudo systemctl start getty@tty1.service
sudo groupdel arl-kiosk
```

Removing the package stops and disables the service for every user. The group stays until it is
deleted by hand, as Debian keeps system groups.

## Not verified

Written and tested without a Pi (the tests run a stand-in for `udisksctl`). Open until the check above
has been done on a Pi:

- that polkit grants the actions of `50-arl-kiosk.rules` to a service without login session (the action
  ids and udisksctl's messages are from the udisks2 sources);
- that SDL3 and Amiberry get the screen through the group `video` without a login session;
- that `OnSuccess=getty@tty1.service` does nothing worse than a log line while the system shuts down;
- the `cmdline.txt` options of the quiet boot.
