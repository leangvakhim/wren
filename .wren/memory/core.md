# Core architecture

Sessions, providers (CLI flags/parsers), commands, UI shell, security/CSP, history, usage/pricing.

- `src-tauri/src/events.rs`: `UiEvent`, the single event format the UI understands.

- `src-tauri/src/providers.rs`: per-CLI launch args, env and JSON parsers:
  - Claude: `claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages --permission-mode <m>` (Full = `--dangerously-skip-permissions`). Long-lived; stdin message `{"type":"user","message":{"role":"user","content":[{"type":"text","text":...}]}}`. Resume = `--resume <session_id>`.
  - Antigravity: `agy --input-format stream-json --output-format stream-json --mode <default|plan|auto>` (Full = `--dangerously-skip-permissions`). Long-lived; stdin `{"event":"user","message":{"content":...}}`. Resume = `--conversation <id>`. Usage is cumulative per session, so the parser computes the difference.
  - Codex: (superseded 2026-11-24, see "Manual / Auto approvals") was one process per turn with `codex exec --json`; now `codex app-server` JSON-RPC, one process per conversation.
  - Privacy env for Claude: CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC, DISABLE_TELEMETRY, DISABLE_ERROR_REPORTING, CLAUDE_CODE_DISABLE_FEEDBACK_SURVEY = 1.

- `src-tauri/src/sessions.rs`: `Manager` with at most 4 panes. Handles spawn, stdin writer task, stdout parser task, stderr log task and exit watcher. A generation counter ignores stale processes. Unix uses a process group so Stop kills child commands (killpg); Windows uses `taskkill /T` and CREATE_NO_WINDOW. `search_path()` builds PATH from the login shell plus common install directories, because GUI apps on macOS don't inherit the shell PATH.

- `src-tauri/src/lib.rs`: commands `open_pane`, `update_pane`, `send_message`, `new_conversation`, `stop_pane`, `close_pane`, `detect_clis`. Kills all CLIs on exit.

- UI: `src/routes/+page.svelte` (top bar: 1-4 layout and Light/Dark/System; state in localStorage `wren.state.v1`), `src/lib/Pane.svelte` (chat, tool cards, `\new`, Stop, New, folder picker, permission, usage footer), `src/lib/markdown.ts` (marked + DOMPurify; strips img/style/iframe...), `src/lib/theme.ts`, `src/lib/Logo.svelte` (Perch).

- Security: strict CSP in tauri.conf.json; capabilities = core:default, core:window:allow-set-theme, dialog:allow-open only; no web fonts or remote loads; links in answers are blocked from navigating.

- Icons generated from `app-icon.svg` (Perch) with `npx tauri icon app-icon.png`.

- Verified with real CLIs in the build container: `claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages --permission-mode default` is accepted and the parser handled real events. `codex exec --json --skip-git-repo-check --sandbox read-only resume <id> <prompt>` parses fine. CODEX_HOME must exist (Wren creates it). codex exec reads stdin when not a TTY (Wren gives it /dev/null).

- `history.rs`: conversations stored ONLY locally in `<app_data_dir>/conversations/<id>.json` + `index.json` (0700, atomic writes, id validation). UI saves (debounced) after the user message, session start, turn end and stop.

- Usage: Codex/agy `input_tokens` now EXCLUDE cached tokens (split in the parser). `src/lib/pricing.ts` has the USD/MTok table (OpenAI gpt-6.x/5.6/5.5, Gemini 4 Carbon/Argon/Hydrogen with Dec-1 price change, Gemini 3.8 Flash with Jan-1 change, Claude 5.5 via agy). Claude uses the CLI's own `total_cost_usd`. Footer labels everything an "API-price estimate"; unknown models show "cost unknown".

- UI: `ModelPicker.svelte` (star chip in the composer; popover with models, a custom id field and effort chips), `Sidebar.svelte` (left, toggled by the panel icon at top-left; grouped by folder with collapse; open in the ACTIVE pane; rename/delete with inline confirm), `PrivacyDialog.svelte` (data folder path, what's auto-disabled, training opt-out guide, "Open Antigravity settings" runs agy in the terminal sheet with `/config` instructions), `LoginSheet` `purpose="settings"`.
