# CLAUDE.md

Instructions for Claude Code working on this repo.

## Project

pebl is a Rust TUI (Ratatui + crossterm) that orchestrates Claude Code sessions via a private tmux server, with status from Claude Code hooks. Read `docs/SPEC.md` (v1, shipped), `docs/PRD-v2.md` (what's next) and `docs/ARCHITECTURE.md` (especially "As built") before larger changes. The visual source of truth is the maintainer's Claude Design file `Orchestrator TUI.dc.html`, which is not part of this repo; `cargo run -- preview` and the snapshot tests in `src/ui/screen.rs` show every screen as built.

## Commands

```
cargo build
cargo run -- <args>
cargo test                 # includes insta snapshots of every design screen
cargo insta review         # after an intentional UI change
cargo clippy --all-targets -- -D warnings
cargo fmt
cargo run -- preview       # render a sample screen without tmux
```

Manual end-to-end runs without touching your real `~/.pebl`: set `PEBL_HOME`, `PEBL_SOCK` (keep it short, unix socket paths max ~100 chars) and `PEBL_TMUX_SOCKET`.

## Layout

- `src/app.rs` — the state machine (all keys, ctl commands, hook events). Unit-tested against a fake backend.
- `src/daemon.rs` — socket server + main loop; `src/client.rs` — view panes.
- `src/ui/` — pure renderers of `view::View`; `ui/screen.rs` composes them for snapshots.
- `src/backend/tmux.rs` — every tmux call; also generates `~/.pebl/tmux.conf`.
- `src/status/` — hook → status mapping, `pebl hook`, screen heuristic.
- `src/codex.rs` — Codex sessions (`Session::agent`): launch arguments with per-session hooks (`-c hooks.…`, always `--no-daemon`), project notes as `developer_instructions`, screen heuristic, and tokens, context and errors read from the rollout file. Codex picks its own session id, learned from the first hook.
- `src/hotkey.rs` — macOS summon agent (Swift source embedded) and `pebl summon`.
- `src/ui/mascot.rs` — sidebar mascots from the design (notification line: art + three message rows, one-line compact form); `src/gallery.rs` is `pebl mascots`.
- `pebl adopt` (`App::adopt`, `history::newest_in`) continues a plain `claude` conversation in pebl with `--fork-session`, used by the pebl skill in the separate pebl-skills repo; `src/search.rs` — background index of `~/.claude/projects/*/*.jsonl` (prompts and replies only, read incrementally); `src/diff.rs` + `src/review.rs` — the review popup; `src/notify.rs` — chimes, macOS and ntfy notifications.
- `src/prompts.rs` — saved prompts in `~/.pebl/prompts/*.md` and the `{{clipboard}}` fill; `src/app/saved_prompts.rs` — the ctrl+p picker (a child module of `app`, so it shares the state machine's private state); `src/app/attention.rs` — the ordered "needs you" list behind ctrl+g, the ctrl+y inbox and the mascot's detail lines; `src/project.rs` — per-project settings, read from the repo's `pebl.toml` or the private `~/.pebl/projects/<slug>.toml` (every section reader goes through `project::section`); `src/checks.rs` + `src/app/auto_checks.rs` — checks from a `[checks]` section or detected from package.json, Cargo.toml, go.mod, pytest or a Makefile, run on Stop in a background thread, collected on tick; `src/memory.rs` + `src/app/notes.rs` — project notes (`~/.pebl/memory/` or the repo's `PEBL.md`) passed to claude with `--append-system-prompt-file`; `src/queue.rs` + `src/app/task_queue.rs` — tasks in `State::tasks`, started on tick in worktrees up to `max_parallel`, moved to review once idle with passing checks; best-of-N compare and winner pick; `src/app/reviewer.rs` — `R` starts a read-only reviewer session in the author's folder, its ```review block is saved to `~/.pebl/reviews/<sid>.json` and loaded by the review popup; `src/recipes.rs` + `src/app/recipe_runner.rs` — recipe files and the step runner (a recipe is a queued task with a `plan`; `App::sent` waits for Claude to pick up each prompt before judging a step done); `src/timeline.rs` + `src/app/replay.rs` + `src/timeline_view.rs` — events from hooks in `~/.pebl/timeline/<sid>.jsonl`, per-turn snapshots as `refs/pebl/<sid>/<n>` built with a temporary index (never HEAD or the real index), the `H` popup and restore; `src/popup.rs` — the shared full-screen popup loop used by review and timeline. `src/tips.rs` — Jel's tips, favouring features not used yet (`State::used`); `src/jel.rs` + `src/app/ask_jel.rs` — Ask Jel (alt+a or click the mascot): one-line answers from `claude -p --model haiku` with pebl's help and the live sessions as context, ending in an optional `[do:…]` or `[go:…]` the user can run with enter.
- `src/profile.rs` + `src/profile_menu.rs` — Claude accounts (one `CLAUDE_CONFIG_DIR` each), set up only from the terminal: `pebl login`, the `pebl profile` menu and the first-launch question; the TUI just uses the default account from `profile` in config.toml or a project's own. `src/app/switch_account.rs` — `/switch` inside a session: pebl loads its own plugin (`~/.pebl/claude-plugin`, `--plugin-dir`) with a `/pebl:switch` command, `pebl hook UserPromptSubmit` blocks it before the model and passes the target, and the daemon copies the transcript into the new account's folder and resumes there.
- Split columns: extra Claude panes are joined into the `pebl-ui` window with a one-row `tabs` view pane above them. `App::apply_layout` builds a `backend::Arrangement` and the tmux backend applies it as one layout string (reordering panes first, because tmux assigns layout cells by pane order).

## Releasing

`scripts/release.sh 0.3.0 "what changed"` bumps the version, runs the tests, tags, pushes and publishes a GitHub release. Users see `pebl 0.3.0 is out` in their status bar within a day (the daemon checks the latest release once a day, cached in `~/.pebl/update.json`), and `pebl update` installs that release tag.

## Rules

- Never edit the user's `~/.claude/settings.json`. Hooks are injected per session with `--settings`.
- All tmux calls go through `backend/tmux.rs` and always use the private socket (`-L pebl`). Never touch the user's default tmux server.
- `pebl hook` must be fast, never print to stdout (the one exception: the `/switch` block decision on UserPromptSubmit), and always exit 0. If the socket is unreachable, append to `events.log`.
- No colors outside `ui/theme.rs`. Use theme tokens.
- The UI must render correctly at 80×24. Add an `insta` snapshot test in `ui/screen.rs` for any new screen.
- Tests that touch tmux use a unique temp socket and clean up after themselves.
- No `unwrap()` outside tests; `anyhow` in the binary.
- No code comments of any kind (`//`, `///`, `//!`, `/* */`), including in embedded sources like the Swift agent. CLI help goes in clap `about`/`help` attributes.

## Style

- Look identical to Claude Code / the design: monospace, coral accent, thin borders, no filled backgrounds (except the selected-row tint).
- Keyboard-first. Every action reachable without a mouse.
- Inline prompts (sidebar row or the bar strip), never floating modals.

## Project memory
Before working, read `~/Documents/Obsidian Vault/Projects/pebl/pebl.md`.
When you finish a task, update its "Current state", "Next step" (and the `next_step` property) and "Log" sections.
Write any new notes of your own into `~/Documents/Obsidian Vault/Agent/`, not elsewhere in the vault.
