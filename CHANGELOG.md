# Changelog

What's new in each version of Wren. The release workflow copies the section
for the version being released to the top of the GitHub release notes, Wren
shows it in the update window ("What's new"), and the website
(wren.leangvakhim.com/releases/) lists every section. Add the section in the
same commit that bumps the version (CI refuses to release without it), in
this shape:

    ## 1.2.3

    **Short title.** One sentence about the release.

    ### New
    - **Name of the feature**: what it does.

    ### Improved
    - ...

    ### Fixed
    - ...

Leave out the groups a release doesn't need. The website takes the title and
sentence from the bold first line, and the date from the GitHub release.

## 0.4.2

**You always see what an answer changed, or why Wren can't show it.** In larger
folders without git, the block with the changed lines was missing and nothing
told you.

### New
- **"3 files changed" badge** at the top of a pane when an answer changed files
  and you haven't seen them yet. Click it to go there. The notification when a
  task finishes says it too.
- **No tracked files changed**: a small line when the AI ran commands or edits
  but no file is different.

### Improved
- **Much larger folders without git are tracked**: up to 50,000 files or 2 GB
  (it was 5,000 files or 100 MB). Files above 5 MB don't count any more.
- **The first message in a large folder waits until Wren is ready** (15 seconds
  at most), so no early change is missed.

### Fixed
- **A missing block is never silent**: when Wren can't track an answer, a note
  under it says why and what you can do.
- With two chats at work in one folder, files that a chat's steps don't name
  were left out without a word. Their names are listed now.

## 0.4.1

**Journal: a research partner from the first idea to a published paper.** A new
skill that finds related work, checks whether an idea is really new, and helps
you test, write and submit it.

### New
- **Journal skill** (Skills → Journal, or type `/journal`): works in 9 stages:
  topic, search, reading, gaps, novelty, experiments, writing, submission and
  review. It stops for your decision after each one, and continues from
  `journal/status.md` in a new chat.
- **Open and paywalled papers**: it saves and reads the open ones. For the
  others it gives you the links; you download them with your own access into
  `journal/papers/`. It waits only for the few papers that could decide whether
  your idea is new.
- **Novelty check**: each idea comes with the closest existing papers, the exact
  difference, what would prove it wrong, and a small experiment before you
  spend months on it.
- **Writing help**: drafts one section at a time in your journal's template,
  from verified results and papers only, and marks what is missing.
- Works with Claude Code, Codex and Antigravity. It uses more of your plan than
  a normal chat.

## 0.4.0

**Your own models, tasks that keep running, and every code change in view.** Add
a new model once and use it everywhere, close a pane without stopping its task,
and see (and undo) the exact lines each answer changed.

### New
- **Add a model by its id**: model menu → Add a model, for example
  `claude-opus-5-6`. Wren reads the name, copies the effort levels from the
  older version (you can change them) and keeps the model for every chat. It
  takes the place of the older version, and chats that used that one continue
  with the new one. Add as many as you like.
- **Use for new chats**: choose the model and effort every new chat starts
  with, for each AI. You don't have to pick it again in each chat.
- **Settings → Models**: edit, sort and remove your models. Removing one brings
  the older version back.
- **Tasks keep running when you close their pane**: the × no longer stops the
  task. The sidebar shows its time, and a button in the top bar lists all
  background tasks with Reopen, Stop, and Allow / Deny when one needs your
  approval. The same happens when you open another chat, start a new one or
  show fewer panes while a task runs. Up to 8 tasks can run this way.
- **Code changes**: under each answer, a block lists the files it changed.
  "Show all code" shows or hides every changed line. Undo (and redo) one
  change, one file or the whole answer; your own later edits stay. Works for
  Claude Code, Codex and Antigravity, also for files changed by commands. It
  needs git on your computer, and never writes to your project's git history.
- **Ask about lines**: click or drag over the line numbers, then ask the AI
  about exactly those lines.
- **Open in my editor**: opens the file at the changed line in VS Code, Cursor,
  Windsurf, Zed, Sublime Text or your text editor (Settings → General).
- **Changes tab in the side panel**: every change of the chat, answer by
  answer, with next and previous.

### Improved
- Wren asks before it quits while tasks are still running.
- Clicking a chat that is already open in a pane goes to that pane.
- The phone also shows tasks that run in the background, and your own models.

### Fixed
- A chat deleted right after a change could come back in the sidebar.

## 0.3.8

**Fewer tokens, more skills.** Projects keep their notes in small files the AI
reads only when needed, tests run only for what changed, and skills can now be
combined, written by you, and include five new ones.

### New
- **Lean project memory** (on by default; Settings → General → Saving tokens):
  the AIs keep project notes in small topic files in `.wren/memory/` (an index,
  one file per part or phase, status, a monthly log and a test map) and open
  only the ones a task needs. CLAUDE.md and AGENTS.md become short pointers.
  New projects get the starter files with the first message.
- **Targeted tests**: the AIs keep tests in small files per feature and run
  only the tests for what they changed, using the test map. The full suite
  runs only when you ask, for wide changes, or before a release.
- **Split for existing projects**: a project with one big CLAUDE.md /
  AGENTS.md, or very long test files, shows a "Save tokens" bar once. Split
  backs up the memory files, then the AI moves everything into small files
  (and, if ticked, splits the long test files without changing what they
  check, and runs them to show they still pass). Not now / Never hide it.
- **Ask me first** skill (`/ask`): before it starts, the AI asks you at least
  5 questions as clickable forms, then builds what you answered. Works with
  Claude Code, Codex and Antigravity.
- **Plan first**, **Code review**, **Write tests** and **Explain code** skills.
- **Your own skills**: Skills menu → New skill. Give it a name and
  instructions; it shows in the menu and the `/` list. Edit or delete it any time.

### Improved
- **Combine skills**: turn on as many skills as you like in one pane (for
  example Ask me first + Design + Code review). The chip shows the first one
  and how many more.
- The phone shows every skill that is on.

## 0.3.7

**Illustrate: images for papers, posters and more.** A new skill makes
graphical abstracts, figures, posters, illustrations and icons, and exports
them ready to submit.

### New
- **Illustrate skill** (Skills menu or `/illustrate`): describe the image,
  attach the paper, data or a style image, or name a folder in the project.
  The AI writes the image to `images/` and it opens in the browser panel. Text,
  labels and arrows are drawn as vector art, so every word is spelled right.
  With Codex, pictures inside the image can come from its built-in image
  generator. Claude draws everything as vector art.
- **Sizes**: a size button in the message box with journal graphical
  abstracts (Elsevier, Cell Press, ACS TOC, MDPI), paper figures, posters
  (A0, A1, 48 × 36 in), pages, slides, social posts, icons and a custom size
  in px, mm or inches at 150, 300 or 600 dpi. Journal sizes come with the
  journal's rules and its AI-image policy. They start with AI-painted pictures
  off, because several publishers don't allow them.
- **Exports**: after each answer Wren keeps a version of every image (‹ › in
  the panel, Restore) and exports it to `images/export/` as PNG and TIFF with
  the right dpi stored in the file, a vector PDF and an editable SVG with its
  pictures built in. **Export** and **Show in Finder** sit in the panel's bar.

## 0.3.6

**Formulas that read like a textbook, and a cleaner model menu.** Wren now
draws the maths in answers, and picking a model looks like the sidebar.

### New
- **Formulas**: `$…$`, `$$…$$`, `\(…\)` and `\[…\]` in answers, plan cards
  and question forms are drawn with KaTeX, which ships inside Wren and works
  offline. Wide formulas scroll sideways in their own box, **Copy LaTeX**
  copies a formula as written, and a formula with a mistake shows its source
  and the reason. Prices like "$5 and $10" stay plain text. Works on the
  phone page too.

### Improved
- **Model menu**: a search box, models in folding groups (Codex by version,
  Antigravity by family), Default pinned on top with the model it means right
  now, and one line per model like the chat list.
- **Effort slider**: drag or use the arrow keys from Auto to Max; each level
  says what it means ("thinks more, a bit slower"). The model chip shows the
  level as small bars.

### Fixed
- Subscripts and `*` inside formulas no longer turn into italics or vanish
  (`\mathrm{LIS}_{i,b}` used to show as `\mathrm{LIS}{i,b}`).

## 0.3.5

**Get back into Wren from your phone after clearing it.** A phone that forgot
Wren (cleared website data, a removed Home Screen app, a new browser) no longer
needs a new pairing code from the computer.

### New
- **Reconnect with your Wren id**: on the phone's start screen, type your Wren
  id (`WREN-XXXX-XXXX-XXXX-XXXX`) or your Wren's name, then your authenticator
  code or Face ID. Then pick which paired phone it is (it keeps that phone's
  name and notification settings) or add it as a new one.
- **Wren name**: each Wren gets a readable name like `amber-falcon-42`. Rename
  it in Wren → Phone → Connection; nobody else can have the same name.
- **Authenticator code for every phone**: the first phone sets it up right
  after scanning the pairing code ("Add to authenticator app" opens Google or
  Microsoft Authenticator on the same phone). Phones paired before are asked
  once.
- **Face ID next time**: after the code, a phone can set up Face ID or
  fingerprint to come back without typing (also in the phone's Settings).
- The phone's Settings show your Wren id and name, ready to copy.

### Improved
- **Safety**: the phone checks that the computer it reaches really owns the
  Wren id. After 5 wrong codes there's a 15-minute wait; after 10 wrong codes in
  a day, reconnecting with the Wren id turns off until you turn it back on in
  Wren → Phone → Extra checks. Your computer (and your other phones) get a
  notification each time a phone reconnects.
- The authenticator code can't be turned off any more; "Set up again…"
  replaces it.

## 0.3.4

**A calmer Wren, even with 3 or 4 panes.** The top of each pane, the message
box, the top bar and the sidebar are redesigned so nothing gets crowded.

### New
- **Skills menu**: Study, Deep research, Design and Visualize have their own
  Skills button next to the paperclip, with search and groups (Learn,
  Research, Build), ready for more skills. The active skill shows as one chip
  with ×.
- **Type `/` for skills**: `/design`, `/study`, `/research` or `/visualize`
  at the start of the message box picks the skill (↑↓ and Enter).
- **⋯ menu on each pane**: rename the conversation, refresh plan limits, show
  the project folder in Finder / Explorer, copy the conversation as Markdown.
- **Search your chats** in the sidebar (⌘K / Ctrl+K), and a + on each folder
  starts a new chat there.

### Improved
- **Pane header**: one chip holds the AI, the account and the GitHub account;
  the permission is a small badge (Auto in amber, Full access in red); then
  Browser, New, ⋯ and ×. As a pane gets narrower it shrinks step by step and
  never wraps.
- **Browser menu**: the browser panel and "let the AI use a browser" are
  together under the globe.
- **Message box**: the paperclip only attaches files; while the AI works,
  Send turns into Stop with Pause next to it.
- **Empty pane**: a short question, three ideas to start from and quick links
  to the skills.
- **Top bar**: icon buttons; Accounts shows your AIs; Settings, Privacy and
  the theme are in the ⚙ menu.
- **Sidebar**: one line per chat with a dot in the AI's colour, and P1–P4 on
  chats that are open in a pane.
- In a narrow window the panes stack instead of squeezing side by side.

### Fixed
- A conversation renamed in the sidebar kept its old title the next time the
  pane saved it.

## 0.3.3

**Every window, cleaner.** Settings, Usage, Privacy, Phone and Feedback get the
same calm layout as Accounts.

### Improved
- **Settings** has tabs: General, Notifications, Privacy, Start & updates,
  Feedback and Reset Wren. Choices are cards, checkboxes are on/off switches,
  and Reset shows plainly what is deleted, signed out and kept.
- **Usage** has tabs: Overview (totals and the daily chart, with the time
  range at the top), Plan limits, Breakdown (one table: by AI, account, model
  or folder) and Daily. "How to read this" moved behind the ⓘ.
- **Privacy** has tabs: On this computer (with Copy and Show for Wren's data
  folder), Turned off (what Wren switches off in each AI, and the one switch
  Antigravity needs) and Model training (where to turn it off on each site).
- **Phone** has tabs: Connection, Pair a phone (the code with numbered steps
  and a countdown), Paired phones (Rename, Reset Face ID and Remove in a ⋯
  menu) and Extra checks. Keep awake now saves as soon as you switch it.
- **Feedback** comes in two short steps: what it's about and your message,
  then screenshots, email and the technical info (folded, with its own
  switch). ⌘Enter goes to the next step and sends.
- Usage's "Open /usage" opens Antigravity's quota screen directly.

## 0.3.2

**A cleaner Accounts window.** Less text, one thing per row, and your AIs in
tabs.

### Improved
- **Accounts, redesigned**: Claude Code, Codex, Antigravity and GitHub each
  have their own tab on the left, with a count and a dot when an account
  needs a look (amber: not signed in or near a limit, red: almost out).
- **One button per account**: only "Sign in" (or "Switch to this" for
  Antigravity) shows when needed. Check sign-in, Refresh limits, Sign in
  again, Rename and Remove are in the ⋯ menu. Double-click a name to rename
  it; Remove asks inside the row first.
- **Slim limit meters**: "Session" and "Week" with their percentage; hover
  for the reset time. Amber at 80%, red at 95%.
- **Add account** opens a small panel: give it a name and sign in, or use
  this computer's login. Empty tabs and AIs that aren't installed show a
  short guide with the install command and a Copy button.
- The explanations moved behind an ⓘ next to each AI's name.
- Wren's "no account" and limit banners in a pane now open Accounts on that
  AI's tab.

## 0.3.1

**Resizable sidebar.** Make the conversation list as wide as you like, and
close windows by clicking beside them.

### New
- **Resize the sidebar**: drag its right edge to make it anywhere from 200 to
  480 px wide. Wren remembers the width. Double-click the edge to go back to
  the normal width, or drag it far to the left to hide the sidebar.

### Improved
- **Click beside a window to close it**: Feedback, Usage, Privacy, Phone,
  Accounts, Settings and the update window now close when you click the dimmed
  area around them, just like the × button. They stay open while something is
  running in them (a sign-in, sending feedback, an update download, a phone
  pairing code).

## 0.3.0

**Wren on your phone.** Use Wren from anywhere through a web page on your
phone, no app to install, end-to-end encrypted through remote.wren.leangvakhim.com.

### New
- **Phone link ready to use, for everyone**: Wren's Phone window uses Wren's own
  relay at remote.wren.leangvakhim.com. Nothing to type: click Turn on, scan the
  pairing code, and chat with your open panes, answer approvals and questions,
  and start tasks from your phone. Each Wren gets its own private place on the
  relay, so friends and family can use it too, each with only their own computer.
- **Extra checks (optional)**: ask new phones for the code from your
  authenticator app (Google Authenticator, Microsoft Authenticator…), and lock
  Wren on the phone with Face ID or fingerprint when it opens and after 5
  minutes away. If Face ID fails, use the code or allow the phone on the computer.
- **Light / Dark on the phone**: Settings → Appearance: System, Light or Dark.
- **Changes on the phone**: see which files changed since the last commit, with
  a colored diff for each. In folders without git, the files the AI edited in
  the chat.
- **Files on the phone**: browse the pane's project folder and read files and
  pictures (read-only; hidden files like .env and key files are never shown).
- **Previews on the phone**: open the visuals and designs the AI made, in a
  sealed view that can't reach your phone's data or the internet.
- **Open Wren when I log in**: a new setting, so after a restart Wren and the
  phone link come back by themselves.

### Improved
- **When the computer is away**: the phone says your computer is asleep or Wren
  is closed, and when it was last seen, instead of only "Reconnecting".
- **Large files reach the phone**: answers bigger than one message are sent in parts.
- **Phone screens redesigned**: long chat titles and folder names wrap instead
  of being cut off, saved chats are grouped by day with a search box, and Pause
  and Stop in a chat are compact buttons so the title has room.
- The relay address can't be changed any more, and there's no access key.
  Phones paired with an older version of Wren have to be paired again.

## 0.2.9

**Send feedback.** Tell the maker of Wren what works, what doesn't, and what
you'd like next, right from the app.

### New
- **Feedback button**: in the top bar, in Settings, under Help in the macOS
  menu bar, and on the phone page. Choose Bug, Idea or Something else, rate
  Wren from 😞 to 😄, write a message, add screenshots (paste or drop them) and,
  if you'd like a reply, your email.
- **You see what's sent**: the form lists the technical info it adds (Wren,
  system and AI tool versions) and you can untick it. Your chats, folders,
  accounts and logins are never included.

## 0.2.8

**New home for downloads.** Wren's downloads and updates now come from
github.com/leangvakhim/wren-releases.

### Improved
- **Updates from the new download page**: Wren now looks for updates in
  leangvakhim/wren-releases, where every version (old and new) can be
  downloaded. Nothing changes for you: updates keep arriving as before.

## 0.2.7

**Checked releases.** Every new version is now tested on macOS, Windows and
Linux before it reaches you.

### Improved
- **Checked before release**: each new version is built and tested
  automatically on macOS, Windows and Linux, and only published when all
  four builds succeeded. Updates then arrive as soon as they're ready.
- **Clearer release notes**: each version now has a short title, and its
  changes are grouped into New, Improved and Fixed, here in the update
  window and on GitHub.

## 0.2.6

**Design mode.** Ask for a screen, a web page, a dashboard or a component, and
get one working file next to the chat.

### New
- **Design mode**: a new **Design** item in the + menu. Ask for a screen,
  a web page, a dashboard or a component and the AI designs it the way
  Claude's artifacts do: one working file in your project's `designs/`
  folder that opens by itself in the browser panel next to the chat.
- **HTML or React**: the AI picks a plain HTML page or a React component.
  React designs can use Tailwind CSS, Lucide icons and Recharts charts,
  which come with Wren, so designs work offline and nothing loads from the
  internet.
- **Every version kept**: after each answer Wren saves a version of every
  design that changed (`designs/versions/<name>/`). Step through them with
  ‹ › in the browser panel and press **Restore** to make an older one the
  design again (nothing is lost; the AI is told with your next message).

### Improved
- **A design guide built in**: the AI is asked for real typography, a
  deliberate palette, light and dark themes, layouts from phone to desktop
  width, keyboard use and believable content, not the generic "AI look".
- **Edit the code yourself**: the Code tab shows and edits React designs
  too (`.jsx` / `.tsx`), with colours.

## 0.2.5

**Jump to the end.** A round ↓ button brings you back to the newest output.

### New
- **Jump to the end**: scroll up in a chat and a round ↓ button appears just
  above the message box. Click it to go back to the end; while the AI is
  still working, Wren then keeps following the new output until you scroll
  up again.
- **"New below" dot**: the button shows an amber dot when new output came in
  below you (it pulses while the AI is working).

### Improved
- **On the phone too**: the phone page has the same button.

### Fixed
- Following new output while you're at the end of a chat works again on the
  phone page.

## 0.2.4

**Copy and edit your messages.** Edit any message you sent and continue from
there, with a real rewind.

### New
- **Copy your messages**: a copy icon under every message you sent puts
  the exact text you typed on the clipboard.
- **Edit your messages**: the pencil icon next to it turns your message
  into a text box right where it is. Enter sends, Esc cancels, and you can
  remove attached files. Everything after that message is removed (Wren
  asks first when later messages would go) and the AI continues as if you
  had sent the edited text there. Edited messages show "Edited".
- **From your phone**: Copy and Edit in the phone chat too, with the
  option to keep the attached files.

### Improved
- **Works while Wren is busy**: editing during a task stops it and
  continues from your edited message.
- **A real rewind**: Claude Code and Codex go back in their own saved
  conversation, so they no longer remember what came after. Antigravity
  can't go back, so Wren starts it again with a recap of the chat before
  your edit. Files the AI changed are not undone.

## 0.2.3

**Pause and Resume.** Freeze the AI and its commands exactly where they are.

### New
- **Pause and Resume**: a **Pause** button next to Stop freezes the AI and
  every command it started (tests, installs…) exactly where they are.
  **Resume** goes on from the same spot. While paused the bird stands still
  and the header shows how long the pause has lasted; "Worked for…" doesn't
  count the paused time.
- **Shortcuts**: ⌘P pauses / resumes the pane you're in, ⌘⇧P all panes
  (Ctrl+P / Ctrl+Shift+P on Windows and Linux). With several panes working,
  **Pause all / Resume all** appears in the top bar.
- **Write while paused**: messages you send during a pause are **queued**
  and go out when the task finishes. **Edit** puts a queued message back in
  the message box.
- **From your phone**: Pause / Resume in the phone chat too, and messages
  sent there during a pause are queued the same way.

### Improved
- **Long pauses**: there is no time limit. If the AI's connection drops
  during a long pause, Wren asks it once to continue the task. A
  notification reminds you after 10 minutes paused (when Wren is in the
  back).

## 0.2.2

**The code behind a page.** Preview | Code tabs in the browser panel.

### New
- **See the code behind a page**: the browser panel now has **Preview | Code**
  tabs. Code shows the whole file of the page you're looking at (for
  example a Visualize animation) with colors and line numbers.
- **Copy, Save as… and Show in Finder** above the code. Wrap turns long
  lines on or off.
- **Edit and re-run**: change the code of a page from your project right in
  the Code tab. Wren saves it about a second after you stop typing and the
  preview reloads. If the AI rewrites the file, the new version appears
  there.
- **Web pages too**: for internet pages the Code tab shows their HTML
  source (read-only, fetched again without your cookies).

## 0.2.1

**Thousands of folder icons.** Search 2,148 built-in icons, download thousands
more, or use emoji and your own pictures.

### New
- **Download 5,509 more icons** (Tabler) with one click in the picker. Wren
  downloads them once from cdn.jsdelivr.net, checks them and keeps them on
  this computer. Nothing is downloaded unless you click.
- **Emoji as folder icons**: search by name, or paste any emoji.
- **Your own pictures as icons**: add a logo or any picture (SVG, PNG, JPEG,
  GIF or WebP, up to 1 MB). Wren keeps a copy in its own data folder.

### Improved
- **Many more folder icons**: the icon picker now has 2,148 built-in icons
  (all of Lucide), with a search box and categories. Click the icon next to a
  folder in the sidebar.

## 0.2.0

**Wren on your phone.** Approve, answer and start tasks from your phone,
end-to-end encrypted.

### New
- **Phone link**: use Wren from your phone. Watch every pane live, allow or
  deny approvals, answer question forms, send messages with photos or files,
  stop a task, start a new task (AI, account, model, permission, folder) and
  open saved chats, with push notifications when a pane needs you or
  finishes. Pair a phone with a QR code (Phone in the top bar) and allow it on
  the computer. Everything is end-to-end encrypted through a relay you run
  yourself (see relay/README.md); the relay can't read it.
- **Copy button under every answer**: copies the AI's response as Markdown.
- **Folder icons**: give each project folder an icon (code, web, mobile,
  database, AI, lab, physics, biology, data, math, …) and a color. Click the
  icon next to a folder in the sidebar. Wren suggests one from the project's
  files until you choose; it also shows in the message box's folder chip.

### Fixed
- When Claude Code went on by itself (after a background command or a
  sub-agent finished), the pane looked finished and said "Message Claude
  Code" while Claude was still working. The pane now shows it as working,
  with the steps, the timer and Stop.
- Claude Code's cost was counted too high from the second message of a
  conversation onwards (Claude reports a running total; Wren added it up
  again).
- When reading an account's plan limits failed and no numbers were known yet,
  Wren kept asking again in a loop.

## 0.1.10

**Codex chats stay in Wren.** Wren's chats no longer show up in the Codex app.

### Improved
- Codex chats now stay only in Wren: Codex no longer saves them in its own
  history, so they don't show up in the Codex app. If Codex has to start
  again in the middle of a chat, Wren gives it the earlier messages from its
  own copy. Chats from earlier versions stay in Codex's history.

### New
- Settings → Privacy → **Keep Codex chats only in Wren** (on by default).

## 0.1.9

**Notifications.** Know when a pane needs you while Wren is in the background.

### New
- **Notifications**: Wren tells you when a pane needs your approval, asks you
  a question, finishes a task, or stops with a problem (an error or a usage
  limit). They only appear while Wren isn't the window in front, and coming
  back to Wren makes that pane the active one.
- Settings → **Notifications**: turn them on or off, choose which kinds you
  want, play a sound or not, and send a test notification. Each computer
  keeps its own choice.

## 0.1.8

**Update window.** Wren tells you about a new version, with what's new.

### New
- Wren checks for a new version a few seconds after it opens (and every 6
  hours while it stays open) and opens an update window by itself, with
  what's new in that version.

### Improved
- **Later** hides the window until you open Wren again; the **Update
  available** button in the top bar stays.

## 0.1.7

**Change permissions mid-task.** Switch Manual, Auto, Plan or Full access while
a pane works.

### New
- Change Manual / Auto / Plan / Full access while a pane is working.
  Claude Code switches at once; Codex and Antigravity use the new mode for
  the rest of the task where they can, and fully from your next message.

### Improved
- Switching to Auto or Full access allows the approval card that is waiting.
- Answered question forms and approval cards move into the "Worked for…"
  steps, so the chat stays clean. Open the steps to see them again.

## 0.1.6

**Change folder, keep the chat.** Point a pane at another folder without
starting over.

### Improved
- Picking another folder in a pane keeps the conversation. The AI is told
  the project moved, and the chat moves to the new folder in the sidebar.

## 0.1.5

**Browser panel and Visualize.** A real browser next to every chat, and
animated explanations.

### New
- **Browser panel** in every pane: links in answers open right next to the
  chat. Sign-in pages open in your own browser instead.
- **Visualize mode**: the AI explains an idea with an animated page you can
  play, pause and step through. It opens in the panel by itself.
- **A browser for the AI** (off by default): Claude Code and Codex can open
  and use web pages in their own private browser.

## 0.1.4

**GitHub accounts.** Pick a GitHub account per pane.

### New
- Add GitHub accounts with GitHub's own sign-in. Wren never sees the token.
- Pick a GitHub account in each pane's header. `git push` and `git pull` in
  that pane use it, without changing your computer's git settings.

### Improved
- If the GitHub CLI isn't installed, Wren shows how to install it.

## 0.1.3

**Question forms everywhere.** Questions show as forms in every permission
mode.

### Fixed
- Claude Code asked its questions as plain text ("1A, 2B") in Auto and Full
  access. They now show as clickable forms in every mode.

## 0.1.2

**Question forms and smoother chats.** Answer the AI with a click, and switch
AIs without losing the thread.

### New
- **Question forms**: when Claude Code or Codex asks you something, answer
  with buttons and checkboxes. The form folds into a short summary
  afterwards.
- **Switching keeps the conversation**: another account of the same AI
  continues the real session; another AI gets a recap in the same chat.
- **Copy button** on every code block in answers.

### Improved
- The message box grows with your text, up to half the pane.
- Your new message rolls up to the top and the answer comes in below it.
  Long messages you sent fold with **Show more**.

## 0.1.1

**A clean start and updates.** Starts empty, resets in one click, updates
itself.

### New
- **Reset Wren** in Settings removes Wren's data. Your CLIs and their logins
  are not touched.
- **Updates in the app**: an **Update available** button installs a new
  version and restarts Wren.

### Improved
- Wren starts with no accounts. Add your own, or choose **Use this
  computer's login**.

## 0.1.0

**First release.** Claude Code, Codex and Antigravity side by side.

### New
- Up to **four panes**, each running Claude Code, Codex or Antigravity CLI in
  its own folder, as a chat.
- **Many accounts per AI**, each signed in through the CLI's own login. When
  one hits its limit, you pick another; Wren never switches by itself.
- **Manual, Auto, Plan and Full access**, with approval cards in the chat.
- **Model and effort picker** with full model names, **plan limits** for the
  5-hour session and the week, and a **Usage** window with tokens and
  API-price estimates.
- **Attach files** by pasting, dropping or picking them. **Study** and
  **Deep research** modes.
- Conversations saved **only on your computer**, in a sidebar grouped by
  folder. Telemetry turned off in every CLI.
