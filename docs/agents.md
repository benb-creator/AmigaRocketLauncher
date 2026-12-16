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
- Note: archive.org may not be reachable from this machine (connection timeout seen). Use another route if needed, and say in your result what you could not verify.

## Legal

- Only legal sources. Never download Kickstart ROMs, commercial games or other copyrighted software from unofficial sources, also not for tests. Test fixtures are synthetic (generated ADF/DMS/ZIP files etc.) or freely distributable files with a clear license.
- Open-source code (e.g. Amiberry) may be read. Don't copy GPL code into this project's source.

## Results

- Research results go to `docs/research/<topic>.md`, design results to `docs/design/`.
- Write facts with their source URL. Where something could not be verified, write "not verified" instead of guessing.
- Be concise. Tables and lists over prose. Put recommendations in their own section at the end.
