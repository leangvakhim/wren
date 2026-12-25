# Wren memory index

Read this index, then open ONLY the files whose row matches the task. Don't read them all.

| File | Read it when the task is about |
|---|---|
| `status.md` | What's done, what waits for the user, what is unverified, next steps |
| `tests.md` | Which tests cover a feature and the command that runs only those |
| `decisions.md` | Framework, name/logo, secrets, privacy defaults, vendor policy, the user decisions of 2026-11-23 |
| `decisions-accounts-phases.md` | Many accounts per AI and how each CLI isolates one, Phase 2 choices, the phases |
| `core.md` | Sessions, CLI flags + parsers (`providers.rs`), commands, CSP/security, history, pricing |
| `models.md` | Model lists per CLI (`models.rs`), model/effort flags, full model names, your own models + the default for new chats |
| `accounts.md` | AI accounts, profiles, sign-in PTY, GitHub accounts |
| `limits.md` | Limit handling (switch/wait), usage records, Usage window, limit row layout |
| `plan-limits.md` | Plan limits per account (`limits.rs`), meters + warnings, the Claude plan-limits investigation |
| `study-research.md` | Study / Deep research modes |
| `turns-approvals.md` | Stuck turns, Manual / Auto / Plan / Full approvals per CLI, `link.rs` |
| `turns-forms-switching.md` | Question forms, switching AI/account, folder change |
| `background-tasks.md` | Tasks that keep running after their pane is closed, slots, quit guard |
| `code-changes.md` | The block with changed lines, snapshots, undo, Changes tab, open in editor |
| `turns-background.md` | Permission change mid-task, Codex private chats, background turns |
| `turns-pause-edit.md` | Pause / Resume, copy + edit/rewind of messages |
| `chat-steps-attachments.md` | Step groups, image + file attachments, close pane |
| `chat-polish.md` | Message box, notifications, jump to end, resizable sidebar, click outside to close |
| `chat-math-model-menu.md` | KaTeX formulas, model menu (effort slider) |
| `browser.md` | Browser panel, AI browser (MCP), Visualize, Code tab |
| `design-icons.md` | Design mode (runtime, versions), folder icons |
| `new-year-look.md` | New Year look (mockup): decisions, moments, Settings "Look" tab |
| `illustrate.md` | Illustrate skill: images/, size presets + journal rules, exports, Codex image_gen |
| `journal.md` | Journal skill: 9 stages from idea to published paper, `journal/` folder, paywalled papers |
| `skills-memory.md` | Skills menu (combine, custom, Ask first / Plan / Review / Tests / Explain), lean project memory |
| `release.md` | Release setup, updater, Reset Wren, update popup |
| `ci-cd.md` | CI/CD workflows, private source + `wren-releases`, Mac runner |
| `website.md` | Website (wren.leangvakhim.com): build, Nginx, deploy |
| `feedback-server.md` | Feedback button, receiver + inbox server |
| `phone.md` | Phone link: the user's decisions + design notes |
| `phone-build.md` | Phone link first build (crypto, protocol, bridge, phone page, push) |
| `phone-relay.md` | Hosted relay, phone Changes/Files/Previews |
| `phone-2fa.md` | Phone link for everyone, 2FA lock, phone redesign |
| `phone-reconnect.md` | Reconnect a phone with the Wren id |
| `log-2026-11.md`, `log-2026-12.md` | Session history (only when the past of a decision matters) |

The UI window redesigns of 2026-12-07 (Accounts, Settings/Usage/Privacy/Phone/
Feedback, pane header + composer + top bar) are described in `log-2026-12.md`.
`backup/` holds Wren's copy of the old claude.md; the old `claude/` folder was
kept as is (2026-12-12) but is no longer updated.
