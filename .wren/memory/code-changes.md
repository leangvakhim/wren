# Code changes of each answer (0.4.0)

User's choice: a block under each answer + a Changes tab in the side panel; undo per change / file / answer, ask about lines, open in editor.

- `src-tauri/src/changes.rs`: `changes_begin(cwd)` before every message (sendText waits max 2.5 s) and `changes_end(root, tree)` at turn_done / stop / exit. Snapshots = git trees in a **private bare git folder** per project in `<app_data>/snapshots/` (deleted at every start). It copies the project's index (speed) and points `alternates` at its objects; the project's `.git` is never written (tested). `ls-files -m -o --exclude-standard` -> `update-index` -> `write-tree`; conflict / unusable index -> `read-tree HEAD`.
- No snapshot (= no block): git missing (Mac: also without the command line tools), home folder or `/`, folder without git above 5,000 files / 100 MB. Left out: files > 5 MB, untracked secrets (.env, *.pem, *.key), Wren's own copies (designs/versions, images/versions, images/export).
- Limits for what is saved with the chat: 200 files, 1,500 lines or 100 KB per file, 400 KB per answer (then `big`, no lines, no undo).
- **Undo doesn't use snapshots**: `changes_apply` finds the hunk's lines in the file as it is now (nearest match with context, then less context if unique), so the user's later edits stay. A new file is deleted only if unchanged. CRLF and a missing last line break are kept. Paths are checked to stay inside the root.
- `Msg.role = 'changes'`, `Msg.changes = {root, files, more}`; `hunk.undone` is saved. One block per turn: a second end of the same task (Claude background follow-up) replaces it. Not sent to the phone (it has its own Changes tab).
- Two panes at work in one folder: `changes.ts` `shared()` -> only the files this chat's steps name (`namedIn`).
- The AI hears about undone changes with the next message (`undoNotes`), and gets the selected lines as text (`withRefs`: "About src/a.ts, lines 3-4: ...").
- UI: `ChangeBlock.svelte` (chat + panel), `ChangesPanel.svelte` (tab in `BrowserPanel`, covers the chat when the pane is under 620 px). `open_in_editor` tries code, cursor, windsurf, zed, subl, then the system's editor; `settings.editor` picks one.
