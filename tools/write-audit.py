#!/usr/bin/env python3
"""Reads the strace output of tools/write-audit.sh and lists every path that ARL or a program it
started (Amiberry) opened for writing, made, renamed, linked or deleted, by place; then the folders
and files outside the places the user chose that ARL opened or looked for, and what Amiberry read
there. Paths outside the places ARL may use (docs/decisions.md) are flagged; the exit status is 1
when there are any.

Usage: write-audit.py <run folder> <repository>
"""

import os
import re
import sys

run = os.path.abspath(sys.argv[1])
repo = os.path.abspath(sys.argv[2])
home = os.path.join(run, "home")
xdg = os.path.join(run, "xdg")
APP = "amiga-rocket-launcher"

# (name, folder, allowed)
PLACES = [
    ("chosen game folder", os.path.join(home, "Games"), True),
    ("stick with ARL's marker, not picked", os.path.join(run, "volumes", "MARKED"), False),
    ("ARL config", os.path.join(xdg, "config", APP), True),
    ("ARL data", os.path.join(xdg, "data", APP), True),
    ("ARL cache", os.path.join(xdg, "cache", APP), True),
    ("ARL log", os.path.join(xdg, "state", APP), True),
    ("temporary folder (must end empty)", os.path.join(run, "tmp"), True),
    ("runtime folder (must end empty)", os.path.join(run, "runtime"), True),
    ("script screenshots", os.path.join(run, "shots"), True),
    ("ROM folder", os.path.join(home, "ROMs"), False),
    ("the user's ROM files", "/workspace/arl-roms", False),
    ("unchosen sibling folder", os.path.join(home, "Other"), False),
    ("unchosen stick", os.path.join(run, "volumes", "PHOTOS"), False),
    ("home folder", home, False),
]
SYSTEM = ("/dev/", "/proc/", "/sys/")
# Places ARL may read besides those it may write: the chosen ROM folder (read only) with the files
# its links point to, the install tree, the program.
READABLE = [
    os.path.join(home, "ROMs"),
    "/workspace/arl-roms",
    os.path.join(run, "install"),
    os.path.join(repo, "assets"),
    "/workspace/arl-cache/amiberry",
    "/workspace/arl-cache/targets",
]
# Looked at by SDL and the C library on any system; the sticks' mount points, as the list of
# volumes gives them.
SPARE = ("/", run, "/dev", "/proc", "/sys", "/.flatpak-info", os.path.join(run, "volumes"),
         os.path.join(run, "volumes", "MARKED"), os.path.join(run, "volumes", "PHOTOS"))
# Not chosen, though inside ARL's data folder: a ROM folder of its own.
DATA_ROMS = os.path.join(xdg, "data", APP, "roms")
# Shared libraries, fonts, locale and device files of the system.
LIBRARIES = ("/usr/", "/lib", "/etc/", "/proc/", "/sys/", "/dev/", "/run/", "/bin/", "/sbin/",
             "/var/", "/tmp/.X11-unix", "/opt/")

LINE = re.compile(r"^(\d+) +(\w+)\((.*)\) += (.*)$")
UNFINISHED = re.compile(r"^(\d+) +(.*) <unfinished \.\.\.>$")
RESUMED = re.compile(r"^(\d+) +<\.\.\. \w+ resumed>(.*)$")
FD = re.compile(r"^(?:AT_FDCWD|-?\d+)<(.*)>$")
WRITE_FLAGS = ("O_WRONLY", "O_RDWR", "O_CREAT", "O_TRUNC")


def split_args(text):
    """The top-level arguments of a call, respecting strings, braces, brackets and fd paths."""
    parts, depth, current, quoted, escaped = [], 0, [], False, False
    for char in text:
        if quoted:
            current.append(char)
            if escaped:
                escaped = False
            elif char == "\\":
                escaped = True
            elif char == '"':
                quoted = False
            continue
        if char == '"':
            quoted = True
        elif char in "{[<":
            depth += 1
        elif char in "}]>":
            depth -= 1
        elif char == "," and depth == 0:
            parts.append("".join(current).strip())
            current = []
            continue
        current.append(char)
    parts.append("".join(current).strip())
    return parts


def unquote(text):
    """A path from strace's C string, else None (NULL, an address)."""
    if not text.startswith('"'):
        return None
    body = text[1 : text.rfind('"')]
    raw = bytearray()
    index = 0
    while index < len(body):
        char = body[index]
        if char == "\\" and index + 1 < len(body):
            following = body[index + 1]
            if following == "x":
                raw.append(int(body[index + 2 : index + 4], 16))
                index += 4
                continue
            if following.isdigit():
                end = index + 1
                while end < len(body) and end < index + 4 and body[end].isdigit():
                    end += 1
                raw.append(int(body[index + 1 : end], 8))
                index = end
                continue
            raw.extend({"n": b"\n", "t": b"\t", "r": b"\r"}.get(following, following.encode()))
            index += 2
            continue
        raw.extend(char.encode())
        index += 1
    return raw.decode("utf-8", "replace")


class Process:
    def __init__(self, cwd, exe):
        self.cwd, self.exe = cwd, exe


processes = {}
lines = {}
writes = {}  # path -> {"ops": set, "exes": set, "failed": set}
reads = {}  # path -> {(exe, "open" | "opendir" | "look"), ...}


def process(pid, parent=None):
    if pid not in processes:
        base = processes.get(parent) or Process(run, "arl")
        processes[pid] = Process(base.cwd, base.exe)
    return processes[pid]


def resolve(proc, directory, path):
    if path is None:
        return None
    if not path.startswith("/"):
        match = FD.match(directory) if directory else None
        path = os.path.join(match.group(1) if match else proc.cwd, path)
    return os.path.normpath(path)


def note(path, op, proc, ok, error):
    if path is None:
        return
    entry = writes.setdefault(path, {"ops": set(), "exes": set(), "failed": set()})
    if ok:
        entry["ops"].add(op)
        entry["exes"].add(proc.exe)
    elif not error.startswith("EEXIST"):
        entry["failed"].add(f"{op} {error.split(' ')[0]}")


def trace_lines():
    for name in sorted(os.listdir(run)):
        if name.startswith("trace") and name.endswith(".txt"):
            with open(os.path.join(run, name), encoding="utf-8", errors="replace") as trace:
                yield from trace


for raw in trace_lines():
    raw = raw.rstrip("\n")
    unfinished = UNFINISHED.match(raw)
    if unfinished:
        lines[unfinished.group(1)] = unfinished.group(2)
        continue
    resumed = RESUMED.match(raw)
    if resumed:
        raw = f"{resumed.group(1)} {lines.pop(resumed.group(1), '')}{resumed.group(2)}"
    match = LINE.match(raw)
    if not match:
        continue
    pid, call, args, result = match.groups()
    proc = process(pid)
    ok = not result.startswith("-1")
    error = result.split(" ", 1)[1] if not ok and " " in result else ""
    fdcwd = re.search(r"AT_FDCWD<([^>]*)>", args)
    if fdcwd:
        proc.cwd = fdcwd.group(1)
    parts = split_args(args)
    if call in ("clone", "clone3", "fork", "vfork") and ok:
        child = result.split(" ")[0]
        if child.isdigit():
            process(child, pid)
    elif call == "execve" and ok:
        proc.exe = os.path.basename(unquote(parts[0]) or proc.exe)
    elif call == "chdir" and ok:
        proc.cwd = resolve(proc, None, unquote(parts[0]))
    elif call == "fchdir" and ok:
        target = FD.match(parts[0])
        if target:
            proc.cwd = target.group(1)
    elif call in ("open", "creat", "openat", "openat2"):
        at = call.startswith("openat")
        flags = parts[2] if at else parts[1] if len(parts) > 1 else ""
        path = resolve(proc, parts[0] if at else None, unquote(parts[1 if at else 0]))
        if call == "creat" or any(flag in flags for flag in WRITE_FLAGS):
            op = "create" if "O_CREAT" in flags or call == "creat" else "write"
            note(path, op, proc, ok, error)
        elif path:
            kind = "opendir" if "O_DIRECTORY" in flags else "open"
            reads.setdefault(path, set()).add((proc.exe, kind if ok else "look"))
    elif call in ("stat", "lstat", "newfstatat", "statx", "access", "faccessat", "faccessat2",
                  "readlink", "readlinkat"):
        at = call.endswith("at") or call in ("statx", "faccessat2")
        if len(parts) > (1 if at else 0):
            path = resolve(proc, parts[0] if at else None, unquote(parts[1 if at else 0]))
            if path:
                reads.setdefault(path, set()).add((proc.exe, "look"))
    elif call in ("mkdir", "rmdir", "unlink", "truncate", "chmod"):
        note(resolve(proc, None, unquote(parts[0])), call, proc, ok, error)
    elif call in ("mkdirat", "unlinkat", "fchmodat"):
        op = {"mkdirat": "mkdir", "fchmodat": "chmod"}.get(call, call)
        if call == "unlinkat":
            op = "rmdir" if "AT_REMOVEDIR" in args else "unlink"
        note(resolve(proc, parts[0], unquote(parts[1])), op, proc, ok, error)
    elif call == "rename":
        note(resolve(proc, None, unquote(parts[0])), "rename from", proc, ok, error)
        note(resolve(proc, None, unquote(parts[1])), "rename to", proc, ok, error)
    elif call in ("renameat", "renameat2"):
        note(resolve(proc, parts[0], unquote(parts[1])), "rename from", proc, ok, error)
        note(resolve(proc, parts[2], unquote(parts[3])), "rename to", proc, ok, error)
    elif call in ("link", "symlink"):
        note(resolve(proc, None, unquote(parts[1])), call, proc, ok, error)
    elif call == "symlinkat":
        note(resolve(proc, parts[1], unquote(parts[2])), "symlink", proc, ok, error)
    elif call == "linkat":
        note(resolve(proc, parts[2], unquote(parts[3])), "link", proc, ok, error)
    elif call == "ftruncate":
        target = FD.match(parts[0])
        if target:
            note(os.path.normpath(target.group(1)), "truncate", proc, ok, error)
    elif call == "bind":
        socket = re.search(r'sun_path=("(?:[^"\\]|\\.)*")', args)
        if socket:
            note(resolve(proc, None, unquote(socket.group(1))), "socket", proc, ok, error)


def place_of(path):
    for name, folder, allowed in PLACES:
        if path == folder or path.startswith(folder + "/"):
            return name, allowed
    return "elsewhere", False


report = {}
for path, entry in sorted(writes.items()):
    if path.startswith(SYSTEM) or path in ("/dev", "/proc", "/sys"):
        continue
    if not entry["ops"] and not entry["failed"]:
        continue
    name, allowed = place_of(path)
    report.setdefault((allowed, name), []).append((path, entry))

violations = 0
for (allowed, name), entries in sorted(report.items(), key=lambda item: (item[0][0], item[0][1])):
    done = [item for item in entries if item[1]["ops"]]
    tried = [item for item in entries if not item[1]["ops"]]
    flag = "ok" if allowed else "VIOLATION"
    if not allowed:
        violations += len(done)
    print(f"\n== {flag}: {name} ({len(done)} written, {len(tried)} only tried)")
    for path, entry in done + tried:
        ops = ", ".join(sorted(entry["ops"])) or "-"
        failed = f"  [failed: {', '.join(sorted(entry['failed']))}]" if entry["failed"] else ""
        print(f"  {path.replace(run, '<run>')}  {ops}  ({', '.join(sorted(entry['exes'])) or '-'}){failed}")

def inside(path, folders):
    return any(path == folder or path.startswith(folder + "/") for folder in folders)


# What ARL opened or looked for outside the places it may use, and what Amiberry read there. An
# ancestor of a place ARL uses is looked at on the way to it.
used = [folder for _, folder, allowed in PLACES if allowed] + READABLE
for title, programs in (("ARL", lambda exe: exe == "arl"), ("Amiberry", lambda exe: exe != "arl")):
    found = {}
    for path, accesses in sorted(reads.items()):
        kinds = sorted({kind for exe, kind in accesses if programs(exe)})
        if not kinds or not path.startswith("/") or path.startswith(LIBRARIES) or path in SPARE:
            continue
        if inside(path, used) and not inside(path, [DATA_ROMS]):
            continue
        if any(folder.startswith(path + "/") for folder in used):
            continue
        name, _ = place_of(path)
        if inside(path, [DATA_ROMS]):
            name = "ARL's own ROM folder (not chosen)"
        found.setdefault(name, []).append((path, kinds))
    for name, entries in sorted(found.items()):
        flag = "VIOLATION" if title == "ARL" else "Amiberry"
        if title == "ARL":
            violations += len(entries)
        print(f"\n== {flag}: {title} read or looked for: {name} ({len(entries)})")
        for path, kinds in entries:
            print(f"  {path.replace(run, '<run>')}  {', '.join(kinds)}")

left = []
for name in ("tmp", "runtime"):
    for folder, _, files in os.walk(os.path.join(run, name)):
        left.extend(os.path.join(folder, file) for file in files)
if left:
    violations += len(left)
    print("\n== VIOLATION: left in temporary folders")
    for path in left:
        print(f"  {path.replace(run, '<run>')}")

print(f"\n{violations} violation(s)")
sys.exit(1 if violations else 0)
