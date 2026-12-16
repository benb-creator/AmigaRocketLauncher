#!/usr/bin/env bash
# Installs the C compiler for the THEA1200 front end (amiga/, docs/design/thea1200-frontend.md 5.7):
# AmigaPorts' m68k-amigaos-gcc, the prebuilt Linux release, checked by its checksum, under
# <cache>/amiga-gcc/ with <cache>/amiga-gcc/current pointing at it. Nothing is installed system-wide.
# The release's Linux programs need glibc 2.38; on an older host they are pointed at Debian 13's
# glibc in a folder of their own (with patchelf), which is all they need from the newer glibc.
set -euo pipefail

release=v16.2-rc28
tarball=m68k-amigaos-gcc-16.2-rc28-x86_64-linux.tar.xz
sha256=2aebb27d4f31ce25b6cbbc2dd82a1184b69898cfa18ea1bce807bd7e352003ea
patchelf=0.19.3
patchelf_sha256=38861b171079e440b25ac86483284f690d0ee7921dba98b0c8fe04a9b0a11667

root=${ARL_CACHE:-/workspace/arl-cache}/amiga-gcc
dir=$root/${release#v}
mkdir -p "$root/dl"

# fetch URL FILE SHA256: downloads FILE unless it is there with that checksum.
fetch() {
    if [ -f "$2" ] && echo "$3  $2" | sha256sum -c --quiet - 2>/dev/null; then
        return
    fi
    curl -fsSL --max-time 900 -o "$2.part" "$1"
    echo "$3  $2.part" | sha256sum -c --quiet -
    mv "$2.part" "$2"
}

if [ ! -e "$dir/bin/m68k-amigaos-gcc" ]; then
    fetch "https://github.com/AmigaPorts/m68k-amigaos-gcc/releases/download/$release/$tarball" "$root/dl/$tarball" "$sha256"
    rm -rf "$dir.part" && mkdir "$dir.part"
    tar xJf "$root/dl/$tarball" -C "$dir.part" --strip-components=1
    mv "$dir.part" "$dir"
fi
ln -sfn "$(basename "$dir")" "$root/current"

if ! "$dir/bin/m68k-amigaos-gcc" --version >/dev/null 2>&1; then
    host=$root/host
    debian=https://deb.debian.org/debian
    curl -fsSL --max-time 60 -o "$root/dl/Release" "$debian/dists/trixie/Release"
    packages_sha256=$(sed -n '/^SHA256:/,$p' "$root/dl/Release" | awk '$3 == "main/binary-amd64/Packages.xz" {print $1}')
    fetch "$debian/dists/trixie/main/binary-amd64/Packages.xz" "$root/dl/Packages.xz" "$packages_sha256"
    read -r deb deb_sha256 < <(xz -dc "$root/dl/Packages.xz" | awk '/^Package: /{p = $2 == "libc6"} p && /^Filename:/{f = $2} p && /^SHA256:/{print f, $2; exit}')
    fetch "$debian/$deb" "$root/dl/$(basename "$deb")" "$deb_sha256"
    fetch "https://github.com/NixOS/patchelf/releases/download/$patchelf/patchelf-$patchelf-x86_64.tar.gz" \
        "$root/dl/patchelf-$patchelf-x86_64.tar.gz" "$patchelf_sha256"
    rm -rf "$host" && mkdir -p "$host/glibc" "$host/patchelf"
    tar xzf "$root/dl/patchelf-$patchelf-x86_64.tar.gz" -C "$host/patchelf"
    (cd "$host/glibc" && ar x "$root/dl/$(basename "$deb")" data.tar.xz && tar xJf data.tar.xz && rm data.tar.xz)
    lib=$host/glibc/usr/lib/x86_64-linux-gnu
    for f in "$dir"/bin/* "$dir"/libexec/gcc/m68k-amigaos/*/*; do
        # grep without -q: an early exit would break objdump's pipe, which pipefail counts as failure.
        [ -f "$f" ] && [ ! -L "$f" ] && objdump -T "$f" 2>/dev/null | grep 'GLIBC_2\.3[89]' >/dev/null || continue
        if ! readelf -l "$f" | grep INTERP >/dev/null; then
            "$host/patchelf/bin/patchelf" --set-rpath "$lib" "$f"
        else
            "$host/patchelf/bin/patchelf" --set-interpreter "$lib/ld-linux-x86-64.so.2" --set-rpath "$lib" "$f"
        fi
    done
fi

"$root/current/bin/m68k-amigaos-gcc" --version | head -n 1
