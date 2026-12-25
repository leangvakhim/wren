# Wren

A lightweight desktop GUI for AI coding CLIs: **Claude Code**, **Codex** and
**Antigravity CLI** in up to 4 side-by-side conversations.

Built with **Tauri 2** (Rust backend) and **Svelte 5** (UI). Wren runs the
official, unmodified CLIs on your computer in their headless JSON modes and
shows their output as chat bubbles. It never reads or stores your login tokens.

## Install Wren (for users)

1. **Install the AI CLIs you want to use** (any of them; you sign in later, from Wren):
   - Claude Code: `curl -fsSL https://claude.ai/install.sh | bash`
     (Windows PowerShell: `irm https://claude.ai/install.ps1 | iex`)
   - Codex: `npm install -g @openai/codex` (needs Node.js: <https://nodejs.org>)
   - Antigravity CLI: `curl -fsSL https://antigravity.google/cli/install.sh | bash`
2. **Download Wren** from the latest release:
   <https://github.com/leangvakhim/wren-releases/releases/latest>

   | Your computer | File |
   |---|---|
   | Mac with Apple Silicon (M1 or newer) | `Wren_<version>_aarch64.dmg` |
   | Mac with Intel | `Wren_<version>_x64.dmg` |
   | Windows 10/11 | `Wren_<version>_x64-setup.exe` (or the `.msi`) |
   | Linux, any distro | `Wren_<version>_amd64.AppImage` |
   | Debian / Ubuntu | `Wren_<version>_amd64.deb` |
   | Fedora / openSUSE | `Wren-<version>-1.x86_64.rpm` |

   Not sure which Mac you have? Apple menu → About This Mac: "Chip: Apple M…" = Apple Silicon,
   "Processor: Intel" = Intel.
3. **Install and open it**
   - **macOS**: open the `.dmg` and drag **Wren** into **Applications**. Wren isn't
     notarized by Apple (it's built without a paid Apple Developer ID), so the first time macOS
     says it can't be opened: click **Done**, go to **System Settings → Privacy &
     Security**, scroll down and click **Open Anyway** next to "Wren", then
     **Open Anyway** again. You only do this once.
   - **Windows**: run the setup file. If **"Windows protected your PC"** appears,
     click **More info → Run anyway** (once).
   - **Linux**: AppImage: `chmod +x Wren_*.AppImage && ./Wren_*.AppImage`.
     Debian/Ubuntu: `sudo apt install ./Wren_*.deb`. Fedora: `sudo dnf install ./Wren-*.rpm`.
4. **First start**: Wren starts empty. Click **Accounts**, add an account for an AI
   and click **Sign in** (or **Use this computer's login** if you already signed in to
   that CLI in a terminal). Then pick a project folder with the folder chip in the
   message box and start chatting.

Updates come by themselves: when a new version is out, an **Update available**
button appears in the top bar. Your accounts and conversations stay on your
computer and are kept across updates.

**Remove Wren**: delete the app (macOS: drag it from Applications to the Trash;
Windows: Settings → Apps → Wren → Uninstall). To also remove Wren's accounts list
and conversations first, use **Settings → Reset Wren**. Your CLIs and their own
logins are not touched.

## Build from source

### Prerequisites (macOS)

1. **Xcode Command Line Tools**: `xcode-select --install`
2. **Rust**: <https://rustup.rs> (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`)
3. **Node.js 20+**: <https://nodejs.org> or `brew install node`
4. The CLIs you want to use (you can sign in from inside Wren):
   - Claude Code: `curl -fsSL https://claude.ai/install.sh | bash`
   - Codex: `npm install -g @openai/codex`
   - Antigravity CLI: `curl -fsSL https://antigravity.google/cli/install.sh | bash`

Windows and Linux work too. See the Tauri prerequisites:
<https://tauri.app/start/prerequisites/>.

### Run

```bash
npm install
npm run tauri dev      # opens the Wren window, reloads as you edit
```

### Build an installer

```bash
# Builds also make signed update files, so they need your update key (see "Updates" below):
export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/wren.key)"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="<your key password>"
npm run tauri build    # macOS: .app and .dmg in src-tauri/target/release/bundle/
```

The Mac build is ad-hoc signed (free, no Apple Developer account). On another
Mac, the first launch needs System Settings → Privacy & Security → "Open Anyway".

## CI/CD

| Workflow | Runs on | Does |
|---|---|---|
| `ci.yml` (**CI**) | every push and pull request to `main` that touches the app (not `website/`, `designs/` or `.md` files) | svelte-check (app + phone), UI builds, checks that the committed phone page and design runtime are up to date, JS tests (limits, relay), `cargo clippy -D warnings` + `cargo test` on Linux, `cargo clippy` on macOS and Windows. On `main`, if everything passes and the version is new: tags it and starts the release. |
| `release.yml` | called by CI (or a `v*` tag pushed by hand, or Run workflow) | builds the 4 installers into a draft release in the **public** repo `leangvakhim/wren-releases`, then **publishes** it once all four succeeded and starts the website update |
| `releases-repo.yml` (**Releases repo**) | changes to `release-repo/`, or Run workflow | writes the public repo's README and copies every published release of this repo into it (safe to re-run) |
| `website.yml` | changes to `website/` or `CHANGELOG.md`, the release workflow, or Run workflow | builds the website and uploads it ([website/deploy.md](website/deploy.md)) |

## Releases repo (source private, downloads public)

The source code can stay private: everything people download lives in a
separate **public** repo, <https://github.com/leangvakhim/wren-releases>, which
holds no code. `release.yml` builds here and uploads only the finished files
there; the in-app updater (`tauri.conf.json` → `plugins.updater.endpoints`) and
the website read from there.

One-time setup:

1. **Create the public repo.** GitHub → New repository → name `wren-releases`,
   **Public**, nothing else ticked (no README; the workflow writes it).
2. **Create the token.** GitHub → your picture → Settings → Developer settings →
   Personal access tokens → **Fine-grained tokens** → Generate new token:
   name `wren releases`, expiration 1 year (put a reminder in your calendar),
   Repository access → **Only select repositories** → `wren-releases`,
   Permissions → Repository permissions → **Contents: Read and write**.
   Copy the token.
3. **Store it.** `leangvakhim/wren` → Settings → Secrets and variables →
   Actions → New repository secret: name `RELEASES_TOKEN`, value = the token.
4. **Copy the old releases.** Actions → **Releases repo** → Run workflow (it also
   runs by itself when `release-repo/` changes). It writes the README, copies
   v0.1.1 … v0.2.7 with all their files (about 2 GB, ~10 min) and updates the
   website. Check <https://github.com/leangvakhim/wren-releases/releases>.

When the token expires, releases fail with a 401: make a new one (step 2) and
replace the secret (step 3).

### Moving: copies that still look in this repo

Copies up to 0.2.7 check `leangvakhim/wren`'s latest release for updates. While
this repo is still public, the release workflow also creates a small release
here holding only `latest.json` (links pointing to `wren-releases`), so they
update to a version that knows the new address. So:

1. Release 0.2.8 (or newer) the normal way while this repo is **public**.
2. Wait about 2 weeks: Wren checks for updates at start and every 6 hours.
3. Then make this repo private: Settings → General → Danger Zone → Change
   visibility → Private. From then on the small pointer release is skipped
   by itself. Copies that never updated have to be downloaded again from the
   website once.
4. Build the Mac versions on your Mac (below) and set the variable
   `MAC_RUNNER` = `self-hosted`, so the private repo doesn't use up its free
   Actions minutes.

### Build the Mac versions on your Mac

A private repo gets 2,000 free Actions minutes a month, and GitHub's Mac
runners count 10× (one release ≈ 265 minutes). A **self-hosted runner** on your
own Mac costs no minutes:

1. Make sure Wren builds on the Mac in Terminal (`npm run tauri build`): Xcode
   command line tools, Node and rustup are installed.
2. `leangvakhim/wren` → Settings → Actions → Runners → **New self-hosted
   runner** → macOS, ARM64. Run the shown commands in Terminal (download, then
   `./config.sh --url … --token …`; press Enter to keep the default name and
   labels `self-hosted, macOS, ARM64`). Run them in a Terminal where `node -v`
   and `cargo -V` work: the runner remembers that PATH.
3. Start it in the background, also after a restart: `./svc.sh install` then
   `./svc.sh start` (in the runner folder). It runs while you're logged in.
4. Settings → Secrets and variables → Actions → **Variables** → New repository
   variable: `MAC_RUNNER` = `self-hosted`.

With `MAC_RUNNER` set, both Mac builds of a release run on your Mac (one after
the other, ~10 min each on the first run, faster later because the build folder
is kept), and CI's macOS/Windows compile checks only run when the version goes
up. Linux and Windows still build on GitHub (~35 minutes per release). If the
Mac is asleep, the release waits; after 24 hours GitHub cancels it, and **Re-run
failed jobs** continues. Delete the variable to go back to GitHub's Mac runners.

Only use the self-hosted runner with the PRIVATE repo: on a public repo, other
people's pull requests could run code on your Mac. (CI never sends pull
requests to it.)

## Release for macOS, Windows and Linux

1. Add a `## <version>` section at the top of `CHANGELOG.md` (format at the top
   of that file).
2. Set the new version in the 5 version files: `src-tauri/tauri.conf.json`,
   `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`.
3. Commit and `git push`. That's all:
   - **CI** runs the checks. The version files must agree, and the new version
     needs its CHANGELOG section, or CI stops with a message saying what's missing.
   - When everything passes, CI tags the commit `v<version>` and starts **release**.
   - After the four builds (about 15–25 min) the release is **published** in
     <https://github.com/leangvakhim/wren-releases>:
     installed copies see the update and the website shows the new version.
     If a build fails, the release stays a draft and nothing is published. Fix
     the problem, then use **Re-run failed jobs** on that run.

Don't tag by hand any more (it still works, but CI does it for you). Pushing
commits that don't change the version never releases anything.

Files: macOS `Wren_<v>_aarch64.dmg` / `Wren_<v>_x64.dmg`, Windows
`Wren_<v>_x64-setup.exe` / `.msi`, Linux `.AppImage` / `.deb` / `.rpm`.

## Updates

Installed copies check the latest **published** release in `leangvakhim/wren-releases` (`latest.json`) at
start and every 6 hours. When a newer version exists, an **Update available**
button appears in the top bar: one click downloads, installs and restarts Wren
(accounts and conversations stay). Settings → Updates → Check for updates does it
by hand.

Updates are signed. One-time setup (already done for this repo):

1. `npm run tauri signer generate -- -w ~/.tauri/wren.key`. Keep `wren.key` private
   and backed up: without it, installed copies can't be updated anymore.
2. Put the text of `~/.tauri/wren.key.pub` in `src-tauri/tauri.conf.json` →
   `plugins.updater.pubkey`.
3. GitHub repo → Settings → Secrets and variables → Actions: add
   `TAURI_SIGNING_PRIVATE_KEY` (text of `wren.key`) and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.

Copies up to 0.2.7 look in `leangvakhim/wren` instead (see "Releases repo").

Copies of 0.1.0 have no updater: install 0.1.1 by hand once.

## Website

<https://wren.leangvakhim.com> (home + `/releases/`) is built from `website/src`
by `node website/build.mjs`. The build takes the version, the download links and
the release notes from `CHANGELOG.md` and the latest **published** release in `leangvakhim/wren-releases`.
`.github/workflows/website.yml` uploads it after every change to `website/` or
`CHANGELOG.md`, and after every release. Server setup, secrets and
everyday use: [website/deploy.md](website/deploy.md).

### Feedback inbox

The **Feedback** button (top bar, Settings, macOS Help menu, phone page) posts
to `https://wren.leangvakhim.com/api/feedback`. The receiver,
`website/feedback/wren_feedback.py` (Python standard library only), checks
each message, saves it to a spool on the server and turns it into an issue in
the **private** repo `leangvakhim/wren-feedback` (screenshots are committed
there and linked). It never delivers to a public repo and stores no IP
addresses. Tests: `python3 -m unittest discover -s website/feedback`.
Server setup: [website/deploy.md, Part 9](website/deploy.md#part-9--feedback-inbox).

## Using Wren

- **1 / 2 / 3 / 4** in the top bar sets how many conversations are shown.
- **Accounts** (top bar): add as many accounts per AI as you like and click
  **Sign in**. Wren runs the AI's own sign-in, shows the **link with a Copy
  button**, and a small terminal in case the AI asks you to paste a code.
  Open the link in the browser (or browser profile) of the account you want.
  - Claude Code and Codex accounts each get their own private login folder, so
    several can be used at the same time.
  - Antigravity keeps one Google login per computer: one account is *active*
    at a time; signing in to another makes it the active one.
  - **Use this computer's login** adds the login you already made in a terminal.
- Each pane has its own **AI**, **account**, **project folder** and **permission**.
  The folder is the chip in the message box (click to change). New panes start
  in **~/Desktop** on macOS and your **home folder** on Windows/Linux.
- **Switching account or AI keeps the conversation.** Pick another account or AI in
  the pane's menus (when it isn't working) and the chat simply goes on; a line like
  "Continued with Claude Code · Work" marks the change.
  - *Same AI, another account* (Claude Code, Codex): Wren copies the AI's own saved
    conversation into the other account's private folder and continues it there, so
    the AI remembers everything (files read, commands run). Nothing is sent until you
    write your next message.
  - *Another AI*: it gets a recap of the chat right away (your messages, its answers
    and your answers to its questions) and replies that it's ready. If that AI has no
    account yet, the recap goes with your next message instead.
- If an account hits its usage limit, the pane offers your other accounts:
  **Switch and continue** moves the conversation as above and sends your last
  message again. You choose; Wren never switches between accounts by itself.
- **Questions from the AI** appear as a clickable form: pick an option (or several
  when it says "Choose any"), or type your own answer, then **Submit**. **Skip** lets
  the AI go on without your answers. Afterwards the card shows what you answered.
  Claude Code asks this way often; Codex only in its own planning mode.
- **Permission** (per pane, like Claude Desktop's Manual / Auto). Changing it keeps the conversation.
  - *Manual* (default): before the AI edits files or runs a command, a card appears in the
    chat with **Allow**, **Allow for this chat** and **Deny**. In Plan, Claude asks with
    **Start** / **Keep planning** when its plan is ready. Codex only offers "for this chat"
    for some requests; the button is hidden when it doesn't.
    Antigravity can't ask in this mode, so it refuses instead and the card offers
    **Allow & retry** (your last message again, with Auto for that one turn).
  - *Auto*: the AI's own auto mode decides; safe actions run, risky ones are blocked. Nothing is asked.
  - *Plan*: researches and proposes; changes nothing.
  - *Full access*: edits and runs any command without asking or checking. Use with care.
- **Model & effort**: the star chip in the message box (next to the folder chip)
  picks the model and the effort tier, like Claude Desktop. Every model shows its full name
  and version with a one-line description (e.g. "Opus 5.5", "GPT-6.2-Sol",
  "Gemini 4 Carbon"), read live from each CLI. Claude models follow the newest
  version of their family, so the version shown updates by itself. Changing the model keeps the conversation going.
- **Conversations sidebar** (left, toggle with the panel button at the top left):
  every conversation is saved **only on this computer**, grouped by project
  folder. Click one to open it in the active pane and continue it. Rename or
  delete with the buttons that appear on hover.
- **Usage**: tokens in/out and an **≈ USD estimate** under each pane. Claude Code
  reports its own cost; Codex and Antigravity are estimated from API list prices
  in `src/lib/pricing.ts` (update it when prices change). On subscriptions you
  aren't billed per token, so this is an estimate.
- **When an account runs out of usage** (Settings, the gear icon): Wren can
  *continue in another AI* by itself (with a recap of the conversation, in the
  order you choose) and/or *wait for the reset and continue* (it reads the reset
  time from the message and re-sends your last message; keep Wren open). It
  never rotates between accounts of the same AI on its own.
- **Usage** (top bar): estimated cost and tokens per day (stacked by AI), totals,
  and breakdowns by AI, account, model and project folder, for 7/30/90 days or
  all time, with a "How to read this" explanation. Built from Wren's local
  conversation history only.
- **Privacy** (top bar): what stays local, what Wren turns off automatically,
  and where to switch off model training for each AI.
- **Plan limits** (5-hour and weekly) for each Claude Code and Codex account come
  from the AI's own CLI with its own sign-in (Wren never sees your tokens). See
  them in **Accounts** (bars per account, Refresh), at the bottom of each pane
  (click to refresh) and in **Usage** ("Plan limits right now" and "Daily usage
  per account"). A pane warns you at **80%** and **95%**. Codex also shows
  OpenAI's own token count per day. Antigravity only shows its quota inside agy,
  so **Accounts → Open /usage** opens that screen for you.
- **Study** and **Deep research**: the **+** button in the message box.
  - *Study*: a tutor. It explains step by step, gives hints before answers and
    checks your understanding (Claude Code uses its built-in "Learning" style).
  - *Deep research*: searches the web widely (Claude: web search, fetch and
    parallel sub-agents; Codex: live web search; Antigravity: its own search),
    checks sources and writes a cited report. The report is also saved in the
    project folder under `research/`. It uses more of your plan.
  - *Journal*: a research partner from the first idea to a published paper, in 9
    stages (topic, search, reading, gaps, novelty, experiments, writing,
    submission, review). It waits for your OK after each stage, lists paywalled
    papers with links for you to download into `journal/papers/`, and checks a
    new idea against existing papers and with a small experiment. Its files are
    in `journal/`. It uses more of your plan.
  - *Design*: designs screens, web pages and components like Claude's
    artifacts. Each design is one file in `designs/` (an HTML page, or a React
    component with Tailwind, Lucide icons and Recharts, all bundled with Wren
    and working offline) that opens in the browser panel. Wren keeps a version
    after every answer in `designs/versions/`; use ‹ › and **Restore** in the
    panel to go back. Rebuild the bundled libraries with `npm run build:design`.
  - Turning a mode on or off keeps the conversation. Click the mode chip to turn it off.
- **Files**: paste (⌘V), drop files on the message box, or use **+ → Add files…**.
  Images, PDFs, spreadsheets (CSV, Excel), documents, zips, code and scripts, up to
  100 MB each and 10 per message. Programs and installers are refused. Wren keeps a
  private copy in its own data folder and tells the AI where it is (images and PDFs
  go straight into the message where the AI supports it).
- **Phone** (top bar): use Wren from your phone, from anywhere. See your panes
  live, tap **Allow / Deny** on approvals, answer question forms, send messages
  (with photos or files), press Stop, start a new task (AI, account, model,
  permission, folder) and open saved chats. Push notifications reach the phone
  when a pane needs you or finishes.
  - Nothing to set up: **Turn on** uses Wren's relay (remote.wren.leangvakhim.com,
    fixed). Each Wren proves its own place there with its own key, so every
    person reaches only their own computer. Everything between Wren and the
    phone is end-to-end encrypted; the relay can't read it.
  - Optional extra checks: an **authenticator code** (Google / Microsoft
    Authenticator) when a new phone is paired, and **Face ID / fingerprint** on
    the phone when it opens and after 5 minutes away. Wren on the computer
    checks both.
  - **Show pairing code**, scan it with the phone's camera, tap **Pair**, then
    **Allow** the phone in Wren. Each phone can be renamed or removed later.
  - The phone's **Settings → Appearance**: System, Light or Dark.
  - iPhone: for notifications, add the page to the Home Screen first
    (Share → Add to Home Screen), open it from there, and pair it with
    **Copy link** in Wren (an iPhone keeps Home Screen apps apart from Safari).
  - A paired phone can do everything you can do in Wren, including Full access.
    Keep Wren open; Wren keeps the computer awake while the phone link is on
    (a closed laptop lid still makes it sleep).
- Type `\new` (or press **New**) to start a fresh conversation in that pane.
- **Stop** ends the current task. Your next message continues the conversation.
- **Light / Dark / System** sets the appearance.

## Privacy

- Wren sends nothing to its maker by itself. Its settings and conversation
  history stay in its app data folder on your computer (shown in the Privacy
  window). Only **Feedback** sends something, and only what its form shows: the
  message, the files you add, an optional email and (unless unticked) the Wren,
  system and CLI versions.
- The phone link (off by default) goes through a relay: Wren's own at
  remote.wren.leangvakhim.com. Each Wren has its own key and place there, so no
  one else's Wren or phone can reach yours. Messages are end-to-end encrypted between Wren and your phone; the relay
  only passes them along and stores none of them. It keeps one thing: your
  Wren's readable name (e.g. amber-falcon-42) and which Wren has it, so a phone
  that forgot Wren can find it again. Every phone needs your authenticator
  code (Google / Microsoft Authenticator…) to pair and to come back. Push notifications are encrypted
  for your phone's browser too. On the phone, the pane's project folder can be
  read (Changes, Files, Previews), never written, without hidden or key files.
- Claude Code panes run with telemetry, error reporting and surveys turned off
  (`CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1` and related settings).
- Codex runs with `analytics.enabled=false` and `feedback.enabled=false`.
- Antigravity's telemetry is a one-time switch inside agy (`/config` → Account →
  Enable Telemetry); the Privacy window opens it for you.
- Your prompts and code still go to the AI company you chose, because that is
  where the model runs. Their own data policies apply.

## Notes

- On Claude Pro/Max plans, headless use (`claude -p`, which Wren uses) draws
  from the plan's separate monthly Agent SDK credit, not your interactive limit.
- Cost in USD comes from the CLI where it reports it (Claude Code). On
  subscription plans it is an API-price estimate, not what you are billed.

## Project layout

```
src/                 Svelte UI (routes/+page.svelte = window, lib/Pane.svelte = one conversation,
                     lib/AccountsDialog.svelte + lib/LoginSheet.svelte = accounts & sign-in)
src-tauri/src/
  providers.rs       how each CLI is launched + its JSON events parsed (with tests)
  sessions.rs        up to 4 CLI processes, stop/resume/new (with end-to-end test)
  accounts.rs        accounts per AI, private login folders, status/sign-out (with tests)
  login.rs           sign-in terminal (PTY) + link finder (with tests)
  handoff.rs         moving a conversation to another account of the same AI (with tests)
  link.rs            approval cards and question forms the CLI waits on (with tests)
  limits.rs          plan limits (5-hour / weekly / daily) read from each CLI (with tests)
  reports.rs         Deep research reports saved to <project>/research/ (with tests)
  designs.rs         Versions of <project>/designs/* and images/* kept after each turn (with tests)
  images.rs          Illustrate mode: images/ exports (PNG/TIFF with dpi, PDF, SVG), viewer page (with tests)
  browser.rs         the browser panel + the local server for visuals and designs (with tests)
  models.rs          model + effort lists per AI (with tests)
  history.rs         local conversation history (with tests)
  events.rs          the one event format the UI understands
  remote/            phone link: relay connection, pairing, end-to-end encryption,
                     Web Push, keep-awake (with tests; src/lib/remote.svelte.ts is the UI side)
  lib.rs             Tauri commands
phone/               the phone page (Svelte), built into relay/public with `npm run build:phone`
relay/               the relay (Node; sees only encrypted messages, keeps only Wren names)
design-runtime/      Design mode's renderer (React, Lucide, Recharts, Sucrase), built with
                     `npm run build:design` into src-tauri/design-runtime/ (embedded in the app)
app-icon.svg         the "Perch" logo; regenerate icons with `npx tauri icon app-icon.png`
```

Run the Rust tests with `cd src-tauri && cargo test`, and the usage-limit
tests with `node --experimental-strip-types src/lib/limits.test.ts`.
