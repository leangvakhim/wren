# Accounts per AI, Phase 2 decisions, phases

Many accounts per provider and how each CLI isolates one; Phase 2 choices; the confirmed phases.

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
