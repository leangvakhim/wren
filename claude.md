# claude.md — Wren project memory

This file is Claude's working memory for the Wren project. It is kept short on
purpose: the details live in the **`claude/` folder**, one file per part of
Wren. Read this file first, then open **only** the `claude/` file(s) that
relate to the task or question (see the index below). Don't read them all.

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
- Keep the memory up to date at the end of every session:
  - add one line to the newest `claude/log-YYYY-MM.md` (new month = new file),
  - update `claude/status.md`,
  - put what was built/decided into the matching topic file (or a new topic
    file, added to the index below). Keep files short; split one that grows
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

## Index of `claude/`

| File | Read it when the question is about |
|---|---|
| `claude/status.md` | What's done, what waits for the user, what is unverified, next steps |
| `claude/decisions.md` | Framework, name/logo, secrets, privacy, vendor policy, accounts per AI, phases |
| `claude/core.md` | Sessions, CLI flags + parsers (`providers.rs`), commands, CSP/security, models, history, pricing |
| `claude/accounts.md` | AI accounts, profiles, sign-in PTY, GitHub accounts |
| `claude/limits.md` | Limit handling (switch/wait), Usage window, plan limits, Study / Deep research modes |
| `claude/turns.md` | Turn lifecycle, approvals, question forms, switching AI/account, folder change, Codex private chats, background turns, pause, edit/rewind |
| `claude/chat.md` | Chat UI: steps, attachments, close pane, message box, notifications, jump to end, KaTeX formulas, model menu, sidebar resize |
| `claude/browser.md` | Browser panel, AI browser (MCP), Visualize, Code tab, Design mode, folder icons |
| `claude/skills-memory.md` | Skills menu (combine, custom, Ask first / Plan / Review / Tests / Explain), lean project memory (`.wren/memory/`, Split bar, targeted tests) |
| `claude/illustrate.md` | Illustrate skill: images/, size presets + journal rules, exports (PNG/TIFF dpi, PDF, SVG), Codex image_gen |
| `claude/release.md` | Release workflow, updater, Reset Wren, update popup, CI/CD, private source + `wren-releases`, Mac runner |
| `claude/servers.md` | Website (wren.leangvakhim.com) and the feedback server |
| `claude/phone.md` | Phone link: first build (crypto, protocol, bridge, phone page, push) |
| `claude/phone-relay.md` | Hosted relay, phone extras, 2FA lock, reconnect with the Wren id |
| `claude/log-2026-11.md`, `claude/log-2026-12.md` | Session history (only when the past of a decision matters) |

The UI window redesigns of 2026-12-07 (Accounts, Settings/Usage/Privacy/Phone/
Feedback, pane header + composer + top bar) are described in
`claude/log-2026-12.md`.
