#!/usr/bin/env python3
"""Tests for the THEA1200 probe: icons, the Amiga script and the Linux side.

Run: python3 -m unittest test_probe   (ARL_BUSYBOX=<busybox binary> adds a BusyBox-only run)
"""
import os
import shutil
import subprocess
import tempfile
import unittest

import make_icons

HERE = os.path.dirname(os.path.abspath(__file__))
PROBE = os.path.join(HERE, "ARL-Probe")


class IconTest(unittest.TestCase):
    def test_project_icon_runs_the_script_with_iconx(self):
        icon = make_icons.parse(make_icons.icons()["ARL-Probe/Probe.info"])
        image = icon["images"][0]
        self.assertEqual(icon["type"], make_icons.WBPROJECT)
        self.assertEqual(icon["default_tool"], "C:IconX")
        self.assertTrue(any(entry.startswith("WINDOW=CON:") for entry in icon["tool_types"]))
        self.assertEqual((image["width"], image["height"], image["depth"]), (icon["width"], icon["height"], 2))
        self.assertGreater(len({colour for row in image["pixels"] for colour in row}), 2)

    def test_drawer_icon_opens_a_window(self):
        icon = make_icons.parse(make_icons.icons()["ARL-Probe.info"])
        self.assertEqual(icon["type"], make_icons.WBDRAWER)
        self.assertGreater(icon["window"][2], 0)
        self.assertEqual(icon["drawer_flags"], 1)

    def test_parse_rejects_truncated_icons(self):
        data = make_icons.icons()["ARL-Probe/Probe.info"]
        with self.assertRaises(ValueError):
            make_icons.parse(data[:-3])


class AmigaScriptTest(unittest.TestCase):
    # Internal shell commands and C: commands of a plain Workbench 3.1, plus the shipped tools.
    ALLOWED = {
        "alias", "ask", "cd", "echo", "else", "endcli", "endif", "endshell", "endskip", "failat",
        "fault", "get", "getenv", "if", "lab", "newcli", "newshell", "path", "prompt", "quit",
        "resident", "run", "set", "setenv", "skip", "stack", "unalias", "unset", "unsetenv", "why",
        "assign", "avail", "copy", "cpu", "date", "delete", "eval", "info", "list", "makedir",
        "protect", "requestchoice", "type", "version", "wait", "which",
        "host-run", "host-config", "host-path", "host-info", "host-tools/c/host-path",
    }

    def setUp(self):
        with open(os.path.join(PROBE, "Probe"), "rb") as f:
            self.raw = f.read()

    def test_uses_only_workbench_31_commands(self):
        for line in self.raw.decode("ascii").splitlines():
            line = line.strip()
            if line and not line.startswith(";"):
                self.assertIn(line.split()[0].lower(), self.ALLOWED, line)

    def test_is_ascii_with_unix_line_ends_and_short_lines(self):
        self.assertNotIn(b"\r", self.raw)
        self.assertTrue(self.raw.isascii())
        self.assertLess(max(len(line) for line in self.raw.splitlines()), 255)

    def test_blocks_are_balanced(self):
        words = [line.split()[0].lower() for line in self.raw.decode("ascii").splitlines()
                 if line.strip() and not line.strip().startswith(";")]
        self.assertEqual(words.count("if"), words.count("endif"))


class LinuxSideTest(unittest.TestCase):
    HEADINGS = ("[Q2]", "[Q3]", "[Q4]", "[Q5]", "[Q6]", "[Q7]", "[Q8]", "[Q10]", "[Q11]", "[Q12]", "[Q15]")

    def run_probe(self, command, crlf=False, search=False, path=None):
        """Runs the probe on a fake stick; returns its report. command: the shell as a list."""
        with tempfile.TemporaryDirectory() as root:
            folder = os.path.join(root, "stick", "ARL-Probe")
            shutil.copytree(PROBE, folder)
            os.makedirs(os.path.join(root, "stick", "THEA1200", "Kickstarts"))
            os.makedirs(os.path.join(root, "internal", "amiberry"))
            os.makedirs(os.path.join(root, "elsewhere"))
            with open(os.path.join(root, "internal", "amiberry", "default.uae"), "w") as f:
                f.write("cpu_type=68020\napi_key=secret123\n")
            script = os.path.join(folder, "probe.sh")
            if crlf:
                with open(script, "rb") as f:
                    data = f.read().replace(b"\n", b"\r\n")
                with open(script, "wb") as f:
                    f.write(data)
            if search:
                script = shutil.copy(script, os.path.join(root, "elsewhere", "p.sh"))
            before = self.files(root, folder)
            env = dict(os.environ, ARL_TEST_SECRET_TOKEN="abc",
                       ARL_PROBE_ROOTS=root if search else os.path.join(root, "internal"))
            if path:
                env["PATH"] = path
            args = command + [script] + ([] if search else [os.path.join(folder, "ARL-Probe.id")])
            subprocess.run(args, cwd=os.path.join(root, "elsewhere"), env=env, check=True, timeout=120)
            self.assertEqual(self.files(root, folder), before)
            self.assertTrue(os.path.exists(os.path.join(folder, "linux-done.txt")))
            with open(os.path.join(folder, "linux.txt"), errors="replace") as f:
                return f.read()

    @staticmethod
    def files(root, skip):
        """Every file under root outside skip."""
        found = set()
        for top, dirs, names in os.walk(root):
            dirs[:] = [d for d in dirs if os.path.join(top, d) != skip]
            found.update(os.path.join(top, name) for name in names)
        return found

    def check(self, report):
        for heading in self.HEADINGS:
            self.assertIn(heading, report)
        self.assertIn("ARL_TEST_SECRET_TOKEN=<redacted>", report)
        self.assertIn("api_key=<redacted>", report)
        self.assertNotIn("secret123", report)
        self.assertIn("exec-test: a script on the stick ran directly", report)

    def test_dash(self):
        self.check(self.run_probe(["sh"]))

    def test_bash_posix(self):
        if not shutil.which("bash"):
            self.skipTest("no bash")
        self.check(self.run_probe(["bash", "--posix"]))

    def test_windows_line_ends_and_folder_search(self):
        self.check(self.run_probe(["sh"], crlf=True, search=True))

    def test_busybox_only(self):
        busybox = os.environ.get("ARL_BUSYBOX") or shutil.which("busybox")
        if not busybox:
            self.skipTest("no busybox (set ARL_BUSYBOX)")
        with tempfile.TemporaryDirectory() as applets:
            names = subprocess.run([busybox, "--list"], capture_output=True, text=True, check=True).stdout.split()
            for name in names:
                os.symlink(busybox, os.path.join(applets, name))
            self.check(self.run_probe([busybox, "sh"], crlf=True, path=applets))


if __name__ == "__main__":
    unittest.main()
