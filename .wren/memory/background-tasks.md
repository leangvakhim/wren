# Tasks that keep running without a pane (0.4.0)

User's choice: x on a busy pane closes at once, the task goes on; shown in the sidebar + a top bar button.

- **A background task = its `Pane.svelte` stays mounted, hidden** (`background` prop -> `display:none` + `inert`). So the channel, chat, limits, queue and saving all go on as usual. The native browser view hides by itself (its box has no size).
- `+page.svelte`: `SLOTS = 12` (= `MAX_PANES` in sessions.rs: 4 on screen + 8 behind). `order` = visible slots first, free ones, `background` last; `arrange()` keeps that. `configs` / `order` saved by older versions (4) are padded in `load()`. `mounted = visible + background` is the keyed each.
- `hide` (to the background; with 8 full the oldest finished one makes room, else refused + toast), `reopen` (next to the others, or in place of the active pane when 4 are open), `dismiss`, `leave(slot)` (a busy pane must show another chat: the task goes behind, a free slot takes the place and is returned as `PaneActions`), `setLayout` (fewer panes keeps busy ones), `openChat` (a chat that is open or behind is shown, never loaded twice), `beforeDelete` -> `Pane.discard()`.
- `Pane` tells `onwork({busy, paused, waiting, needs, ask, provider, title, since, now, failed})`. `BackgroundTasks.svelte` = top bar button + list (Allow / Deny only for plain approvals; plans and questions: Reopen). Sidebar gets `tasks` by conversation id. Toasts are in `+page.svelte`.
- Quit guard: `set_running(count)`; window close and the Mac's own Quit item (replaced in `add_feedback_menu`) emit `wren://quit` -> dialog -> `quit_wren`. Dock -> Quit and logging out can't be asked (the system ends the app).
- Phone: `visible()` returns `mounted`, so background tasks are on the phone's home screen too; `room()` decides `canAdd`. "Close" on the phone still stops the task.
