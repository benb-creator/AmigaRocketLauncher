o="$(dirname "$0")/arl-probe.txt" #
r() { echo "===== $*"; sh -c "$*" 2>&1; } #
{ #
echo "script: $0" #
r uname -a #
r cat /proc/cpuinfo #
r getconf LONG_BIT #
r getconf GNU_LIBC_VERSION #
r ls -l /lib/ld-linux* #
r head -n 3 /proc/meminfo #
r ls -l /usr/lib/libSDL* /usr/lib/*/libSDL* #
r ls -l /dev/fb0 /dev/mali /dev/mali0 /dev/dri #
r ls /sys/class/net #
r cat /proc/mounts #
r ps #
} > "$o" 2>&1 #
sync #
