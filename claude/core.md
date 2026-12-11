# Core architecture

Sessions, providers (CLI flags/parsers), commands, UI shell, security/CSP, models, history, usage/pricing.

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

- Phase 3-5 (2026-11-23 late): `models.rs` (Claude aliases fable/opus/sonnet/haiku with efforts low..max; Codex live catalog from `codex debug models` (visibility=list, supported_reasoning_levels), falling back to `--bundled`; Antigravity `agy models` parsed line by line, with a fallback list). Flags: claude `--model/--effort`; codex `-m` + `-c model_reasoning_effort="x"` + privacy `-c analytics.enabled=false -c feedback.enabled=false`; agy `--model/--effort`. `Manager::set_model` keeps the conversation (kills the process; the next send resumes the session id). `Manager::resume` opens a saved conversation with its session id.

- `history.rs`: conversations stored ONLY locally in `<app_data_dir>/conversations/<id>.json` + `index.json` (0700, atomic writes, id validation). UI saves (debounced) after the user message, session start, turn end and stop.

- Usage: Codex/agy `input_tokens` now EXCLUDE cached tokens (split in the parser). `src/lib/pricing.ts` has the USD/MTok table (OpenAI gpt-6.x/5.6/5.5, Gemini 4 Carbon/Argon/Hydrogen with Dec-1 price change, Gemini 3.8 Flash with Jan-1 change, Claude 5.5 via agy). Claude uses the CLI's own `total_cost_usd`. Footer labels everything an "API-price estimate"; unknown models show "cost unknown".

- UI: `ModelPicker.svelte` (star chip in the composer; popover with models, a custom id field and effort chips), `Sidebar.svelte` (left, toggled by the panel icon at top-left; grouped by folder with collapse; open in the ACTIVE pane; rename/delete with inline confirm), `PrivacyDialog.svelte` (data folder path, what's auto-disabled, training opt-out guide, "Open Antigravity settings" runs agy in the terminal sheet with `/config` instructions), `LoginSheet` `purpose="settings"`.

- Verified in the container: real claude 2.1.330 accepts `--model opus --effort high`; real codex 0.171.0 accepts `-m gpt-6.2-sol -c model_reasoning_effort="high" -c analytics.enabled=false -c feedback.enabled=false`; `codex debug models` lists gpt-6.2-sol/astra, gpt-6.1-sol/terra, gpt-6-sol/luna/astra, gpt-5.6-*, gpt-5.5.

- Full model names (2026-11-24, user request): `ModelInfo` now has `description`, `resolved` (exact model behind an alias) and `is_default`. Claude Code's list comes live from the CLI: control request `{"type":"control_request","request_id":"wren-models","request":{"subtype":"list_models"}}` in stream-json mode (no prompt sent; works signed out; verified on 2.1.331). Each entry has `value` (alias), `resolvedModel`, `displayName`, `description` ("Opus 5.5 · Best for everyday, complex tasks · $4/$20 per Mtok"); Wren shows "Opus 5.5" + the description (prices dropped) + `claude-opus-5-5`. **User chose: keep sending the alias (follow the newest model); the label updates by itself.** The static fallback list (CLI missing) is versioned too. Codex: `display_name` + `description` from `codex debug models`, sorted by `priority` (first = default, shown as "usually …"). Antigravity: `agy models` ids are made readable by `pretty_model_name` ("gemini-3.1-pro-high" -> "Gemini 3.1 Pro (High)"; an effort in the id means no separate effort chips); a second column becomes the description. Picker: name, description, exact id; Default row says "currently Opus 5.5" (Claude) / "usually GPT-6.2-Sol" (Codex); chip shows e.g. "Opus 5.5 (default) · High"; pane header maps the CLI-reported id to the full name; pricing uses the resolved id. 29 Rust tests.
