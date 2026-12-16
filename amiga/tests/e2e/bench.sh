#!/usr/bin/env bash
# arl bench in Amiberry with the JIT on (task B04; thea1200-frontend.md 1.5, 5.4): the times go to
# ARL/state/log.txt, with the backend ARL picks (Picasso96 in the user's Workbench, 16 bit), with
# the 8-bit backend, and with cgx (Picasso96's cybergraphics.library). The test pages of the first
# two are saved as screenshots.
# Usage: tests/e2e/bench.sh [folder for the logs and screenshots]. Needs ARL's ui files in
# $ARL_UI (default /workspace/arl-cache/thea-ui), made by ARL on the PC.
set -euo pipefail
amiga=$(cd "$(dirname "$0")/../.." && pwd)
out=${1:-/workspace/arl-cache/screens/e2e}
ui=${ARL_UI:-/workspace/arl-cache/thea-ui}
work=/workspace/arl-cache/tmp/${ARL_TASK:-e2e}
[ -r "$ui/title.fnt" ] || { echo "bench.sh: no ui files in $ui" >&2; exit 2; }
mkdir -p "$out" "$work"
stick=$(mktemp -d "$work/stick-XXXXXX")
trap 'rm -rf "$stick"' EXIT

mkdir -p "$stick/e2e" "$stick/ARL/catalog" "$stick/ARL/state"
cp -r "$amiga/dist/ARL/." "$stick/ARL/"
cp -r "$ui" "$stick/ARL/ui"
# 64 made-up tiles of 144x180, so that reading a tile is timed as on a stick.
python3 -I -c 'import sys; open(sys.argv[1], "wb").write(bytes(range(256)) * (64 * 144 * 180 * 2 // 256))' \
    "$stick/ARL/catalog/tiles.dat"
cat >"$stick/ARL/start" <<'START'
FailAt 21
Stack 32000
DH2:ARL/arl bench >DH2:e2e/bench16.out
Rename DH2:ARL/state/log.txt DH2:e2e/bench16.txt
DH2:ARL/arl bench chunky8 >DH2:e2e/bench8.out
Rename DH2:ARL/state/log.txt DH2:e2e/bench8.txt
DH2:ARL/arl bench cgx >DH2:e2e/benchcgx.out
Rename DH2:ARL/state/log.txt DH2:e2e/benchcgx.txt
Echo >DH2:e2e/done "done"
START
cat >"$stick/e2e/prep" <<'PREP'
Execute DH2:ARL/install
PREP

# The test page shows for 5 s after log.txt is written.
"$amiga/../tools/amiga-run.sh" --stick "$stick" --prep "$stick/e2e/prep" --conf cachesize=16384 --conf cycle_exact=false \
    --conf cpu_cycle_exact=false --conf cpu_memory_cycle_exact=false \
    --until ARL/state/log.txt --sleep 2 --shot "$out/b04-bench-16.png" \
    --until e2e/bench16.txt --until ARL/state/log.txt --sleep 2 --shot "$out/b04-bench-8.png" \
    --until e2e/done | tee "$stick/run.txt"
cp "$stick/e2e/bench16.txt" "$out/b04-bench-16.txt"
cp "$stick/e2e/bench8.txt" "$out/b04-bench-8.txt"
cp "$stick/e2e/benchcgx.txt" "$out/b04-bench-cgx.txt"

failed=0
check() {
    if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; failed=1; fi
}
e=$stick/e2e
check "16 bit through Picasso96" 'grep -q "screen: p96, mode .* 1280x720, depth 16" "$e/bench16.txt"'
check "8 bit through WriteChunkyPixels" 'grep -q "screen: chunky8, mode .* 1280x720, depth 8" "$e/bench8.txt"'
check "16 bit through cybergraphics" 'grep -q "screen: cgx, mode .* 1280x720, depth 16" "$e/benchcgx.txt"'
check "copy times logged" 'grep -q "bench: copy 1280x720 to the screen" "$e/bench16.txt" && grep -q "bench: copy 1280x720" "$e/bench8.txt"'
check "read times logged" 'grep -q "bench: read a tile of tiles.dat" "$e/bench16.txt"'
for shot in "$out/b04-bench-16.png" "$out/b04-bench-8.png"; do
    check "$(basename "$shot") is 1280x720" '[ "$(python3 -I -c "import struct,sys; d=open(sys.argv[1],\"rb\").read(24); print(\"%dx%d\" % struct.unpack(\">II\", d[16:24]))" "$shot")" = 1280x720 ]'
done
grep 'bench:\|screen:' "$e/bench16.txt" "$e/bench8.txt" "$e/benchcgx.txt" || true
exit $failed
