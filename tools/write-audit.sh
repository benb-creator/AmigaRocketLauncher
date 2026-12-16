#!/usr/bin/env bash
# Measures where ARL and the Amiberry it starts write and read: a first start in a fresh home, a
# game folder and the ROM folder chosen, a scan, metadata fetched offline, a favourite, a WHDLoad
# game and a floppy game started and quit, all under strace. Lists every path opened for writing,
# made, renamed or deleted, and what ARL opened or looked for, and flags what lies outside the
# places the user chose (docs/decisions.md). Run by hand, not in routine tests.
# Usage: tools/write-audit.sh [run folder]   (default /workspace/arl-cache/tmp/write-audit/run)
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
run=${1:-/workspace/arl-cache/tmp/write-audit/run}
cache=/workspace/arl-cache
strace=${STRACE:-$cache/strace/current/bin/strace}
arl=${ARL:-${CARGO_TARGET_DIR:-$cache/targets/${ARL_TASK:-main}}/release/arl}
roms=${ARL_ROMS:-/workspace/arl-roms}
for need in "$strace" "$arl" "$cache/amiberry/amiberry.sh" "$roms/rom.key" \
    "$cache/fixtures/whdload-free/TrapRunner.lha" "$cache/fixtures/dms/test_C1.adf"; do
    [ -e "$need" ] || { echo "missing: $need" >&2; exit 1; }
done
# The folder is emptied first: only one this script made.
if [ -n "$(ls -A "$run" 2>/dev/null)" ] && [ ! -e "$run/trace.txt" ]; then
    echo "$run is no audit folder" >&2
    exit 1
fi
rm -rf "$run"
home=$run/home
mkdir -p "$home" "$run/xdg"/{config,data,cache,state} "$run/volumes" "$run/install/emulator"

# The install tree: the repository's assets and the bundled Amiberry.
ln -s "$repo/assets" "$run/install/assets"
ln -s "$cache/amiberry/amiberry.sh" "$run/install/emulator/amiberry"

# The chosen game folder, with a user's file and a sub-folder; a sibling folder that is not chosen.
games=$home/Games
mkdir -p "$games/Floppies" "$home/Other"
cp "$cache/fixtures/whdload-free/TrapRunner.lha" "$games/"
cp "$cache/fixtures/dms/test_C1.adf" "$games/Floppies/Alice.adf"
echo "my notes" > "$games/notes.txt"
cp "$cache/fixtures/dms/test_C1.adf" "$home/Other/Unchosen.adf"
# The ROMs, only as links.
mkdir -p "$home/ROMs"
for rom in "$roms"/*; do ln -s "$rom" "$home/ROMs/"; done
# Sticks the user did not pick: one with ARL's marker (an older build's), one without.
mkdir -p "$run/volumes/MARKED/.arl" "$run/volumes/PHOTOS/Games"
printf '{"format":1,"id":"6d1c1f3e-0000-4000-8000-000000000001","created":0,"serial":"","label":"MARKED"}\n' \
    > "$run/volumes/MARKED/.arl/stick.json"
cp "$cache/fixtures/dms/test_C1.adf" "$run/volumes/MARKED/Marked.adf"
cp "$cache/fixtures/dms/test_C1.adf" "$run/volumes/PHOTOS/Games/Photo.adf"
# WHDLoad cannot be fetched offline: the files an earlier --download-whdboot left.
mkdir -p "$run/xdg/data/amiga-rocket-launcher/amiberry"
cp -r "$cache/amiberry/whdboot" "$run/xdg/data/amiga-rocket-launcher/amiberry/whdboot"

# The run: first start, game folder and ROM folder typed (no system dialog under the offscreen
# driver), the library, Alice favoured and its info fetched (offline), Trap Runner and Alice
# started.
mkdir -p "$run/shots" "$run/tmp" "$run/runtime"
cat > "$run/shots/run.txt" <<'SCRIPT'
size 1280 720
wait 2000
key return
wait 500
text Games
key return
wait 3000
key down
wait 300
key return
wait 500
text ROMs
key return
wait 3000
shot first-start
key escape
wait 3000
shot library
key return
wait 1500
key right
key return
wait 500
key right
key return
wait 500
shot menu
key down
key return
wait 4000
shot details
key escape
wait 1500
key right
wait 500
key return
wait 1500
shot trap-runner
key return
wait 3000
shot after-game
key escape
wait 1500
key left
wait 500
key return
wait 1500
key return
wait 3000
shot after-floppy
wait 3000
quit
SCRIPT

# Each game runs for 15 s after Amiberry's IPC socket appears, then is asked to quit as from its
# menu.
socket=$run/runtime/amiberry.sock
(
    for game in 1 2; do
        for _ in $(seq 120); do [ -S "$socket" ] && break; sleep 1; done
        sleep 15
        python3 -I -c 'import socket,sys; s=socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); s.sendall(b"QUIT\n"); print("amiberry:", s.recv(100))' \
            "$socket" || echo "no Amiberry socket for game $game"
        for _ in $(seq 60); do [ -S "$socket" ] || break; sleep 1; done
    done
) &
quitter=$!

cd "$run"
environment=(PATH=/usr/bin:/bin HOME="$home" USER="${USER:-arl}"
    XDG_CONFIG_HOME="$run/xdg/config" XDG_DATA_HOME="$run/xdg/data"
    XDG_CACHE_HOME="$run/xdg/cache" XDG_STATE_HOME="$run/xdg/state"
    XDG_RUNTIME_DIR="$run/runtime" TMPDIR="$run/tmp"
    ARL_INSTALL="$run/install" ARL_VOLUMES="$run/volumes"
    ALL_PROXY=http://127.0.0.1:9 SDL_VIDEODRIVER=offscreen SDL_AUDIODRIVER=dummy)
trace=("$strace" -f -qq -y -s 4096 -e trace=%file,%process,fchdir,bind,ftruncate)
env -i "${environment[@]}" ARL_SCRIPT="$run/shots/run.txt" \
    timeout 300 "${trace[@]}" -o "$run/trace.txt" "$arl" || echo "arl ended with $?"
wait "$quitter" || true

# The user deletes Trap Runner; the next scan takes away what ARL wrote for it.
rm "$games/TrapRunner.lha"
env -i "${environment[@]}" timeout 120 "${trace[@]}" -o "$run/trace-scan.txt" "$arl" scan ||
    echo "arl scan ended with $?"
echo "== the game folder afterwards"
(cd "$games" && find . -mindepth 1 | sort)
echo "== saves"
(cd "$run/xdg/data/amiga-rocket-launcher/saves" && find . -mindepth 1 | sort)

python3 -I "$repo/tools/write-audit.py" "$run" "$repo"
