# Rules for all agents

Every agent working on this project reads this file first.

## Repository

- Main clone: `/workspace/amiga-rocket-launcher` (branch `main`). Do not work in it directly.
- GitHub: `benb-creator/AmigaRocketLauncher`, default branch `main`. Pushing works through the credential helper in the repo config (`gh auth git-credential`).
- Each agent works in its own worktree:
  `git -C /workspace/amiga-rocket-launcher worktree add /workspace/arl-wt/<agent-name> -b work/<agent-name> origin/main`
  (run `git -C /workspace/amiga-rocket-launcher fetch origin` first).
- Commit every task result and every bug fix as its own commit. No commits for small doc-only changes; do commit results of large research tasks.
- Commit messages: a short summary line, a blank line, then what and why. Never mention Claude, Anthropic, AI or agents in commits, code, comments or docs, and never add `Co-Authored-By` or "Generated with" lines.
- To publish: `git fetch origin && git rebase origin/main`, then `git push origin HEAD:main`. If the push is rejected because main moved, fetch, rebase and push again. Never force-push, never rewrite pushed commits.
- Other agents push to `main` in parallel. Keep your changes within the files your task owns, so rebases stay trivial.
- When done, remove your worktree: `git -C /workspace/amiga-rocket-launcher worktree remove /workspace/arl-wt/<agent-name>`.

## Machine and network

- The machine is shared with other sessions. Don't run more than one heavy process (compiler, bundler, test suite) at a time; use `nice -n 10` for builds and tests.
- Tests must be fast (unit tests in seconds). End-to-end tests only when the task asks for them.
- Keep large downloads out of the repo. Put caches and temporary files under `/workspace/arl-cache/` (shared, gitignored, not in the repo).
- Be gentle with web servers: no parallel crawling, at most about 1 request per second per host, cache what you fetched.
- archive.org's search API can be slow (use `curl --max-time 60`). lemonamiga.com answers 403 to curl. If a site is unreachable, say in your result what you could not verify.
- Web search: load the WebSearch tool with ToolSearch (`select:WebSearch`). Fetch pages with `curl -sL` (or the web-fetch agent, if available to you).

## Rust toolchain

- The project is written in Rust (see `docs/decisions.md`). Before using cargo: `export ARL_TASK=<your task or agent name>; . /workspace/arl-cache/rust/env.sh`. This gives you your own build folder `/workspace/arl-cache/targets/<task>` (worktrees sharing one target dir overwrite each other's artifacts) and shares compiled dependencies through sccache.
- Use `nice -n 10` for cargo. Use `cargo check -p <crate>` for routine work and `cargo test -p <crate>` for the crate you changed; `cargo check --workspace` once before pushing.
- When you're done, delete your build folder: `rm -rf /workspace/arl-cache/targets/<task>` (disk space is limited).
- CMake is installed in `/workspace/arl-cache/cmake/current` (on PATH via env.sh). You may install other established open-source tools or libraries (e.g. SDL) when your task needs them, only into an ARL-specific folder under `/workspace/arl-cache/<tool>/`, from the project's official release with checksum check. Nothing system-wide.
- C for the THEA1200 front end (`amiga/`): `tools/amiga-toolchain.sh` installs m68k-amigaos-gcc under `/workspace/arl-cache/amiga-gcc/`; `make -C amiga arl` builds it, `make -C amiga test` runs its unit tests on Linux (seconds; also in `tools/check.sh`), `make -C amiga e2e` the local run in Amiberry (`tools/amiga-run.sh`, 25 s, only when a task asks).
- Amiberry 8.5.0 (official x86_64 AppImage, extracted) runs via `/workspace/arl-cache/amiberry/amiberry.sh`. Headless: `SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy` (or `offscreen`). Only for occasional end-to-end tests. Prefer pure-Rust crates; keep heavy dependencies out.
- `tools/write-audit.sh` (by hand, about a minute; strace in `/workspace/arl-cache/strace/current`) runs the release `arl` and Amiberry in a fresh home under strace and flags every write, and every read by ARL, outside the folders the user chose; run it after changes to file writes, scans or Amiberry's paths.

## Legal

- Only legal sources. Never download Kickstart ROMs, commercial games or other copyrighted software from unofficial sources, also not for tests. Test fixtures are synthetic (generated ADF/DMS/ZIP files etc.) or freely distributable files with a clear license.
- The user's own Amiga Forever ROM files are in `/workspace/arl-roms/` (encrypted `AMIROMTYPE1`, with `rom.key`): Kickstart 1.1 NTSC/PAL, 1.3, 3.0 (A1200, A4000), 3.1 (A600, A1200, A4000, CD32), and some boot/CD32 FMV ROMs. Use them only locally for tests; never commit, copy into the repo, upload or publish them.
- Open-source code (e.g. Amiberry) may be read. Don't copy GPL code into this project's source.

## Results

- Research results go to `docs/research/<topic>.md`, design results to `docs/design/`.
- Write facts with their source URL. Where something could not be verified, write "not verified" instead of guessing.
- Be concise. Tables and lists over prose. Put recommendations in their own section at the end.
