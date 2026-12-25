# New Year look (mockup, not built yet)

`designs/new-year-look.jsx`, 2026-12-25. The user's answers: decorate today's window (no new layout); midnight + amber;
the wren launches fireworks, wears a hat, flies a banner at midnight and sits on a light string; calm while working with
big moments only; countdown + task-finished burst; on by date (Dec 25 to Jan 3; user 2026-12-25: count from today, not from Dec 31) with a one-click off button and a Settings switch.
Not chosen: "Your year with Wren" card, festive empty pane.

- Night sky = top bar, sidebar and the gaps (both themes); panes stay plain sheets. Dark theme shifts to midnight blue.
- Top bar: 10 bulbs + 3 wrens in the free space, chip on the real clock, "2027 in 6 days 13 h" -> "2 h 13 min" on the last day -> seconds in the last minute, with x to hide (toast + Undo).
- Last 10 seconds: chip turns amber, one bulb lights per second. Midnight: 13 s over the window (each peck lights a rocket,
  sparks write 2027, then a wren flies the banner); Esc or "Back to work" ends it, tasks keep running, focus stays where it was.
- Task done: one short burst in the pane that finished. Start: the logo pecks and sparks draw a wren in the active pane; clicking the logo repeats it.
- Settings: a new "Look" tab (theme + New Year look / Midnight show / Firework when a task is done).
- Canvas loop runs only while sparks are alive. Reduced motion = still pictures.
- To decide when building: the native browser panel (child webview) sits above the page, so it must step aside during the midnight show.

Check: `node /tmp/wren-pw/new-year.cjs [chromium|webkit]` (design runtime, light + dark, 360-1440 px).
