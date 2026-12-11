# Decisions and policy

Framework, name, logo, secrets, privacy, vendor policy, the user's early decisions, accounts per AI, phases.

## Decisions so far

| Topic | Decision |
|---|---|
| Framework | **Tauri 2**: Rust backend plus a web-tech UI (TypeScript + Svelte, tentative). It is a desktop app, not a website. |
| Why Tauri | Small binary, low RAM, Rust memory safety, a capability allowlist for the IPC between the UI and Rust |
| How CLIs run | (Superseded, see User decisions #4.) The Rust backend spawns the **unmodified** CLI in its headless JSON mode, one per pane, with `cwd` set to the chosen folder; the UI renders chat bubbles. |
| Max panes | 4 (layouts for 1, 2, 3 and 4 panes) |
| Name | **Wren** (app id e.g. `com.<user>.wren`) |
| Logo | **Concept A, "Perch"**: a wren with a cocked tail on a `_` cursor, block-cursor eye. Accent `#E39B4B`, ink `#17181C`, light ground `#F6F6F3`, wordmark in Space Grotesk 600 lowercase. Design canvas: https://claude.ai/artifact/Y22Dj3euz3gkJK1VWtwvr7 |
| Secrets | API keys go in the OS keychain (`keyring` crate). Never in `.env` or plain config. The CLIs keep their own login tokens. |
| Privacy defaults | Set `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1` for Claude panes. Find the equivalent telemetry opt-outs for codex and agy (agy has telemetry under `/config`). |

## Policy constraints to respect

- Anthropic does not allow third-party apps to offer Claude.ai login or to
  collect, store or intermediate Claude.ai credentials or session tokens.
  Sign-in must complete through Anthropic's own flow, which means Wren runs the
  official `claude` login and never touches the token.
- Pro/Max limits assume ordinary individual use. **Automatic rotation between
  accounts to get around limits is not something Wren should implement**
  (pending the user's decision on AGENTS-local task 3).
- On Claude subscriptions, `claude -p` / Agent SDK usage draws from a separate
  monthly "Agent SDK credit". Interactive PTY use counts as normal use.
- Prompts and code must reach each vendor's servers for the model to work.
  Wren can only cut *non-essential* traffic and keep *its own* data local.

## User decisions (2026-11-23)

1. **Limit hit (task 3):** NO automatic rotation. When a pane hits its limit,
   Wren shows it and offers a **manual account picker** for that pane. The
   user chooses the account; Wren never switches by itself.
2. **Privacy (tasks 11-12):** **Privacy settings only.** Turn off telemetry,
   error reporting and feedback in every CLI; keep all of Wren's data in local
   app storage; no Wren server; show a guide to each vendor's training
   opt-out. No local-model support.
3. **Sign-in (task 2):** "Add account" creates an isolated profile folder and
   runs that CLI's OWN login flow. Accounts can be saved as "pending" and
   signed in later. Wren never reads or stores tokens.
4. **Pane style:** **Chat bubbles.** Wren drives each CLI in its
   headless/JSON mode and renders the events as a chat. Note: on Claude
   subscriptions, `claude -p` draws from the separate Agent SDK credit
   (the user was told).
5. **Cost (task 7):** show tokens + USD for every account; subscription costs
   are labelled "API-price estimate".
6. **`\new`:** starts a fresh conversation in the ACTIVE pane, keeping the
   same CLI, account and folder (backslash on purpose).
7. **Plan:** confirmed. macOS first, then Windows/Linux via GitHub Actions.
   Start with Phase 1.

## Multiple accounts per provider (user clarification, 2026-11-23)

The user wants **many accounts of each kind**, not one per provider. For
example: 3 Claude Code accounts, 2 Codex accounts and 2 Antigravity accounts.
Phase 2 must model accounts as a list (provider, nickname, email shown after
sign-in, status: pending / signed-in / limit-hit), and each pane picks one
account. The limit-hit picker lists all accounts of that provider. Wren
still never switches by itself.

How each CLI isolates an account (research, 2026-11-23; verify on the Mac):
- **Claude Code:** `CLAUDE_CONFIG_DIR=<wren-data>/accounts/claude/<id>`. Each
  dir has its own login, settings and history. On macOS the Keychain entry is
  per config-dir path (some older reports say a single shared entry, so
  verify). Several Claude accounts can run at the same time in different panes.
- **Codex:** `CODEX_HOME=<wren-data>/accounts/codex/<id>`. The login is stored
  in `auth.json` under CODEX_HOME (or the OS keyring if configured). Several
  can run at the same time.
- **Antigravity CLI:** NO per-directory account isolation. The login is in the
  OS keyring (macOS Keychain service "gemini", account "antigravity"), one
  Google login per machine. Third-party tools override HOME and clear the
  Keychain on switch, which is fragile. Google staff said manual switching is
  fine but switching to bypass quota can trigger abuse flags.
  -> **DECIDED (user):** Wren saves many Antigravity accounts, but only ONE is
  signed in at a time. Switching signs out and opens Google's own sign-in for
  the chosen account. Panes using Antigravity all share the active account.

## Phase 2 decisions (user, 2026-11-23 evening)

- **Sign-in from Wren:** click Sign in on an account and Wren runs the CLI's OWN
  sign-in in a PTY, shows the sign-in **link + Copy button** and a **live
  terminal view** (xterm.js) so a code can be pasted back if the CLI asks.
- **Folder badge:** a chip **inside the message box** (folder icon + name + caret,
  click to change), like Claude Desktop.
- **Default folder:** macOS `~/Desktop`; Windows/Linux the **home folder**. New
  panes (cwd empty) start there automatically.
- **Phase 2 built now**, including multiple accounts per AI.
- AGENTS-local.md task 13 (website wren.leangvakhim.com) was suspended; the
  user removed the mark on 2026-12-02 (see "Website").

## Phases (confirmed)

1. App shell: Perch icon, light/dark/system theme, 1-4 pane layout with chat
   bubbles, folder picker, `\new`, Claude adapter.
2. Accounts and profiles (+ manual account picker on limit).
3. Model and effort selection per provider.
4. Usage and cost panel.
5. Privacy hardening and limit handling.
