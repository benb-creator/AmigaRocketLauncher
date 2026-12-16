#!/usr/bin/env bash
# Runs the THEA1200 front end's local test machine in Amiberry, headless (thea1200-frontend.md 5.8):
# an A1200 with Kickstart 3.1, 68020, 2 MB chip and 8 MB fast memory, a ZorroIII RTG board, the
# user's Workbench 3.1 image as DH0: and a host folder as DH2:, as the stick is on the device.
#
# The Workbench image and the ROM are the user's own files: they stay local. The run works on a
# copy of the image in /workspace/arl-cache/tmp/<task>/, which it deletes at the end; screenshots
# show the user's Workbench and are not published.
#
# Amiberry offers its RTG board only the host's screen modes, and headless SDL has none:
# amiga-run-modes.c adds 1280x720. A preparation boot comes first, from a folder with a higher boot
# priority: it switches Picasso96 on in the image copy, puts the Workbench on 1280x720 in 16 bit
# (amiga/tests/e2e/wbmode) and runs the lines of --prep, with the image's C:, S:, LIBS:, DEVS: and
# SYS:. Then the image boots as on the device, and the steps run in their order; the run ends
# after the last one. A run takes about 25 seconds.
#
# Usage: tools/amiga-run.sh --stick DIR [--prep FILE] [STEP]...
# Steps:
#   --until PATH     wait until PATH exists in the stick folder
#   --sleep SECONDS  wait
#   --key CODE       press and release an Amiga raw key (hex without 0x, e.g. 59 for F10); keys
#                    joined by + are a chord, released in reverse (66+34: Left Amiga + V)
#   --point X,Y,B    put the pointer on X, Y of the screen with mouse buttons B held (1 left,
#                    2 right, 0 none); needs --conf absolute_mouse=mousehack. Relative moves
#                    (Amiberry's SEND_MOUSE) get lost when the machine is busy
#   --shot FILE      save a screenshot as PNG
#   --until-screen rtg|native  wait until the display shows the RTG board's screen (1280 wide, the
#                    Workbench's) or the native chipset's (e.g. a game under WHDLoad)
# Options:
#   --timeout SECONDS  for the whole run, default 300; a run that times out fails
#   --conf LINE        a line for the machine's configuration (not the preparation's), e.g.
#                      cachesize=16384 for the JIT
# Environment: AMIGA_HDF, AMIGA_ROM (defaults: the user's files below); AMIGA_RUN_LOGS, a folder
# that gets Amiberry's logs of the run.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
hdf=${AMIGA_HDF:-/workspace/arl-workbench/workbench-311.hdf}
rom=${AMIGA_ROM:-/workspace/arl-roms/amiga-os-310-a1200.rom}
amiberry=/workspace/arl-cache/amiberry/amiberry.sh
stick='' prep='' timeout=300 steps=() conf=()

while [ $# -gt 0 ]; do
    case $1 in
        --stick) stick=$(cd "$2" && pwd); shift 2 ;;
        --prep) prep=$(realpath "$2"); shift 2 ;;
        --timeout) timeout=$2; shift 2 ;;
        --conf) conf+=("$2"); shift 2 ;;
        --until | --sleep | --key | --point | --shot | --until-screen) steps+=("${1#--}" "$2"); shift 2 ;;
        *) echo "amiga-run: unknown argument $1" >&2; exit 2 ;;
    esac
done
[ -n "$stick" ] || { echo "amiga-run: --stick DIR is needed" >&2; exit 2; }
for f in "$hdf" "$rom" "$(dirname "$rom")/rom.key" "$amiberry"; do
    [ -r "$f" ] || { echo "amiga-run: $f is missing; the local run needs it" >&2; exit 2; }
done
make -s -C "$repo/amiga" build/e2e/wbmode

run=/workspace/arl-cache/tmp/${ARL_TASK:-amiga-run}/run-$$
rm -rf "$run"
mkdir -p "$run/home/conf" "$run/xdg/amiberry" "$run/socket" "$run/prep/S"
pid=''
trap 'kill "$pid" 2>/dev/null || true; [ -z "${AMIGA_RUN_LOGS:-}" ] || cp "$run"/*.log "$AMIGA_RUN_LOGS"/; rm -rf "$run"' EXIT
cp "$hdf" "$run/system.hdf"
chmod 600 "$run/system.hdf"
cc -shared -fPIC -O1 -o "$run/modes.so" "$repo/tools/amiga-run-modes.c" -ldl
end=$((SECONDS + timeout))

# ipc COMMAND [ARGUMENT]...: sends one command to Amiberry's socket, prints the answer.
ipc() {
    python3 -I -c '
import socket, sys
s = socket.socket(socket.AF_UNIX)
s.settimeout(30)
s.connect(sys.argv[1])
s.sendall(("\t".join(sys.argv[2:]) + "\n").encode())
answer = b""
while not answer.endswith(b"\n"):
    part = s.recv(4096)
    if not part:
        break
    answer += part
print(answer.decode().strip())
' "$run/socket/amiberry.sock" "$@"
}

# wait_for PATH: true once PATH exists, false when the run's time is up or Amiberry ended.
wait_for() {
    while [ ! -e "$1" ]; do
        if [ $SECONDS -ge $end ] || ! kill -0 "$pid" 2>/dev/null; then
            return 1
        fi
        sleep 1
    done
}

# boot NAME [FOLDER LINE]...: starts Amiberry with the image, the stick and extra folders.
boot() {
    local name=$1
    shift
    {
        echo "config_description=ARL local run ($name)"
        echo "chipset=aga"
        echo "cpu_model=68020"
        echo "cpu_24bit_addressing=false"
        echo "cpu_speed=max"
        echo "cpu_compatible=false"
        echo "chipmem_size=4"
        echo "fastmem_size=0"
        echo "z3mem_size=8"
        echo "kickstart_rom_file=$rom"
        echo "floppy0type=0"
        echo "gfxcard_type=ZorroIII"
        echo "gfxcard_size=4"
        echo "hardfile2=rw,DH0:$run/system.hdf,0,0,0,512,0,,uae1"
        echo "filesystem2=rw,DH2:Stick:$stick,-128"
        for line in "$@"; do echo "$line"; done
    } >"$run/home/conf/$name.uae"
    printf 'update_check=0\nrom_path=%s\n' "$(dirname "$rom")" >"$run/xdg/amiberry/amiberry.conf"
    rm -f "$run/socket/amiberry.sock"
    (cd "$run/home" && XDG_CONFIG_HOME="$run/xdg" AMIBERRY_HOME_DIR="$run/home" AMIBERRY_CONFIG_DIR="$run/home/conf" \
        XDG_RUNTIME_DIR="$run/socket" SDL_VIDEODRIVER=offscreen SDL_AUDIODRIVER=dummy LD_PRELOAD="$run/modes.so" \
        exec nice -n 10 "$amiberry" --log -f "$run/home/conf/$name.uae" -G) >"$run/$name.log" 2>&1 &
    pid=$!
    wait_for "$run/socket/amiberry.sock" || fail "$name: Amiberry did not start"
}

quit() {
    ipc QUIT >/dev/null 2>&1 || true
    for _ in $(seq 1 20); do
        kill -0 "$pid" 2>/dev/null || break
        sleep 0.5
    done
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
}

fail() {
    echo "amiga-run: $1" >&2
    for log in "$run"/*.log; do
        [ -e "$log" ] && { echo "--- end of $(basename "$log")" >&2; tail -n 15 "$log" >&2; }
    done
    exit 1
}

cp "$repo/amiga/build/e2e/wbmode" "$run/prep/wbmode"
if [ -n "$prep" ]; then cp "$prep" "$run/prep/prep"; else : >"$run/prep/prep"; fi
cat >"$run/prep/S/Startup-Sequence" <<'EOF'
DH0:C/Assign C: DH0:C
Assign S: DH0:S
Assign L: DH0:L
Assign LIBS: DH0:Libs
Assign DEVS: DH0:Devs
Assign SYS: DH0:
Assign ENVARC: DH0:Prefs/Env-Archive
MakeDir RAM:T
Assign T: RAM:T
FailAt 21
Copy DH0:Storage/Monitors/UAE#? DH0:Devs/Monitors/ QUIET
DEVS:Monitors/UAE
DH9:wbmode >DH9:wbmode.txt DH0:Prefs/Env-Archive/Sys/screenmode.prefs
Execute DH9:prep
Echo >DH9:done "done"
EOF
boot prep "filesystem2=rw,DH9:Prep:$run/prep,10"
wait_for "$run/prep/done" || fail "the preparation boot did not finish"
echo "amiga-run: prepared; Workbench screen: $(tail -n 1 "$run/prep/wbmode.txt")"
quit

boot system "${conf[@]}"
set -- "${steps[@]}"
while [ $# -gt 0 ]; do
    case $1 in
        until) wait_for "$stick/$2" || fail "$2 did not appear in the stick folder" ;;
        sleep) sleep "$2" ;;
        key)
            IFS=+ read -ra codes <<<"$2"
            for code in "${codes[@]}"; do
                [ "$(ipc SEND_KEY "$((16#$code))" 1 | cut -f1)" = OK ] || fail "key $code not sent"
            done
            sleep 0.2
            for ((i = ${#codes[@]} - 1; i >= 0; i--)); do ipc SEND_KEY "$((16#${codes[i]}))" 0 >/dev/null; done ;;
        point)
            IFS=, read -r x y buttons <<<"$2"
            [ "$(ipc SEND_MOUSE_ABS "$x" "$y" "$buttons" | cut -f1)" = OK ] || fail "point $2 not sent"
            sleep 0.05 ;;
        shot) [ "$(ipc SCREENSHOT "$(realpath "$2")" | cut -f1)" = OK ] || fail "no screenshot $2" ;;
        until-screen)
            while :; do
                rm -f "$run/screen.png"
                ipc SCREENSHOT "$run/screen.png" >/dev/null
                width=$(python3 -I -c 'import sys; print(int.from_bytes(open(sys.argv[1], "rb").read(20)[16:20], "big"))' \
                    "$run/screen.png" 2>/dev/null || echo 0)
                [ "$2" = rtg ] && [ "$width" = 1280 ] && break
                [ "$2" = native ] && [ "$width" != 0 ] && [ "$width" != 1280 ] && break
                [ $SECONDS -lt $end ] && kill -0 "$pid" 2>/dev/null || fail "the display did not show the $2 screen"
                sleep 1
            done ;;
    esac
    shift 2
done
quit
echo "amiga-run: done"
