#!/usr/bin/env bash
# The UI in Amiberry (task B07; thea1200-frontend.md 2, 3.6, 5.3): with a damaged game list the
# message page shows; Right and Return move the focus and open the details, Esc does not leave the
# page; the pointer focuses the button under it and a click quits to the Workbench. Idle, the loop
# sleeps: log.txt counts the passes with nothing to do.
# Usage: tests/e2e/ui.sh [folder for the screenshots]. Needs ARL's ui files in $ARL_UI (default
# /workspace/arl-cache/thea-ui), made by ARL on the PC. The screenshots show only ARL's screen.
set -euo pipefail
amiga=$(cd "$(dirname "$0")/../.." && pwd)
out=${1:-/workspace/arl-cache/screens/e2e}
ui=${ARL_UI:-/workspace/arl-cache/thea-ui}
work=/workspace/arl-cache/tmp/${ARL_TASK:-e2e}
[ -r "$ui/title.fnt" ] || { echo "ui.sh: no ui files in $ui" >&2; exit 2; }
mkdir -p "$out" "$work"
stick=$(mktemp -d "$work/stick-XXXXXX")
trap 'rm -rf "$stick"' EXIT

mkdir -p "$stick/e2e" "$stick/ARL/state"
cp -r "$amiga/dist/ARL/." "$stick/ARL/"
cp -r "$ui" "$stick/ARL/ui"
cp -r "$amiga/tests/fixtures/catalog" "$stick/ARL/catalog"
head -c 10 "$amiga/tests/fixtures/catalog/games.dat" >"$stick/ARL/catalog/games.dat"
cat >"$stick/ARL/start" <<'START'
FailAt 21
Stack 32000
DH2:ARL/arl
Echo >DH2:e2e/ended "ended"
START
echo 'Execute DH2:ARL/install' >"$stick/e2e/prep"

# Where make shots draws "Quit to Workbench" on this page with the details open.
quit=583,420
"$amiga/../tools/amiga-run.sh" --stick "$stick" --prep "$stick/e2e/prep" --conf cachesize=16384 \
    --conf cycle_exact=false --conf cpu_cycle_exact=false --conf cpu_memory_cycle_exact=false \
    --conf absolute_mouse=mousehack --conf magic_mouse=true \
    --until ARL/state/log.txt --sleep 2 --shot "$out/b07-message.png" \
    --key 4E --sleep 1 --shot "$out/b07-focus.png" \
    --key 44 --sleep 1 --shot "$out/b07-details.png" \
    --key 45 --sleep 1 --shot "$out/b07-esc.png" \
    --sleep 20 \
    --point "$quit,0" --sleep 1 --shot "$out/b07-pointed.png" \
    --point "$quit,1" --sleep 0.5 --point "$quit,0" \
    --until e2e/ended | tee "$stick/run.txt"
cp "$stick/ARL/state/log.txt" "$out/b07-log.txt"

failed=0
check() {
    if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; failed=1; fi
}
log=$stick/ARL/state/log.txt
check "the message of a damaged game list" 'grep -q "catalog: damaged games.dat" "$log"'
check "16 bit through Picasso96" 'grep -q "screen: p96, mode .* 1280x720, depth 16" "$log"'
check "Right moved the focus" '! cmp -s "$out/b07-message.png" "$out/b07-focus.png"'
check "Return opened the details" '! cmp -s "$out/b07-focus.png" "$out/b07-details.png"'
check "Esc does not leave the page" 'cmp -s "$out/b07-details.png" "$out/b07-esc.png"'
check "the pointer focused the button" '! cmp -s "$out/b07-esc.png" "$out/b07-pointed.png"'
check "a click quit to the Workbench" '[ -f "$stick/e2e/ended" ]'
# Idle the loop wakes twice a second (5.3), plus once for each key release and click, which bring
# nothing to do; a loop that polled would wake thousands of times, one at 50 Hz 50 times a second.
check "idle, the task sleeps" 'awk "/loop:/ { exit !(\$8 <= 2 * \$6 / 1000 + 20) }" "$log"'
grep 'loop:' "$log"
exit $failed
