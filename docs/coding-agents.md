# Instructions for coding agents

You implement one task (`Txx`) of the work breakdown in `docs/design/architecture.md` section 9.

## Read

1. `docs/agents.md` (worktree, git, toolchain, machine limits, legal) and `docs/code-style.md` (the user's code style; follow it closely).
2. Section 9 of `docs/design/architecture.md`: the task rules at its top and your task's row.
3. The sections of `docs/design/architecture.md` and `docs/design/architecture-types.md` that describe your types (use `grep -n` to find them), and appendix K (deviations made by earlier tasks).
4. The research documents only where your task row or design section points to them, and then only that section.

Read only what you need. Don't read whole documents that your task doesn't touch.

## Work

- Worktree `/workspace/arl-wt/<task>` on branch `work/<task>` from `origin/main`. Then `export ARL_TASK=<task>; . /workspace/arl-cache/rust/env.sh` (own build folder, see agents.md).
- Change only the files your task owns (section 9 rules). If you need a change elsewhere, don't make it: report it.
- Replace the `todo!()` stubs in your files with the implementation; remove the stub-phase `#![allow(...)]` line and comment from your files.
- Tests are part of the task: fast, no network, no real devices. Use `arl-testkit` builders where they exist.
- Build only your crate: `nice -n 10 cargo check -p <crate>`, `nice -n 10 cargo test -p <crate>`. Run `cargo fmt` on your files and `cargo clippy -p <crate>` before committing; fix what's reasonable.
- Before pushing, `cargo check --workspace` must still pass (other crates may depend on your signatures).
- If you change a public signature, record it in appendix K of `docs/design/architecture-types.md` and fix callers in your own files only.
- Commit as one or a few logical commits: `Txx: <what>`. Rebase on `origin/main`, push to `main`, remove the worktree and your build folder `/workspace/arl-cache/targets/<task>`. Check that the push succeeded (don't pipe `git rebase` or `git push` through `tail`, it hides failures).

## Report

Reply in at most 12 lines: what is done, test results (counts), deviations and signature changes, anything another task must do, anything you could not verify.
