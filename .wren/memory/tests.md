# Test map

Run only the rows for what you changed. Cargo commands run in `src-tauri/`;
the others run from the repo root. Rust tests sit in a `mod tests` at the end of
each source file, so `cargo test <module>::` runs exactly that file's tests.
CI (`ci.yml`) runs everything on every push; `website.yml` runs the Python tests.

| Feature | Test files | Command that runs only these |
|---|---|---|
| Command lists (build.rs / generate_handler / capability), folder reveal, URL decoding | `src-tauri/src/lib.rs` (3) | `cargo test -- command_lists_match reveal_folder_takes_only_folders percent_decoding` |
| CLI flags, parsers, skills/modes prompts (`providers.rs`) | `providers.rs` (23) | `cargo test providers::` |
| Sessions, turns, approvals, pause, edit/rewind | `sessions.rs` (15; 12 `real_*` need fake APIs, see below) | `cargo test sessions::` |
| Approval / question link state | `link.rs` (4) | `cargo test link::` |
| Switching AI (recap / handoff) | `handoff.rs` (3) | `cargo test handoff::` |
| Models and effort | `models.rs` (5) | `cargo test models::` |
| Your own models (rules) | `src/lib/myModels.test.ts` | `node --experimental-strip-types --no-warnings src/lib/myModels.test.ts` |
| Code changes: snapshots, reasons, limits, undo, paths | `changes.rs` (7, 1 opt-in) | `cargo test changes::` |
| Code changes: rows, counts, two panes in one folder, lines for answers without a block | `src/lib/changes.test.ts` | `node --experimental-strip-types --no-warnings src/lib/changes.test.ts` |
| Saved conversations, usage records | `history.rs` (1) | `cargo test history::` |
| AI accounts | `accounts.rs` (4) | `cargo test accounts::` |
| Sign-in PTY (link finder, real `claude auth login` output) | `login.rs` (3) | `cargo test login::` |
| GitHub accounts | `github.rs` (4; `real_git_…` skips if git/gh missing) | `cargo test github::` |
| Plan limits | `limits.rs` (9) | `cargo test limits::` |
| Limit text + reset time + recap (UI) | `src/lib/limits.test.ts` (24 asserts, one script) | `node --experimental-strip-types --no-warnings src/lib/limits.test.ts` |
| Deep research reports | `reports.rs` (2) | `cargo test reports::` |
| Attachments | `attachments.rs` (3) | `cargo test attachments::` |
| Folder icons | `folders.rs` (2), `icons.rs` (5) | `cargo test folders::` / `cargo test icons::` |
| Browser panel, AI browser, Code tab, design server | `browser.rs` (9) | `cargo test browser::` |
| Design mode / image shelves | `designs.rs` (3) | `cargo test designs::` |
| Illustrate exports | `images.rs` (6) | `cargo test images::` |
| Project changes/files (phone tabs) | `project.rs` (4) | `cargo test project::` |
| Lean project memory | `memory.rs` (4) | `cargo test memory::` |
| Feedback (app side) | `feedback.rs` (4) | `cargo test feedback::` |
| Feedback receiver (server) | `website/feedback/test_wren_feedback.py` (12) | `python3 -m unittest discover -s website/feedback -v` |
| Phone link (Rust) | `remote/crypto.rs` (3), `remote/mod.rs` (9), `remote/push.rs` (3), `remote/store.rs` (4), `remote/twofa.rs` (3) | `cargo test remote::` (or `remote::crypto::` etc.) |
| Relay | `relay/test/core.test.ts` (11) | `npm test --prefix relay` |
| Phone page | no unit tests; `phone/test/e2e-phone.ts` (driven by `real_relay_round_trip`), `phone/test/fake-wren.ts` (manual: `node --experimental-strip-types phone/test/fake-wren.ts <relay base>`) | `npm run check:phone` |
| App UI screens | Playwright scripts with mocked IPC, OUTSIDE the repo in `/tmp/wren-pw` (`journal.cjs` = Journal skill; `models-tasks-changes.cjs` = own models, background tasks, code changes, 56 checks, + its `mock.js`, made 2026-12-25; `changes-notify.cjs` = untracked / nothing changed / badge / notification / waiting, 24 checks; the older ones are gone) | `npm run dev`, then `node /tmp/wren-pw/<screen>.cjs http://localhost:1420/ light` (and `dark`) |

## Opt-in tests (only when the work is about them)

Each returns at once without its env var (20 of the 137 Rust tests).

| What | Command (in `src-tauri/`) |
|---|---|
| Real CLIs, not signed in (limits, model list) | `WREN_REAL_CLI=1 cargo test real_clis` / `WREN_REAL_CLI=1 cargo test real_claude_model_list` |
| Real CLIs against fake APIs (12 `sessions::real_*`) | `WREN_FAKE_API…`, `WREN_FAKE_OPENAI`, `WREN_FAKE_CODEX_HOME`, `WREN_FAKE_EDIT_*`, `WREN_FAKE_DIR`/`WREN_FAKE_LOG` = the fake servers (`/tmp/wren-pw/fake-anthropic.mjs` on :8765, `fake-openai.mjs`); see the "Verified" lines in the `turns-*.md` files |
| Feedback receiver end to end (needs python3) | `WREN_FEEDBACK_E2E=1 cargo test real_receiver` |
| Relay + phone end to end | `WREN_RELAY_E2E=1 cargo test real_relay_round_trip -- --nocapture` |
| Can Wren track this folder, how fast (only reads it) | `WREN_TRACK_DIR=<folder> cargo test track_a_folder -- --nocapture` |
| Tabler icon download | `WREN_REAL_DOWNLOAD=1 cargo test real_tabler_download -- --nocapture` |
| Manual servers / exports | `WREN_DESIGN_DIR=<project> cargo test serve_designs_for_a_while -- --nocapture`; `WREN_LOCK_E2E=<dir> WREN_RELAY_URL=http://localhost:PORT cargo test serve_phone_lock_for_a_while -- --nocapture`; `WREN_EXPORT_SVG=<project>/images/x.svg cargo test export_a_file` |

## Compile checks

Rust `cargo clippy --all-targets -- -D warnings`; app UI `npm run check`; phone
`npm run check:phone`. Pipe through `tail` / `grep`.
