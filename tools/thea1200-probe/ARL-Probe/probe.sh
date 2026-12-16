#!/bin/sh
# ARL THEA1200 probe, Linux side. The Amiga script "Probe" starts it with
#   host-run sh probe.sh ARL-Probe.id
# host-run turns both file arguments into absolute host paths and starts sh detached,
# in the emulator's working directory, with input and output discarded.
# Read-only on the device: it reads system information and writes only into its own folder.
# The next line makes Windows line endings harmless: it restarts the script with CRs removed.
if [ -z "$ARL_PROBE_LF" ]; then ARL_PROBE_LF=1; export ARL_PROBE_LF; s=$(tr -d '\r' < "$0" 2>/dev/null) && [ -n "$s" ] && exec sh -c "$s" "$0" "$@"; fi #

marker=ARL-Probe.id

# Our folder: next to the script or the marker argument, else search the mounted file systems.
dir=
for f in "$0" "$1" "$PWD/x"; do
	case $f in */*) d=${f%/*} ;; *) d=. ;; esac
	[ -f "$d/$marker" ] && { dir=$(cd "$d" && pwd -P); break; }
done
if [ -z "$dir" ]; then
	# ARL_PROBE_ROOTS replaces the search roots (used by the tests).
	roots=$ARL_PROBE_ROOTS
	[ -n "$roots" ] || roots=$( { while read -r _ mp _; do echo "$mp"; done < /proc/mounts; echo /media /mnt /run/media /tmp /userdata /data /storage; } 2>/dev/null)
	for r in $roots; do
		r=$(printf '%b' "$r")
		case $r in /|/proc*|/sys*|/dev*) continue ;; esac
		[ -d "$r" ] || continue
		hit=$(find "$r" -maxdepth 3 -type f -name "$marker" 2>/dev/null | head -n 1)
		[ -n "$hit" ] && { dir=$(cd "${hit%/*}" && pwd -P); break; }
	done
fi
[ -n "$dir" ] || exit 1
top=${dir%/*}
[ -n "$top" ] || top=/

ancestry=
p=$$
while [ "$p" -gt 1 ] 2>/dev/null; do
	ancestry="$ancestry $p:$(cat "/proc/$p/comm" 2>/dev/null)"
	p=$(sed -n 's/^PPid:[[:space:]]*//p' "/proc/$p/status" 2>/dev/null)
done

{ echo "ARL THEA1200 probe: Linux side started"; date; echo "script: $0"; echo "folder: $dir"; } > "$dir/linux-started.txt" 2>&1
exec > "$dir/linux.txt" 2>&1 < /dev/null

to=
if timeout 5 true 2>/dev/null; then to="timeout 60"; elif timeout -t 5 true 2>/dev/null; then to="timeout -t 60"; fi

h() { printf '\n\n==== %s\n' "$*"; }
t() { printf '\n---- %s\n' "$*"; }
# Runs a command and prints its output and a non-zero exit code.
x() { t "$*"; "$@" 2>&1; c=$?; [ "$c" = 0 ] || echo "(exit $c)"; }
# Like x, with a time limit where the system has one.
xt() { t "$*"; $to "$@" 2>&1; c=$?; [ "$c" = 0 ] || echo "(exit $c)"; }
show() { for a in "$@"; do [ -e "$a" ] && { t "$a"; cat "$a" 2>&1; }; done; }
# Prints "file: value" for small sysfs attributes.
kv() { for k in "$@"; do [ -r "$k" ] && [ -f "$k" ] && printf '%s: %s\n' "$k" "$(tr -d '\000' < "$k" 2>/dev/null | head -c 3000)"; done; }
# ls -ld for each path read from standard input.
lsin() { while IFS= read -r f; do ls -ld "$f" 2>&1; done; }
strs() { if command -v strings >/dev/null 2>&1; then strings -n 6 "$1"; else tr -c '\040-\176' '\n' < "$1" | grep -E '.{6,}'; fi; }
istext() { [ -f "$1" ] && [ $(( $(head -c 4096 "$1" | tr -d '\011\012\015\040-\176' | wc -c) )) -lt 40 ]; }
# Replaces the values of name=value or name: value lines that look like keys, passwords or serial numbers.
redact() {
	if command -v awk >/dev/null 2>&1; then
		awk '{
			i = index($0, "="); j = index($0, ":")
			if (i == 0 || (j > 0 && j < i)) i = j
			if (i > 1) {
				name = tolower(substr($0, 1, i - 1)); v = substr($0, i + 1)
				gsub(/^[ \t]+|[ \t]+$/, "", v)
				if (name !~ /^[ \t]*(old)?pwd[ \t]*$/ && (name ~ /(^|[^a-z])(api_?key|key|secret|token|passw(or)?d?|pass|pwd|psk|auth|credentials?|creds?|private|cookie|session|signature|serial(no)?|mac_?addr|sid)([^a-z]|$)/ || (length(v) >= 32 && v ~ /^[A-Za-z0-9+=_-]+$/ && v ~ /[0-9]/ && v ~ /[A-Za-z]/))) {
					print substr($0, 1, i) "<redacted>"; next
				}
			}
			print
		}'
	else
		sed -e 's/[=:].*/=<value not shown>/'
	fi
}
nomac() { sed -e 's/\(SerialNumber: \).*/\1<redacted>/' -e 's/[0-9A-Fa-f][0-9A-Fa-f]\(:[0-9A-Fa-f][0-9A-Fa-f]\)\{5\}/<mac>/g'; }
elf() {
	for f in "$@"; do
		[ -r "$f" ] || continue
		set -- $(od -A n -t x1 -N 20 "$f" 2>/dev/null)
		[ "$1$2$3$4" = 7f454c46 ] || { echo "$f: not ELF"; continue; }
		case $5 in 01) b=32-bit ;; 02) b=64-bit ;; *) b="class $5" ;; esac
		case ${19}${20} in 2800) m=ARM ;; b700) m=AArch64 ;; 3e00) m=x86-64 ;; 0300) m=x86 ;; *) m="machine ${19}${20}" ;; esac
		echo "$f: ELF $b $m"
	done
}

# The stick: the mount that holds our folder.
stick=/
stickline=
while read -r dev mp fs opts _; do
	mp=$(printf '%b' "$mp")
	case $mp in /) m=/ ;; *) m=$mp/ ;; esac
	case $dir/ in "$m"*) [ ${#mp} -ge ${#stick} ] && { stick=$mp; stickline="$dev $mp $fs $opts"; } ;; esac
done < /proc/mounts
stickdev=${stickline%% *}

# Internal file systems: every real mount except the stick and other USB disks.
internal=
while read -r dev mp fs _; do
	case $fs in proc|sysfs|devtmpfs|devpts|cgroup*|debugfs|tracefs|securityfs|pstore|configfs|bpf|mqueue|hugetlbfs|fusectl|autofs|binfmt_misc|efivarfs|rpc_pipefs|selinuxfs) continue ;; esac
	mp=$(printf '%b' "$mp")
	case $mp in /proc*|/sys*|/dev*) continue ;; esac
	case $dev in /dev/sd*) continue ;; esac
	[ "$mp" = "$stick" ] || [ ! -d "$mp" ] && continue
	internal="$internal
$mp"
done < /proc/mounts
[ -z "$ARL_PROBE_ROOTS" ] || internal=$ARL_PROBE_ROOTS

# Emulator candidates: by name, or holding the display or files on the stick.
emus=
for p in /proc/[0-9]*; do
	pid=${p#/proc/}
	[ "$pid" = "$$" ] && continue
	name=$(cat "$p/comm" 2>/dev/null) || continue
	case $name in *[Aa]miberry*|*[Uu][Aa][Ee]*|*[Tt][Hh][Ee][Aa]*|*[Ee]mu*) emus="$emus $pid"; continue ;; esac
	fds=$(ls -l "$p/fd" 2>/dev/null)
	case $fds in *"$dir/linux.txt"*) continue ;; esac
	case $fds in *"/dev/fb"*|*"/dev/dri/"*|*"/dev/mali"*|*"$top/"*) emus="$emus $pid" ;; esac
done
set -- $emus
[ $# -le 6 ] || emus="$1 $2 $3 $4 $5 $6"

h "Summary"
echo "probe folder: $dir"
echo "stick mount: $stickline"
echo "uname -m: $(uname -m 2>&1), getconf LONG_BIT: $(getconf LONG_BIT 2>&1)"
elf "$(readlink -f /bin/sh 2>/dev/null || echo /bin/sh)"
echo "kernel: $(uname -r 2>&1)"
echo "dynamic loaders: $(ls /lib/ld-* /lib/*/ld-* 2>/dev/null | tr '\n' ' ')"
echo "glibc: $(getconf GNU_LIBC_VERSION 2>&1)"
echo "SDL libraries: $(ls /usr/lib/libSDL* /usr/lib/*/libSDL* /lib/libSDL* /usr/local/lib/libSDL* 2>/dev/null | tr '\n' ' ')"
echo "display devices: $(ls -d /dev/fb* /dev/dri/* /dev/mali* 2>/dev/null | tr '\n' ' ')"
echo "$(grep MemTotal /proc/meminfo 2>&1)"
for pid in $emus; do echo "emulator candidate $pid: $(tr '\000' ' ' < "/proc/$pid/cmdline" 2>/dev/null | head -c 300)"; done
echo "own process ancestry (pid:name):$ancestry"

h "[Q2] Userland: armhf or aarch64?"
x uname -m
x getconf LONG_BIT
t "ELF class and machine of system binaries"
elf "$(readlink -f /bin/sh 2>/dev/null)" /bin/busybox /sbin/init /bin/ls /lib/libc.so.6 /lib/*/libc.so.6
for pid in $emus; do elf "/proc/$pid/exe"; done
x ls -ld /lib/ld-* /lib/*/ld-* /lib64 /lib/aarch64-linux-gnu /lib/arm-linux-gnueabihf /usr/lib/aarch64-linux-gnu /usr/lib/arm-linux-gnueabihf
show /etc/os-release /etc/issue /etc/lsb-release /etc/debian_version /etc/buildroot-release /etc/version /etc/fw_version
t "busybox"; busybox 2>&1 | head -n 2

h "[Q3] Kernel version and SoC"
x uname -a
show /proc/version
t "/proc/cmdline (keys and serial numbers redacted)"
tr ' ' '\n' < /proc/cmdline | redact | tr '\n' ' '; echo
t "/proc/cpuinfo (serial number redacted)"
redact < /proc/cpuinfo
t "device tree model and compatible"
for f in /proc/device-tree/model /proc/device-tree/compatible; do [ -r "$f" ] && echo "$f: $(tr '\000' ' ' < "$f")"; done
kv /sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq /sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_min_freq /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor /sys/devices/system/cpu/cpu0/cpufreq/scaling_available_frequencies /sys/devices/system/cpu/online
show /proc/uptime
x id

h "[Q4] C library and version"
x getconf GNU_LIBC_VERSION
t "ldd --version"; ldd --version 2>&1 | head -n 3
for f in /lib/libc.so.6 /lib/*/libc.so.6 /usr/lib/*/libc.so.6 /lib/ld-musl-*.so.1; do
	[ -f "$f" ] && { t "$f (run without arguments, prints its version)"; $to "$f" 2>&1 | head -n 3; }
done
x ls -l /lib/libc[.-]* /lib/*/libc[.-]* /lib/libuClibc* /lib/ld-* /lib/*/ld-* /lib/libstdc++* /usr/lib/libstdc++* /usr/lib/*/libstdc++*

h "[Q5] RAM and internal storage"
show /proc/meminfo
x free
show /proc/swaps /proc/partitions /proc/mtd
t "block devices"
for b in /sys/block/*; do
	[ -e "$b" ] || continue
	echo "${b##*/}: $(( $(cat "$b/size" 2>/dev/null || echo 0) / 2048 )) MiB, removable $(cat "$b/removable" 2>/dev/null), read-only $(cat "$b/ro" 2>/dev/null), $(cat "$b/device/vendor" "$b/device/model" "$b/device/type" "$b/device/name" 2>/dev/null | tr '\n' ' ')"
done
t "blkid"
if blkid -c /dev/null >/dev/null 2>&1; then $to blkid -c /dev/null 2>&1; else $to blkid 2>&1; fi
t "fdisk -l"; $to fdisk -l 2>&1 | head -n 150
show /proc/mounts
xt df -k
x ls -l /dev/disk/by-label /dev/disk/by-uuid /dev/disk/by-path

h "[Q6] Display stack (fbdev, DRM, Mali) and SDL version"
x ls -l /dev/fb* /dev/dri /dev/mali* /dev/ump /dev/ion /dev/disp /dev/g2d /dev/cedar_dev /dev/galcore
for fb in /sys/class/graphics/fb*; do
	for a in name mode modes virtual_size bits_per_pixel stride blank; do kv "$fb/$a"; done
done
show /proc/fb
for c in /sys/class/drm/*; do kv "$c/status" "$c/enabled" "$c/modes"; done
x ls /sys/class/drm /sys/class/misc
t "display-related kernel modules"; ls /sys/module 2>&1 | grep -i -E 'mali|drm|disp|sunxi|lima|panfrost|fb|hdmi|ion|ump|g2d'
kv /sys/module/mali/version /sys/module/mali_kbase/version /sys/module/mali/parameters/* /sys/module/mali_kbase/parameters/*
show /proc/modules
t "graphics, sound, input and SDL libraries"
find /lib /usr/lib /usr/local/lib /opt -maxdepth 3 \( -iname '*sdl*' -o -iname '*egl*' -o -iname '*gles*' -o -iname '*mali*' -o -iname '*drm*' -o -iname '*gbm*' -o -iname '*vulkan*' -o -iname 'libgl*' -o -iname '*wayland*' -o -iname 'libx11*' -o -iname '*mesa*' -o -iname '*asound*' -o -iname '*pulse*' -o -iname '*udev*' -o -iname '*evdev*' -o -iname '*freetype*' -o -iname '*png*' -o -iname '*jpeg*' -o -iname '*mpg123*' -o -iname '*flac*' -o -iname '*xml2*' -o -iname 'libz.*' -o -iname '*stdc++*' \) 2>/dev/null | sort | head -n 400 | lsin
for f in $(find /lib /usr/lib /usr/local/lib /opt -maxdepth 3 -type f -name 'libSDL*' 2>/dev/null | head -n 6); do
	t "strings in $f (version and built-in drivers)"
	strs "$f" | grep -E '^[23]\.[0-9]+\.[0-9]+|SDL-[0-9]|SDL\.git|libsdl-org|release-[23]|^(mali|MALI|Mali|kmsdrm|KMSDRM|KMSDRM_LEGACY|x11|wayland|rpi|RPI|vivante|directfb|DirectFB|fbcon|offscreen|dummy|evdev|alsa|pulseaudio|pipewire|dsp|disk|opengles2|opengles|opengl|software)$' | sort -u | head -n 60
done
x sdl2-config --version
x ls -l /lib
x ls -l /usr/lib

h "[Q7] Emulator: binary, version, command line, environment"
for pid in $emus; do
	p=/proc/$pid
	t "process $pid: $(cat "$p/comm" 2>/dev/null)"
	echo "command line: $(tr '\000' ' ' < "$p/cmdline" 2>/dev/null)"
	echo "exe: $(readlink "$p/exe" 2>&1)"
	echo "cwd: $(readlink "$p/cwd" 2>&1)"
	echo "root: $(readlink "$p/root" 2>&1)"
	grep -E '^(Name|State|PPid|Uid|Gid|VmPeak|VmRSS|Threads):' "$p/status" 2>&1
	elf "$p/exe"
	t "open files of $pid"
	ls -l "$p/fd" 2>&1 | sed -n 's/^.* \([0-9][0-9]* -> \)/\1/p'
	t "libraries and files mapped by $pid"
	sed -n 's|^[^/]*/|/|p' "$p/maps" 2>/dev/null | sort -u
	t "environment of $pid (keys and passwords redacted)"
	tr '\000' '\n' < "$p/environ" 2>&1 | redact
	t "version strings in the binary of $pid"
	strs "$p/exe" | grep -i -E '(amiberry|winuae|redquark|retro ?games|thea).*[0-9]|[0-9].*(amiberry|winuae|redquark|thea)|^v?[0-9]+\.[0-9]+\.[0-9]+|version [0-9]|^[A-Z][a-z][a-z] [ 0-9][0-9] 20[0-9][0-9]$' | sort -u | head -n 120
done
t "process list (pid, parent, user id, name)"
for p in /proc/[0-9]*; do
	[ -r "$p/status" ] || continue
	printf '%s %s %s %s\n' "${p#/proc/}" "$(sed -n 's/^PPid:[[:space:]]*//p' "$p/status")" "$(sed -n 's/^Uid:[[:space:]]*\([0-9]*\).*/\1/p' "$p/status")" "$(cat "$p/comm" 2>/dev/null)"
done
t "own environment, inherited from the emulator (keys and passwords redacted)"
env | redact
echo "own process ancestry (pid:name):$ancestry"
t "how the device starts its programs"
x ls -la /etc/init.d
show /etc/inittab
grep -n -i -E 'amiberry|uae|thea|carousel|emu|retro|sdl|/opt/' /etc/inittab /etc/init.d/* /etc/rc.local /etc/profile /etc/profile.d/* 2>/dev/null | head -n 200
for d in / /opt /usr/local /usr/local/bin /root /home /mnt /media /userdata /data /var/lib /usr/share; do [ -d "$d" ] && x ls -la "$d"; done

h "[Q7] Emulator configs and ROMs on internal storage (names and sizes only)"
echo "internal file systems searched:$(echo "$internal" | tr '\n' ' ')"
cfgs=$(echo "$internal" | while IFS= read -r r; do
	[ -n "$r" ] && $to find "$r" -xdev -type f \( -iname '*.uae' -o -iname '*.cfg' -o -iname '*.conf' -o -iname '*.ini' -o -iname '*.rom' -o -iname '*.key' -o -iname 'kick*' -o -iname '*.a500' -o -iname '*.a600' -o -iname '*.a1200' -o -iname '*.a4000' -o -iname '*.cd32*' -o -iname '*.adf' -o -iname '*.hdf' -o -iname '*.lha' -o -iname 'gamecontrollerdb*' -o -iname '*amiberry*' -o -iname '*uae*' -o -iname '*thea*' -o -iname '*redquark*' -o -iname '*carousel*' -o -iname 'whdload*' -o -iname '*.db' -o -iname '*.sqlite' \) 2>/dev/null
done | head -n 1500)
echo "$cfgs" | lsin
t "directories named after the emulator or the device"
echo "$internal" | while IFS= read -r r; do
	[ -n "$r" ] && $to find "$r" -xdev -maxdepth 6 -type d \( -iname '*amiberry*' -o -iname '*uae*' -o -iname '*thea*' -o -iname '*redquark*' -o -iname '*retrogames*' -o -iname 'kickstarts' -o -iname 'whdboot' \) 2>/dev/null
done | head -n 20 | while IFS= read -r d; do t "files in $d (2 levels)"; find "$d" -maxdepth 2 2>/dev/null | head -n 300 | lsin; done

h "[Q7] Contents of the emulator's config files (text only, at most 64 KB each, keys redacted)"
{
	for pid in $emus; do tr '\000' '\n' < "/proc/$pid/cmdline" 2>/dev/null; done
	echo "$cfgs" | grep -i -E '\.(uae|cfg|ini)$|amiberry[^/]*\.conf$|gamecontrollerdb' | grep -i -E 'amiberry|uae|thea|redquark|retro|emu|carousel|/tmp/|/run/|/conf'
} | while IFS= read -r f; do
	case $f in -*=*) f=${f#*=} ;; esac
	case $f in /*) ;; *) continue ;; esac
	case $f in *[Kk]ick*|*.rom|*.key|*.a500|*.a600|*.a1200|*.a4000|*.cd32*|*.adf|*.hdf|*.lha) continue ;; esac
	istext "$f" && [ $(( $(wc -c < "$f") )) -le 65536 ] && echo "$f"
done | sort -u | head -n 25 | while IFS= read -r f; do t "$f"; redact < "$f" | head -n 600; done

h "[Q8] USB stick: partitions, mount options, Workbench images, running programs from the stick"
echo "probe folder: $dir"
echo "stick root (parent of the probe folder): $top"
echo "mount: $stickline"
disk=${stickdev##*/}
disk=${disk%%[0-9]*}
t "partitions of the stick's disk ($disk)"
[ -n "$disk" ] && grep -E " $disk[0-9]*\$" /proc/partitions
kv "/sys/block/$disk/removable" "/sys/block/$disk/device/vendor" "/sys/block/$disk/device/model"
x ls -la "$top"
t "files up to 2 levels below the stick root"
find "$top" -maxdepth 2 2>/dev/null | head -n 600 | lsin
t "large files up to 3 levels deep (possible Workbench images): size and first 16 bytes"
find "$top" -maxdepth 3 -type f -size +10000k 2>/dev/null | head -n 12 | while IFS= read -r f; do
	ls -ld "$f"
	od -A d -c -N 16 "$f" 2>&1 | head -n 1
done
t "exec test: can a program on the stick run directly?"
"$dir/exec-test.sh" 2>&1; echo "(exit $?)"
x ls -l "$dir"

h "[Q15] Kickstart files and the THEA1200 folder on the stick (names and sizes only)"
find "$top/THEA1200" 2>/dev/null | head -n 2000 | lsin

h "[Q10] Per-program settings, Workbench settings, recent items"
t "config files on the stick (4 levels)"
find "$top" -maxdepth 4 -type f \( -iname '*.cfg' -o -iname '*.uae' -o -iname '*.conf' -o -iname '*.ini' -o -iname '*.m3u' \) 2>/dev/null | head -n 300 | lsin
find "$top" -maxdepth 4 -type f \( -iname '*.cfg' -o -iname '*.uae' \) 2>/dev/null | head -n 8 | while IFS= read -r f; do
	istext "$f" && [ $(( $(wc -c < "$f") )) -le 16384 ] && { t "$f"; redact < "$f"; }
done
t "files on internal storage changed in the last 3 days (now: $(date))"
echo "$internal" | while IFS= read -r r; do
	[ -n "$r" ] && $to find "$r" -xdev -type f -mtime -3 2>/dev/null
done | head -n 400 | lsin

h "[Q11] Input devices: keyboard, mouse, gamepad"
show /proc/bus/input/devices /proc/bus/input/handlers
x ls -l /dev/input /dev/input/by-id /dev/input/by-path
t "USB devices (vendor:product, class, maker / product)"
for d in /sys/bus/usb/devices/*; do
	[ -f "$d/idVendor" ] || continue
	echo "${d##*/}: $(cat "$d/idVendor"):$(cat "$d/idProduct") class $(cat "$d/bDeviceClass" 2>/dev/null) $(cat "$d/manufacturer" 2>/dev/null) / $(cat "$d/product" 2>/dev/null)"
done
command -v lsusb >/dev/null 2>&1 && x lsusb

h "[Q12] Audio and network devices"
show /proc/asound/version /proc/asound/cards /proc/asound/pcm /proc/asound/devices
x ls -l /dev/snd
t "network interfaces"
for n in /sys/class/net/*; do
	[ -e "$n" ] || continue
	echo "${n##*/}: state $(cat "$n/operstate" 2>/dev/null), type $(cat "$n/type" 2>/dev/null), $(grep DEVTYPE "$n/uevent" 2>/dev/null)"
done
show /proc/net/dev /proc/net/wireless
x ls /sys/class/bluetooth /sys/class/rfkill

h "Kernel log (parts of Q3, Q5, Q6, Q8, Q11; serial numbers and MAC addresses removed)"
$to dmesg 2>&1 | head -n 4000 | nomac

h "End"
date
sync
{ echo "ARL THEA1200 probe: Linux side finished"; date; } > "$dir/linux-done.txt" 2>&1
sync
