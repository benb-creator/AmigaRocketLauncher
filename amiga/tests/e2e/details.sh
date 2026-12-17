#!/usr/bin/env bash
# Details, the Reader and a start from Details in Amiberry (task B09; thea1200-frontend.md 1.1, 3.3,
# 3.4, 1.5): ARL starts on the Details of Agony, as a session that was on Details does (state.dat
# written here); Up focuses the cut description, Return opens the Reader, Esc goes back. When the
# freely distributable Trap Runner is set up as for tests/e2e/launch.sh (its WHDLoad install by
# StingRay, under /workspace/arl-cache/fixtures/, never in the repository), it stands in for
# Agony's install: Down and Return play it through the launch screen and WHDLoad, F10 ends it, and
# ARL is back on Details with the focus on Play; log.txt has "Details complete n ms after WHDLoad
# returned", checked against the budget of 1.5 (1 s). Then Zool, whose game does not return, shows
# its note on Details, and Ctrl+Q quits. With the JIT, as on the device. The catalog is make shots'
# (the sample with covers of their real size and a long description for Agony).
# Usage: tests/e2e/details.sh [folder for the screenshots]. Needs ARL's ui files in $ARL_UI
# (default build/ui, which make build/ui writes). The screenshots show only ARL's screen.
set -euo pipefail
amiga=$(cd "$(dirname "$0")/../.." && pwd)
out=${1:-/workspace/arl-cache/screens/b09}
ui=${ARL_UI:-$amiga/build/ui}
work=/workspace/arl-cache/tmp/${ARL_TASK:-e2e}
game=/workspace/arl-cache/fixtures/whdload-free/TrapRunner.lha
whdload=${WHDLOAD:-/workspace/arl-cache/amiberry/whdboot/WHDLoad}
lha=/workspace/arl-cache/lhasa/bin/lha
[ -r "$ui/title.fnt" ] || { echo "details.sh: no ui files in $ui" >&2; exit 2; }
play=1
for f in "$game" "$whdload" "$lha"; do
    [ -r "$f" ] || { echo "details.sh: $f is missing: no start of a game in this run" >&2; play=0; }
done
mkdir -p "$out" "$work"
stick=$(mktemp -d "$work/stick-XXXXXX")
trap 'echo "details.sh: the stick is kept in $stick"' EXIT

make -s -C "$amiga" shots UI="$ui" >/dev/null
mkdir -p "$stick/e2e" "$stick/ARL/state"
cp -r "$amiga/dist/ARL/." "$stick/ARL/"
cp -r "$ui" "$stick/ARL/ui"
cp -r "$amiga/build/shots/arl/catalog" "$stick/ARL/catalog"
cat >"$stick/ARL/start" <<'START'
FailAt 21
If EXISTS DH2:THEA1200/Kickstarts
  Assign DEVS: DH2:THEA1200 ADD
EndIf
Stack 32000
DH2:ARL/arl
Echo >DH2:e2e/ended "ended"
START
echo 'Execute DH2:ARL/install' >"$stick/e2e/prep"
if [ $play = 1 ]; then
    cp "$whdload" "$stick/ARL/WHDLoad"
    mkdir -p "$stick/unpacked" "$stick/Games/A/Agony"
    (cd "$stick/unpacked" && "$lha" -xq "$game")
    cp "$stick/unpacked/TrapRunner/TrapRunner.slave" "$stick/Games/A/Agony/Agony.slave"
    cp "$stick/unpacked/TrapRunner/disk.1" "$stick/Games/A/Agony/disk.1"
    rm -rf "$stick/unpacked"
fi
# The session of stick-catalog.md 8: tree 4 (All games), Details of Agony (id 101).
python3 -I -c '
import struct, sys
created = open(sys.argv[1], "rb").read()[8:12]
session = struct.pack(">HHBBHII", 4, 0xFFFF, 0, 1, 0xFFFF, 101, 0)
body = created + struct.pack(">IHHI", 0, 16, 16, 0) + session
head = b"ARLS" + struct.pack(">HHII", 1, 0, 16 + len(body), sum(body) & 0xFFFFFFFF)
open(sys.argv[2], "wb").write(head + body)
' "$stick/ARL/catalog/catalog.hdr" "$stick/ARL/state/state.dat"

# The pointer hides 3 s after start by the Amiga's clock, which runs behind on a busy machine.
steps=(--until ARL/state/log.txt --sleep 8 --shot "$out/e2e-details.png"
    --key 4C --sleep 1 --shot "$out/e2e-description.png"
    --key 44 --sleep 1 --shot "$out/e2e-reader.png"
    --key 45 --sleep 1 --shot "$out/e2e-back.png")
# Play: the launch screen, then WHDLoad (its splash on the Workbench screen) and the game on the
# native chipset; F10 ends it and ARL's screen comes back. While ARL's screen closes the display
# can show the native chipset for a moment: the game is the native screen still there 5 s later.
[ $play = 0 ] || steps+=(--key 4D --key 44 --sleep 0.3 --shot "$out/e2e-launch.png" --sleep 3 --until-screen native
    --sleep 5 --until-screen native --key 59 --until-screen rtg --sleep 3 --shot "$out/e2e-returned.png")
# Back to the Library (All games), Z jumps to Zool, whose launch record does not return: its note.
steps+=(--key 45 --sleep 2 --key 31 --sleep 1 --key 44 --sleep 2 --shot "$out/e2e-does-not-return.png"
    --key 63+10 --sleep 1 --key 4F --key 44 --until e2e/ended)
"$amiga/../tools/amiga-run.sh" --stick "$stick" --prep "$stick/e2e/prep" --timeout 600 --conf cachesize=16384 \
    --conf cycle_exact=false --conf cpu_cycle_exact=false --conf cpu_memory_cycle_exact=false \
    "${steps[@]}" | tee "$stick/run.txt"
log=$stick/ARL/state/log.txt
cp "$log" "$out/e2e-log.txt"

failed=0
check() {
    if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; failed=1; fi
}
check "16 bit through Picasso96" 'grep -q "screen: p96, mode .* 1280x720, depth 16" "$log"'
check "Up focused the cut description" '! cmp -s "$out/e2e-details.png" "$out/e2e-description.png"'
check "Return opened the Reader" '! cmp -s "$out/e2e-description.png" "$out/e2e-reader.png"'
check "Esc went back to Details as it was" 'cmp -s "$out/e2e-description.png" "$out/e2e-back.png"'
if [ $play = 1 ]; then
    back=$(sed -n 's/.*Details complete \([0-9]*\) ms after WHDLoad returned.*/\1/p' "$log")
    echo "WHDLoad returned -> Details complete: ${back:-?} ms (budget 1000 ms, aim 500 ms)"
    check "WHDLoad ran Agony's record and returned fine" 'grep -Eq "start 1 returned (0|5) " "$log"'
    check "back on Details, focus on Play" 'cmp -s "$out/e2e-details.png" "$out/e2e-returned.png"'
    check "quit key -> Details complete within the budget" '[ -n "$back" ] && [ "$back" -le 1000 ]'
    check "state.dat has the start, and the session on Details of Zool" 'python3 -I -c "
import struct, sys
d = open(sys.argv[1], \"rb\").read()
assert d[:4] == b\"ARLS\" and struct.unpack(\">I\", d[20:24])[0] == 1
games = [d[48 + 16 * i:64 + 16 * i] for i in range(struct.unpack(\">I\", d[28:32])[0])]
agony = [g for g in games if struct.unpack(\">I\", g[:4])[0] == 101][0]
assert struct.unpack(\">H\", agony[8:10])[0] == 1 and agony[11] == 0
assert d[37] == 1 and struct.unpack(\">I\", d[40:44])[0] == 106
" "$stick/ARL/state/state.dat"'
fi
check "Ctrl+Q and Quit to Workbench ended ARL" '[ -f "$stick/e2e/ended" ]'
[ $failed = 1 ] || { trap - EXIT; rm -rf "$stick"; }
exit $failed
