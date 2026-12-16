#!/usr/bin/env bash
# Starting a game and coming back, in Amiberry (task B06; thea1200-frontend.md 3.3, 3.4, 1.5):
# the hook runs "arl play" for Cannon Fodder of the sample catalog, whose two launch records here
# hold the freely distributable Trap Runner (its WHDLoad install by StingRay, the authors' free
# disk image, kept under /workspace/arl-cache/fixtures/, never in the repository). The first
# record's disk image is damaged, so its slave refuses it (WHDLoad returns 109 once its requester
# is answered) and the second starts at once; F10 ends the game. A second run, with the JIT,
# measures the budgets of 1.5. WHDLoad is the copy ARL fetched (Amiberry's whdboot). About 6
# minutes on a busy machine.
# Usage: tests/e2e/launch.sh [folder for the screenshots]. They show the user's Workbench and
# the game: keep them local.
set -euo pipefail
amiga=$(cd "$(dirname "$0")/../.." && pwd)
shots=${1:-/workspace/arl-cache/screens/e2e}
work=/workspace/arl-cache/tmp/${ARL_TASK:-e2e}
game=/workspace/arl-cache/fixtures/whdload-free/TrapRunner.lha
whdload=${WHDLOAD:-/workspace/arl-cache/amiberry/whdboot/WHDLoad}
lha=/workspace/arl-cache/lhasa/bin/lha
for f in "$game" "$whdload" "$lha"; do
    [ -r "$f" ] || { echo "launch: $f is missing; the run needs it" >&2; exit 2; }
done
mkdir -p "$shots" "$work"
stick=$(mktemp -d "$work/stick-XXXXXX")
trap 'rm -rf "$stick"' EXIT

mkdir -p "$stick/e2e" "$stick/unpacked"
cp -r "$amiga/dist/ARL" "$stick/ARL"
cp -r "$amiga/tests/fixtures/catalog" "$stick/ARL/catalog"
mkdir "$stick/ARL/state"
cp "$whdload" "$stick/ARL/WHDLoad"
(cd "$stick/unpacked" && "$lha" -xq "$game")
for drawer in "Cannon Fodder" "Cannon Fodder (disks)"; do
    mkdir -p "$stick/Games/C/$drawer"
    cp "$stick/unpacked/TrapRunner/TrapRunner.slave" "$stick/Games/C/$drawer/CannonFodder.slave"
    cp "$stick/unpacked/TrapRunner/disk.1" "$stick/Games/C/$drawer/disk.1"
done
rm -rf "$stick/unpacked"
python3 -I -c '
import sys
path = sys.argv[1]
data = bytearray(open(path, "rb").read())
for i in range(len(data)):
    data[i] ^= 0xFF
open(path, "wb").write(data)
' "$stick/Games/C/Cannon Fodder/disk.1"
# On this stick the hook plays Cannon Fodder (id 103) instead of showing the UI.
sed -i 's|^DH2:ARL/arl$|DH2:ARL/arl >DH2:e2e/play.txt play 103\nEcho >DH2:e2e/done "done"|' "$stick/ARL/start"
grep -q 'play 103' "$stick/ARL/start"
echo "Execute DH2:ARL/install" >"$stick/e2e/prep"

# Run 1, without the JIT: the steps follow the screen. arl writes state.dat before the first
# WHDLoad; its splash shows on the Workbench screen, the game on the native chipset. The damaged
# release then brings WHDLoad's requester "The data/disk-files are damaged or it is an unsupported
# version" up on the Workbench screen; Left Amiga + V chooses its Quit, and WHDLoad returns 109.
# Then the second record: its splash, the game, F10.
# Run 2, with the JIT, as on the device, for the budgets of 1.5: Esc on WHDLoad's splash cancels
# Preload (return code 5, fine), and the screen is taken again.
# On failure the stick stays, for its e2e/ and ARL/state/.
trap 'echo "launch: the stick is kept in $stick"' EXIT
run="$amiga/../tools/amiga-run.sh --stick $stick --prep $stick/e2e/prep --timeout 420"
jit="--conf cachesize=16384 --conf cycle_exact=false --conf cpu_cycle_exact=false --conf cpu_memory_cycle_exact=false"
$run --until ARL/state/state.dat --until-screen rtg --until-screen native --until-screen rtg \
    --sleep 1 --shot "$shots/b06-refused.png" --key 66+34 \
    --until-screen native --sleep 5 --shot "$shots/b06-game.png" --key 59 --until e2e/done | tee "$stick/run.txt"
mv "$stick/e2e/play.txt" "$stick/e2e/play1.txt"
cp "$stick/ARL/state/state.dat" "$stick/e2e/state1.dat"
rm "$stick/e2e/done"
$run $jit --until ARL/state/state.dat --until-screen rtg --key 45 --until e2e/done | tee -a "$stick/run.txt"

failed=0
check() {
    if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; failed=1; fi
}
p=$stick/e2e/play1.txt
cat "$p"
check "the first record was refused as another version" 'grep -q "start 1 returned 109" "$p"'
check "the second record started at once and ended with F10" 'grep -q "start 2 returned 0" "$p"'
check "the start ended fine" 'grep -q "Cannon Fodder: result 1, WHDLoad.s code 0" "$p"'
check "the screen was taken again" 'grep -q "^Screen taken again in [0-9]* ms: [a-z]" "$p"'
check "state.dat has the start and the record that worked" 'python3 -I -c "
import struct, sys
d = open(sys.argv[1], \"rb\").read()
assert d[:4] == b\"ARLS\" and struct.unpack(\">I\", d[20:24])[0] == 1
games = [d[48 + 16 * i:64 + 16 * i] for i in range(struct.unpack(\">I\", d[28:32])[0])]
fodder = [g for g in games if struct.unpack(\">I\", g[:4])[0] == 103][0]
assert struct.unpack(\">H\", fodder[8:10])[0] == 1 and fodder[11] == 0 and fodder[12] == 1
assert d[37] == 1 and struct.unpack(\">I\", d[40:44])[0] == 103
" "$stick/e2e/state1.dat"'
p=$stick/e2e/play.txt
cat "$p"
check "with the JIT the record that worked came first, and Esc ended Preload" 'grep -q "start 2 returned 5" "$p"'
start=$(sed -n 's/.*WHDLoad starts \([0-9]*\) ms after Play.*/\1/p' "$p")
back=$(sed -n 's/.*back \([0-9]*\) ms after WHDLoad returned.*/\1/p' "$p")
echo "With the JIT: Play -> WHDLoad: ${start:-?} ms + 500 ms launch screen (budget 1000 ms)"
echo "With the JIT: WHDLoad returned -> back: ${back:-?} ms (budget 1000 ms, aim 500 ms); $(grep '^Screen taken' "$p")"
check "Play -> WHDLoad within the budget" '[ -n "$start" ] && [ $((start + 500)) -le 1000 ]'
check "WHDLoad's return -> back within the budget" '[ -n "$back" ] && [ "$back" -le 1000 ]'
[ $failed = 1 ] || { trap - EXIT; rm -rf "$stick"; }
exit $failed
