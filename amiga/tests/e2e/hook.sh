#!/usr/bin/env bash
# The hook in Amiberry (tasks B02, B03; thea1200-frontend.md 4): install and uninstall change
# S:User-Startup as they should, the Workbench boot starts arl through the hook, and "arl list"
# reads the sample catalog on the stick.
# Usage: tests/e2e/hook.sh [folder for the screenshot]. The screenshot shows the user's
# Workbench: keep it local.
set -euo pipefail
amiga=$(cd "$(dirname "$0")/../.." && pwd)
shots=${1:-/workspace/arl-cache/screens/e2e}
work=/workspace/arl-cache/tmp/${ARL_TASK:-e2e}
mkdir -p "$shots" "$work"
stick=$(mktemp -d "$work/stick-XXXXXX")
trap 'rm -rf "$stick"' EXIT

mkdir "$stick/e2e"
cp -r "$amiga/dist/ARL" "$stick/ARL"
cp -r "$amiga/tests/fixtures/catalog" "$stick/ARL/catalog"
# On this stick the hook runs "arl list" and "arl version" into files, instead of the UI.
sed -i 's|^DH2:ARL/arl$|DH2:ARL/arl >DH2:e2e/list.txt list\nDH2:ARL/arl >DH2:e2e/version.txt version|' "$stick/ARL/start"
grep -q 'e2e/version.txt' "$stick/ARL/start"
cat >"$stick/e2e/prep" <<'PREP'
Delete >NIL: S:User-Startup S:User-Startup.pre-arl S:User-Startup.with-arl
Execute DH2:ARL/install
Copy S:User-Startup DH2:e2e/installed-new
Execute DH2:ARL/uninstall
Copy S:User-Startup DH2:e2e/uninstalled-new
Echo >S:User-Startup "Assign >NIL: Mine: RAM:"
Copy S:User-Startup DH2:e2e/before
Execute DH2:ARL/install
Execute DH2:ARL/install
Copy S:User-Startup DH2:e2e/installed
Copy S:User-Startup.pre-arl DH2:e2e/backup
Execute DH2:ARL/uninstall
Copy S:User-Startup DH2:e2e/uninstalled
Copy S:User-Startup.with-arl DH2:e2e/with-arl
Execute DH2:ARL/install
PREP

"$amiga/../tools/amiga-run.sh" --stick "$stick" --prep "$stick/e2e/prep" \
    --until e2e/version.txt --sleep 15 --key 45 --shot "$shots/b02-workbench.png" | tee "$stick/run.txt"

failed=0
check() {
    if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; failed=1; fi
}
e=$stick/e2e
block=$'\n;ARL begin\nIf EXISTS DH2:ARL/start\n  Execute DH2:ARL/start\nEndIf\n;ARL end\n'
check "the hook started arl version" 'grep -q "Amiga Rocket Launcher" "$e/version.txt"'
check "arl list read the stick's catalog" 'grep -aq "Can.t start on THEA1200: game list (1)" "$e/list.txt" && grep -aq "B.rje" "$e/list.txt"'
check "install adds the block to a new S:User-Startup" 'printf %s "$block" | cmp -s - "$e/installed-new"'
check "uninstall leaves the new S:User-Startup empty" '[ -f "$e/uninstalled-new" ] && [ ! -s "$e/uninstalled-new" ]'
check "install appends the block to the user's file, once" 'printf %s "$block" | cat "$e/before" - | cmp -s - "$e/installed"'
check "install keeps a backup" 'cmp -s "$e/backup" "$e/before"'
check "uninstall restores S:User-Startup" 'cmp -s "$e/uninstalled" "$e/before"'
check "uninstall keeps the file with ARL" 'cmp -s "$e/with-arl" "$e/installed"'
check "the Workbench is 1280x720 in 16 bit" 'grep -q "1280x720, depth 16" "$stick/run.txt"'
check "the screenshot is 1280x720" '[ "$(python3 -I -c "import struct,sys; d=open(sys.argv[1],\"rb\").read(24); print(\"%dx%d\" % struct.unpack(\">II\", d[16:24]))" "$shots/b02-workbench.png")" = 1280x720 ]'
exit $failed
