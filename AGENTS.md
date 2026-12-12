# AGENTS.md — Wren project memory

The user's rules and the must-know rules are below. Everything else lives in
`.wren/memory/`: Read .wren/memory/index.md first, then only the files the task
needs.

## Ground rules (from the user)

- `AGENTS-local.md` is the user's task list. **Never edit it** except to append
  the word `done` to a task once it is fully completed.
- A task marked `suspend` must be skipped until the user removes the mark.
- **Ask the user at least 5 questions before implementing** any task (rule set
  2026-12-11), so the work matches what they need. Use clickable forms
  (AskUserQuestion, at most 4 questions per form, so use 2 or more forms). Ask
  about things that change the result (scope, behaviour, where it shows, look,
  limits, release), not filler. Wait for the answers, then build.
- **Test only what the work touches** (rule set 2026-12-11, to save tokens):
  - Run only the tests for the files you changed: `cargo test <module>::` or a
    test name, the Playwright script for the changed screen, `relay` tests only
    if `relay/` changed, `limits.test.ts` only if `limits.ts` changed, the
    Python receiver tests only if `website/feedback/` changed.
  - Don't run the whole `cargo test`, every Playwright script, or the real-CLI /
    end-to-end tests (`WREN_*` env tests) unless the work is about them.
  - A compile check of the side you changed is fine (Rust: `cargo clippy`;
    app UI: `npm run check`; phone: `npm run check:phone`). Pipe long output
    through `tail` / `grep` so only problems show.
  - CI runs the full suite on every push, so it remains the safety net.
- **Clean up after every task** (rule set 2026-12-12, the disk filled up
  before):
  - Stop every process the task started: cargo/rustc, `tauri dev`, `vite`,
    `/tmp/wren-pw` servers, Playwright browsers, local relay, fake-wren.
    **Never** stop the installed Wren (`/Applications/Wren.app`) or the
    `claude`/`codex`/`agy` processes it runs (those are the user's panes).
  - Delete build/test output: `cargo clean` in `src-tauri/` (whole target) and
    in `relay/` if it has a target; `build/`, `.svelte-kit/`, `relay/public/`,
    `website/dist/`; screenshots/traces/logs in `/tmp/wren-pw` (keep its
    `.cjs`/`.js` scripts, `mock.js` and `node_modules`).
  - Keep `node_modules/` everywhere and the runner's `~/actions-runner`.
  - Release tasks: clean only after the release commit is pushed.
  - End with one line, e.g. `Cleaned: target (5.5 GB), stopped vite.`
- Keep the memory up to date at the end of every session:
  - add one line to the newest `.wren/memory/log-YYYY-MM.md` (new month = new file),
  - update `.wren/memory/status.md`,
  - put what was built/decided into the matching topic file (or a new topic
    file, added to `.wren/memory/index.md`). Keep files short; split one that grows
    past ~60 lines.

## Project summary

**Wren** is a lightweight, cross-platform (macOS, Windows, Linux) desktop GUI
that hosts the official AI coding CLIs side by side:

- Claude Code (`claude`)
- OpenAI Codex CLI (`codex`)
- Google Antigravity CLI (`agy`). It replaced Gemini CLI, which Google retired
  in June 2026.

Tauri 2 (Rust) + Svelte 5. Each pane drives one CLI in its headless JSON mode
and shows the events as a chat. Up to 4 panes.

## Must-know rules (learned the hard way)

- **New Tauri command = add it in all three places**: `build.rs`
  (`AppManifest`), `generate_handler!` in `lib.rs`, and the capability file.
  Test `command_lists_match` checks this.
- **Releasing** = add a `## x.y.z` section to `CHANGELOG.md` + bump the 5
  version files (tauri.conf.json, package.json, package-lock.json, Cargo.toml,
  Cargo.lock) in one commit, push. CI tags and publishes. If CI already tagged
  but the release didn't finish, run `release.yml` by hand from that tag.
- Mac builds run on the user's self-hosted runner (`~/actions-runner`); the Mac
  must be on during a release. Never use `node-version: lts/*` in workflows.
- Changelog text may contain `$`: never pass it to `String.replace` as a string.
- Secrets go in the OS keychain, except the phone-link secrets (private 0600
  file). Wren never reads or stores the CLIs' login tokens. No automatic
  account rotation.

Read .wren/memory/index.md first.
