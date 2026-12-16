#!/usr/bin/env bash
# The Library in Amiberry (task B08; thea1200-frontend.md 1.1, 1.5, 2): from a sample stick the
# front end boots to the Library; Tab, Left and Return choose the Genres tab, Return opens the first
# genre, Esc comes back to the same page, F4 opens Browse by, where Years is chosen; Ctrl+Q quits.
# state.dat then names Years as the session's tree, and log.txt has the times of 1.5.
# Usage: tests/e2e/library.sh [folder for the screenshots]. The catalog is the sample of the C tests
# (tiles of 4x5), or $ARL_CATALOG, e.g. one with pictures at the front end's sizes for the times; the
# trees must come in the sample's order. Needs ARL's ui files in $ARL_UI (default
# /workspace/arl-cache/thea-ui), made by ARL on the PC. The screenshots show only ARL's screen.
set -euo pipefail
amiga=$(cd "$(dirname "$0")/../.." && pwd)
out=${1:-/workspace/arl-cache/screens/e2e}
ui=${ARL_UI:-/workspace/arl-cache/thea-ui}
catalog=${ARL_CATALOG:-$amiga/tests/fixtures/catalog}
work=/workspace/arl-cache/tmp/${ARL_TASK:-e2e}
[ -r "$ui/title.fnt" ] || { echo "library.sh: no ui files in $ui" >&2; exit 2; }
[ -r "$catalog/catalog.hdr" ] || { echo "library.sh: no catalog in $catalog" >&2; exit 2; }
mkdir -p "$out" "$work"
stick=$(mktemp -d "$work/stick-XXXXXX")
trap 'rm -rf "$stick"' EXIT

mkdir -p "$stick/e2e" "$stick/ARL/state"
cp -r "$amiga/dist/ARL/." "$stick/ARL/"
cp -r "$ui" "$stick/ARL/ui"
cp -r "$catalog" "$stick/ARL/catalog"
cat >"$stick/ARL/start" <<'START'
FailAt 21
Stack 32000
DH2:ARL/arl
Echo >DH2:e2e/ended "ended"
START
echo 'Execute DH2:ARL/install' >"$stick/e2e/prep"

# Raw keys: Tab 42, Left 4F, Down 4D, Return 44, Esc 45, F4 53, Ctrl 63 + Q 10.
"$amiga/../tools/amiga-run.sh" --stick "$stick" --prep "$stick/e2e/prep" --conf cachesize=16384 \
    --conf cycle_exact=false --conf cpu_cycle_exact=false --conf cpu_memory_cycle_exact=false \
    --until ARL/state/log.txt --sleep 3 --shot "$out/b08-all.png" \
    --key 4D --sleep 0.5 --key 4D --sleep 0.5 --key 4D --sleep 1 --shot "$out/b08-down.png" \
    --key 42 --sleep 0.5 --key 4F --sleep 0.5 --key 4F --sleep 1 --shot "$out/b08-tab.png" \
    --key 44 --sleep 2 --shot "$out/b08-genres.png" \
    --key 44 --sleep 2 --shot "$out/b08-genre.png" \
    --key 45 --sleep 2 --shot "$out/b08-back.png" \
    --key 53 --sleep 1 --shot "$out/b08-view.png" \
    --key 4D --sleep 0.5 --key 4D --sleep 0.5 --key 4D --sleep 0.5 --key 44 --sleep 2 --shot "$out/b08-years.png" \
    --key 63+10 --sleep 1 --key 4F --sleep 0.5 --key 44 \
    --until e2e/ended | tee "$stick/run.txt"
cp "$stick/ARL/state/log.txt" "$out/b08-log.txt"

failed=0
check() {
    if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; failed=1; fi
}
log=$stick/ARL/state/log.txt
check "16 bit through Picasso96" 'grep -q "screen: p96, mode .* 1280x720, depth 16" "$log"'
check "the Library at start, then its tiles" 'grep -q "first page shown" "$log" && grep -q "library: tiles shown" "$log"'
check "Tab and Left moved the focus to a tab" '! cmp -s "$out/b08-down.png" "$out/b08-tab.png"'
check "Return opened Genres" '! cmp -s "$out/b08-tab.png" "$out/b08-genres.png"'
check "Return opened a genre" '! cmp -s "$out/b08-genres.png" "$out/b08-genre.png"'
check "Esc came back to the same page" 'cmp -s "$out/b08-genres.png" "$out/b08-back.png"'
check "F4 opened Browse by" '! cmp -s "$out/b08-back.png" "$out/b08-view.png"'
check "Years chosen in Browse by" '! cmp -s "$out/b08-view.png" "$out/b08-years.png"'
check "Ctrl+Q quit to the Workbench" '[ -f "$stick/e2e/ended" ]'
# The session block of state.dat starts at byte 32 with the tree index; Years is tree 6.
check "the session is in Years" '[ "$(od -An -tu1 -j32 -N2 "$stick/ARL/state/state.dat" | tr -s " ")" = " 0 6" ]'
check "the times of 1.5 in the log" 'grep -q "time: pages opened" "$log" && grep -q "tiles: .* read" "$log"'
grep -E 'first page|tiles|time:|loop:' "$log"
exit $failed
