# Deploy the Wren website to `wren.leangvakhim.com`

A step-by-step guide for **this** setup. Do the parts in order. Each step shows the command, what you should see, and what to do if it goes wrong.

| | |
|---|---|
| Server | The same Contabo VPS as Sitelet: **Ubuntu 24.04**, IP **`169.58.206.89`**, user **`vakhim`** |
| Address | **`https://wren.leangvakhim.com/`** (home) and **`/releases/`** (every release) |
| DNS | Cloudflare, **DNS only (grey cloud)** to start. The orange proxy is [Part 8](#part-8--later-turn-on-cloudflares-proxy-orange-cloud). |
| HTTPS | Free Let's Encrypt certificate, renewed automatically |
| Files | Static pages (no app, no database) in `/var/www/wren`, served by the Nginx that already serves Sitelet |
| Source | The repo `leangvakhim/wren` (can be private), folder `website/`; downloads come from the public `leangvakhim/wren-releases` |
| Updates | Automatic: GitHub Actions builds the site and uploads it after every change, and when you publish a Wren release |

Time needed: about 30 minutes. Sitelet keeps running the whole time; nothing in this guide changes it.

**How to read this guide**

- 💻 **Mac**: run it in Terminal on your Mac.
- 🖥️ **Server**: run it on the server, after `ssh vakhim@169.58.206.89`.
- **Check the prompt before you paste:** `(base) user@MacBook-Air-7 ~ %` is your **Mac**, `vakhim@vmi…:~$` is the **server**. Type `exit` to go back to the Mac.
- **Never put `sudo` in front of Mac commands.**
- Replace **`YOUR_EMAIL`** with your email everywhere (Let's Encrypt sends certificate warnings there).
- Lines starting with `#` inside a code block are comments. You don't need to type them.

**Progress** (tick as you go):

- [ ] Part 0: checks before you start
- [ ] Part 1: website previewed and pushed to GitHub
- [ ] Part 2: Cloudflare DNS record
- [ ] Part 3: Wren repo cloned on the server
- [ ] Part 4: server set up, HTTPS works
- [ ] Part 5: GitHub secrets and variables
- [ ] Part 6: first deploy, site checked
- [ ] Part 7: (read once) updating the site and releasing Wren
- [ ] Part 8 (later): Cloudflare proxy
- [ ] Part 9: feedback inbox (for Wren's Feedback button)
- [ ] Part 10: phone relay at remote.wren.leangvakhim.com (use Wren from your phone)

---

## What's in the repo

| Path | What it is |
|---|---|
| `website/src/index.html` | The home page (from the design `designs/wren-website.html`) |
| `website/src/releases/index.html` | The release notes page (from `designs/wren-releases.html`) |
| `website/src/404.html`, `favicon.svg`, `robots.txt`, `sitemap.xml` | Not-found page, icon, and files for search engines |
| `website/build.mjs` | Builds `website/dist/`: fills in the latest version, the download links and the release list from `CHANGELOG.md` and GitHub |
| `website/deploy/setup-server.sh` | One-time server setup (Part 4) |
| `website/deploy/nginx/wren-site.conf` | The Nginx site the setup script installs |
| `.github/workflows/website.yml` | Builds and uploads the site (Parts 5–7) and the feedback receiver (Part 9) |
| `website/feedback/wren_feedback.py` | The feedback receiver behind `/api/feedback` (Part 9), with its tests |
| `website/deploy/setup-feedback.sh` | One-time setup of the feedback inbox (Part 9) |
| `website/deploy/systemd/`, `website/deploy/nginx/wren-feedback.conf` | Its service and Nginx address, installed by that script |
| `relay/` | The phone relay (Part 10): passes end-to-end encrypted messages between Wren and your phone, and serves the phone page (`npm run build:phone` builds it into `relay/public`) |
| `website/deploy/setup-relay.sh` | One-time setup of the relay at `remote.wren.leangvakhim.com` (Part 10) |
| `website/deploy/nginx/wren-relay.conf`, `website/deploy/systemd/wren-relay*` | The relay's Nginx site and services, installed by that script |
| `.github/workflows/relay.yml` | Tests the relay and the phone page and uploads them (Part 10) |
| `CHANGELOG.md` | Now also gives each release a title and New / Improved / Fixed groups (format at the top of the file) |

> From now on the real website is `website/src/`. The files in `designs/` stay as drafts. If you change a design in Wren's Design mode, ask for the same change in `website/src/` too, or copy it over.

---

## Part 0 — Before you start

### 0.1 Have these ready

- [ ] 💻 `ssh vakhim@169.58.206.89` logs you in (same as for Sitelet).
- [ ] Access to the **Cloudflare dashboard** for `leangvakhim.com`.
- [ ] Admin access to the GitHub repo **`leangvakhim/wren`** (Settings tab visible).
- [ ] **Node.js** on the Mac (`node -v` shows 18 or newer; you have 22).

### 0.2 🖥️ Check the firewall once

This decides whether the Wren record can start **grey** like Sitelet did.

```bash
ssh vakhim@169.58.206.89
sudo ufw status
exit
```

- ✅ **`80/tcp` and `443/tcp` show `ALLOW` from `Anywhere`**: the normal case. Follow the guide as written.
- ⚠️ **80/443 are allowed only from many Cloudflare addresses** (you did Sitelet's Part 13.6): Let's Encrypt and visitors can't reach a grey record. Then:
  - in Part 2, make the record **orange** (proxied) instead of grey;
  - in Part 4, add `--cloudflare-proxy` to the setup command;
  - check that Cloudflare → **SSL/TLS** → **Overview** is **Full (strict)** (Sitelet's Part 13.1 set it).

---

## Part 1 — 💻 Preview the website and push it to GitHub

### 1.1 Build and look at it on your Mac

```bash
cd ~/Desktop/p/wren
node website/build.mjs
python3 -m http.server 8080 -d website/dist
```

✅ The build prints `Built website/dist: latest 0.2.6 (…), 18 releases, 64 changes.`
Open <http://localhost:8080> and <http://localhost:8080/releases/>. Press `Ctrl+C` in Terminal when you're done.

> `website/dist/` is the built site. It's in `.gitignore`, because GitHub builds it again for every deploy.
>
> `designs/` (the drafts and Wren's saved versions of them) isn't needed for the website. Add it too (`git add designs`) only if you want the drafts in the repo.

### 1.2 Commit and push

```bash
git status                       # lists website/, CHANGELOG.md, .github/, .gitignore, README.md, claude.md (and designs/)
git add website .github CHANGELOG.md .gitignore README.md claude.md
git commit -m "Website for wren.leangvakhim.com, CI/CD"
git push
```

✅ On GitHub → **Actions** → **Website**, a run turns green. Its **Upload to the server** and **Check the live site** steps are grey (skipped). That's expected: uploads stay off until Part 5.

> **CI** runs too (the app checks, about 10–15 minutes). It doesn't release anything, because 0.2.6 is already released. A new release only starts when you bump the version (Part 7.2).

---

## Part 2 — Point `wren.leangvakhim.com` at the server (Cloudflare)

1. Open <https://dash.cloudflare.com> → **leangvakhim.com** → **DNS** → **Records** → **Add record**.
2. Fill it in exactly like this:

   | Field | Value |
   |---|---|
   | Type | `A` |
   | Name | `wren` |
   | IPv4 address | `169.58.206.89` |
   | Proxy status | **OFF**: click the orange cloud so it turns **grey** ("DNS only"). (Orange only if Part 0.2 told you so.) |
   | TTL | Auto |

3. **Save**.

> Don't add an `AAAA` (IPv6) record, same as for Sitelet.
>
> The phone link's relay (`remote.wren.leangvakhim.com`) is a separate, later decision. This guide doesn't need it.

**💻 Check** (after a minute or two):

```bash
dig +short wren.leangvakhim.com
```

✅ Exactly `169.58.206.89` (grey). With an orange record you see `104.x` / `172.x` addresses instead, which is right in that case.
❌ Nothing yet? Wait a few minutes and try again.

---

## Part 3 — 🖥️ Get the Wren repo onto the server

The server only needs the `website/deploy` folder, and the repo can be private, so copy that folder from the Mac instead of cloning:

```bash
# 💻 Mac, in the Wren folder
ssh vakhim@169.58.206.89 'mkdir -p ~/wren/website'
scp -r website/deploy vakhim@169.58.206.89:~/wren/website/
ssh vakhim@169.58.206.89 'ls ~/wren/website/deploy'
```

✅ `nginx  setup-server.sh`

> The server only needs the repo for the setup script and the Nginx file. The website itself arrives from GitHub Actions in Part 6.

---

## Part 4 — 🖥️ Set up the server (once)

Still on the server, as `vakhim`:

```bash
cd ~/wren
sudo bash website/deploy/setup-server.sh wren.leangvakhim.com YOUR_EMAIL
```

(Orange record from Part 0.2? Use `sudo bash website/deploy/setup-server.sh --cloudflare-proxy wren.leangvakhim.com YOUR_EMAIL`.)

It takes about a minute and goes through five steps:

1. **Packages**: Nginx, Certbot and rsync. They're already there for Sitelet, so nothing is installed.
2. **User `wren-web` and `/var/www/wren`**: a separate user with no password, which owns the website files. A placeholder page goes in first.
3. **HTTPS certificate**: checks the DNS, then gets a Let's Encrypt certificate in "webroot" mode. Certbot's automatic renewal (already running for Sitelet) also renews this one and reloads Nginx.
4. **Nginx site** `/etc/nginx/sites-available/wren-site`: listens on `169.58.206.89:443`. Tailscale keeps `100.76.125.5:443` for agentdesk, and Sitelet keeps its own site. If Nginx refuses the new file, the script puts back the previous one, so Sitelet is never left broken.
5. **Upload key for GitHub**: makes an SSH key that can **only** upload files into `/var/www/wren`. It can't open a shell, run commands, read files, or write anywhere else.

✅ It ends with **`==> Done. Now add these on GitHub`** and prints:

- a **private key** between two dashed lines,
- **`WEBSITE_KNOWN_HOSTS`** lines starting with `169.58.206.89 ssh-…`,
- the **variables** for Part 5.

**Leave this terminal open** until Part 5 is done. The private key is printed **once** and not kept on the server. If you lose it, run the command again with `--new-key` added; the old key then stops working.

❌ **`… doesn't resolve yet`** / **`points to 104.x…`**: see Part 2 (wait for DNS, or make the cloud grey). Then run the same command again.
❌ **`Certbot failed`**: DNS isn't ready, the cloud is orange without `--cloudflare-proxy`, or port 80 is blocked (`sudo ufw status`). Fix it and run the command again.
❌ **`answered '000' instead of 200`** or **`Nginx doesn't accept…`**: run `sudo nginx -t` and `sudo tail -n 20 /var/log/nginx/error.log`, then see [Troubleshooting](#troubleshooting).

### 4.1 🖥️ Check

```bash
curl -s https://wren.leangvakhim.com/ | head -3            # ✅ the placeholder page ("Wren's website is on its way")
sudo certbot renew --dry-run                                # ✅ "Congratulations, all simulated renewals succeeded" (also lists Sitelet's)
curl -sI https://sitelet.leangvakhim.com/admin/ | head -1   # ✅ Sitelet still answers (a 303 line)
sudo ss -tlnp | grep ':443'                                 # ✅ 169.58.206.89:443 (nginx) and 100.76.125.5:443 (tailscaled)
```

Open <https://wren.leangvakhim.com> in your browser too. ✅ The placeholder page with a padlock.

---

## Part 5 — Add the secrets and variables on GitHub

Open <https://github.com/leangvakhim/wren> → **Settings** → **Secrets and variables** → **Actions**.

> Leave the existing `TAURI_SIGNING_PRIVATE_KEY` secrets alone; the app releases need them.

**Secrets** tab → **New repository secret** (copy from the terminal of Part 4):

| Name | Value |
|---|---|
| `WEBSITE_SSH_KEY` | The whole private key, from `-----BEGIN OPENSSH PRIVATE KEY-----` to `-----END OPENSSH PRIVATE KEY-----` |
| `WEBSITE_KNOWN_HOSTS` | All the lines printed under `WEBSITE_KNOWN_HOSTS =` (they start with `169.58.206.89 ssh-…`) |

**Variables** tab → **New repository variable**:

| Name | Value |
|---|---|
| `WEBSITE_HOST` | `169.58.206.89`. Use the **IP**, not the domain: with an orange cloud the domain points at Cloudflare, which doesn't pass SSH through. |
| `WEBSITE_URL` | `https://wren.leangvakhim.com` (GitHub checks the live site there after each upload) |
| `WEBSITE_DEPLOY` | `true`. Add it **last**. Setting it to `false` (or deleting it) turns uploads off again. |

Now close the server terminal (`exit`). If you pasted the private key anywhere else (a note, a chat), delete it there.

---

## Part 6 — First deploy

1. GitHub → **Actions** → **Website** (left list) → **Run workflow** → branch `main` → **Run workflow**.
2. Open the run. ✅ All steps are green: **Build**, **Upload to the server**, **Check the live site** (`Live: https://wren.leangvakhim.com shows v0.2.6`).

### 6.1 Check the site

On your Mac (do a hard reload, `Cmd+Shift+R`, if you still see the placeholder):

- [ ] <https://wren.leangvakhim.com>: the home page, a padlock, `v0.2.6 · New: Design mode` at the top.
- [ ] The big button says **Download for macOS**. In the Download section, **Download** for Apple Silicon starts `Wren_0.2.6_aarch64.dmg`.
- [ ] Try the 1 · 2 · 3 · 4 buttons and the **Allow** button in the app preview.
- [ ] **Releases** in the menu opens <https://wren.leangvakhim.com/releases/> with **18** releases. Search works (press `/`).
- [ ] <https://wren.leangvakhim.com/releases/#v0.1.4> jumps to 0.1.4.
- [ ] <https://wren.leangvakhim.com/nothing-here> shows the "This page flew off" page.
- [ ] The theme button (half circle) switches light / dark.
- [ ] On your phone (mobile data): both pages look right, and the button says **Download for desktop**.

---

## Part 7 — Updating the site, and releasing Wren

### 7.1 Change the website

1. 💻 Edit files in `website/src/`.
2. Preview: `node website/build.mjs && python3 -m http.server 8080 -d website/dist`, then open <http://localhost:8080>.
3. `git commit` and `git push`. About a minute later the change is live. Follow it under **Actions → Website**.

### 7.2 Release a new Wren version

Releases are automatic now (see the README's **CI/CD** section). You only do steps 1–2:

1. 💻 Add a section at the top of `CHANGELOG.md`, for example:

   ```markdown
   ## 0.2.7

   **Short title.** One sentence about the release.

   ### New
   - **Feature name**: what it does.

   ### Improved
   - ...

   ### Fixed
   - ...
   ```

   Leave out the groups you don't need. The bold first line becomes the release's title on the website. The app's update window and the GitHub release notes show the whole section, the same as now.
2. Bump the 5 version files, commit and `git push`. **Don't tag.**
3. GitHub does the rest: **CI** checks the commit, tags it `v0.2.7`, builds the four installers, **publishes** the release, then starts **Website**. About 20–30 minutes later the site shows v0.2.7, its download links and the new release notes.

> The site only switches once the release is published, so its download links never point at files that aren't public yet. If a build fails, the release stays a draft and the site keeps the previous version. Pushing `CHANGELOG.md` alone also runs the website workflow, and a section for a version that isn't published yet stays hidden.
>
> Preview a section before publishing: `node website/build.mjs --include-unreleased`.

### 7.3 If the setup script or the Nginx file changes later

```bash
# 💻 Mac, in the Wren folder: copy the new files
scp -r website/deploy vakhim@169.58.206.89:~/wren/website/

# 🖥️ Server
cd ~/wren
sudo bash website/deploy/setup-server.sh wren.leangvakhim.com YOUR_EMAIL
```

It keeps the certificate and the upload key, so there's nothing to change on GitHub.

---

## Part 8 — (Later) Turn on Cloudflare's proxy (orange cloud)

Optional; do it only once Part 6 works. (Skip it if Part 0.2 already made the record orange.)

**What you get:** Cloudflare caches the pages close to visitors and hides the server's IP for this name. There's no downside for a static site. Nginx logs then show Cloudflare addresses instead of visitors' addresses, which doesn't matter here, because the website has no visitor statistics.

1. Cloudflare → **SSL/TLS** → **Overview**: it must be **Full (strict)**. (It's one setting for the whole domain. A grey Sitelet isn't affected by it.) Leave **Always Use HTTPS** off, as with Sitelet.
2. **DNS** → **Records** → `wren` → **Edit** → Proxy status **on** (orange) → **Save**.
3. Check:

   ```bash
   # 💻 Mac
   dig +short wren.leangvakhim.com                                    # ✅ 104.x / 172.x (Cloudflare)
   curl -sI https://wren.leangvakhim.com/ | grep -iE '^(server|cf-ray)'  # ✅ server: cloudflare + a cf-ray line
   # 🖥️ Server
   sudo certbot renew --dry-run                                       # ✅ still succeeds (Let's Encrypt reaches port 80 through Cloudflare)
   ```

Deploys keep working: GitHub connects to the IP (`WEBSITE_HOST`), not through Cloudflare.

**Going back to grey:** edit the record and turn the cloud grey again. Nothing else changes.

---

## Part 9 — Feedback inbox

Wren's **Feedback** button sends messages to `https://wren.leangvakhim.com/api/feedback`. A small receiver on the server (Python, nothing to install) saves each message and turns it into an **issue in a private GitHub repo**, `leangvakhim/wren-feedback`. Screenshots are committed to that repo and shown in the issue. You read feedback there and close issues when they're handled.

| | |
|---|---|
| Receiver | `/opt/wren-feedback/app/wren_feedback.py`, service `wren-feedback` on `127.0.0.1:8790` (a throw-away system user that can only write its own spool folder) |
| Token | `/etc/wren-feedback/env`, readable by root only. It only reaches the feedback repo. |
| Spool | `/var/lib/wren-feedback/spool`. Messages wait here while GitHub can't be reached, and are retried automatically. |
| Limits | 5 messages per visitor per 10 minutes, 200 per day in total, 10 MB of files per message. Only pictures, PDFs, text and zip files. |
| Safety | It refuses to deliver if the repo is ever public. It never keeps IP addresses. Messages are shown as plain text, so nobody can @mention people or embed pictures through them. |
| Updates | GitHub Actions uploads new versions with its own key, which can only write into `/opt/wren-feedback/app`. The service restarts by itself, but only if the new file is valid Python. |

Time needed: about 20 minutes. The website and Sitelet keep running the whole time.

### 9.1 Create the private repo and a token (GitHub, in the browser)

1. <https://github.com/new> → Owner **leangvakhim**, name **`wren-feedback`**, **Private**, tick **Add a README file** → **Create repository**.
2. <https://github.com/settings/personal-access-tokens/new> (fine-grained token):
   - **Token name**: `wren-feedback server`
   - **Expiration**: 1 year. Put a reminder in your calendar; renewing is in 9.7.
   - **Repository access**: **Only select repositories** → `leangvakhim/wren-feedback`
   - **Permissions** → Repository permissions: **Contents: Read and write**, **Issues: Read and write** (Metadata: Read-only is added by itself)
   - **Generate token**. Copy the `github_pat_…` value and keep this tab open until 9.4.

> **Notifications:** the issues are created with *your* token, so GitHub shows them as opened by you, and **GitHub never notifies you about your own issues**. To see new feedback, open <https://github.com/leangvakhim/wren-feedback/issues> or the GitHub mobile app. For an email per message, make a free second GitHub account (e.g. `wren-feedback-bot`), invite it to the repo as a collaborator (Write), make a **classic** token for it with only the `repo` scope (fine-grained tokens can't reach repos you were invited to), and use that token in 9.4 instead. Then **Watch → All Activity** on the repo with your own account.

### 9.2 💻 Copy the new files to the server

```bash
# 💻 Mac, in the Wren folder
scp -r website/deploy website/feedback vakhim@169.58.206.89:~/wren/website/
ssh vakhim@169.58.206.89 'ls ~/wren/website/deploy ~/wren/website/feedback'
```

✅ `nginx  setup-feedback.sh  setup-server.sh  systemd` and `test_wren_feedback.py  wren_feedback.py`

### 9.3 🖥️ Update the website's Nginx file (once)

The site's Nginx file now has one extra line that switches `/api/feedback` on when the inbox exists:

```bash
cd ~/wren
sudo bash website/deploy/setup-server.sh wren.leangvakhim.com YOUR_EMAIL
```

(Add `--cloudflare-proxy` before the domain if the record is orange.) It keeps the certificate and the website's upload key, so nothing changes on GitHub. ✅ It ends with **`==> Done`** as before.

### 9.4 🖥️ Set up the inbox

```bash
cd ~/wren
sudo bash website/deploy/setup-feedback.sh --send-test wren.leangvakhim.com leangvakhim/wren-feedback
```

(Orange Cloudflare record? Add `--cloudflare-proxy` too, so the limits count each visitor instead of each Cloudflare server.)

It asks for the token: paste the `github_pat_…` value from 9.1 and press Enter. Nothing shows while you paste. Then it goes through five steps:

1. **Token**: checks that GitHub accepts it and that the repo is **private**, then saves it (root only).
2. **Receiver**: installs it and starts the service `wren-feedback`.
3. **Nginx**: adds `https://wren.leangvakhim.com/api/feedback` and checks it answers.
4. **Upload key for GitHub**: like the website's, but it can only write new versions of the receiver.
5. **Test message** (because of `--send-test`): sends one and waits until it's an issue.

✅ It ends with **`==> Done. Now add these on GitHub`**, a **private key** between dashed lines, and **`FEEDBACK_DEPLOY = true`**. On GitHub, <https://github.com/leangvakhim/wren-feedback/issues> shows **"Feedback: Test from setup-feedback.sh…"** with the labels `other` and `rating: 5`. Close it.

Now close the token tab from 9.1. The token only lives on the server.

❌ **`GitHub doesn't accept this token`**: copied wrong or expired. Run again with `--new-token`.
❌ **`The token can't see leangvakhim/wren-feedback`**: the repo name is different, or the token's *Repository access* doesn't include it.
❌ **`… is PUBLIC`**: GitHub → the repo → Settings → Danger Zone → **Change visibility** → Private, then run again.
❌ **`The website's Nginx file is older…`**: do 9.3 first.
❌ **`The test message is still waiting`**: usually the token lacks *Issues* or *Contents: Read and write*. Make a new token and run again with `--new-token --send-test`. Details: `sudo journalctl -u wren-feedback -n 30 --no-pager`.

### 9.5 Add the key on GitHub

<https://github.com/leangvakhim/wren> → **Settings** → **Secrets and variables** → **Actions**:

| Tab | Name | Value |
|---|---|---|
| Secrets | `FEEDBACK_SSH_KEY` | The whole private key from 9.4, from `-----BEGIN OPENSSH PRIVATE KEY-----` to `-----END OPENSSH PRIVATE KEY-----` |
| Variables | `FEEDBACK_DEPLOY` | `true` (add it last) |

`WEBSITE_KNOWN_HOSTS` and `WEBSITE_HOST` from Part 5 are used too. Then **Actions** → **Website** → **Run workflow**. ✅ Green steps, including **Test the feedback receiver**, **Upload the feedback receiver** and **Check the feedback receiver** (`Live: https://wren.leangvakhim.com/api/feedback answers`).

### 9.6 Check it from Wren

Wren 0.2.9 is the first version with the Feedback button. To try it before releasing, run Wren from source on the Mac (`npm run tauri dev`). It sends to the real inbox. Click **Feedback** at the top, write a test message, paste a screenshot, **Send feedback**. ✅ "Thank you! Your feedback was sent." and a new issue with the screenshot. Then tell Claude it works, so 0.2.9 can be released.

### 9.7 Everyday

- **Reading**: the repo's **Issues** tab. Filter with the labels `bug`, `idea`, `other`, `rating: 1` … `rating: 5`, `from: phone`. Close an issue when it's done; mention the fix in `CHANGELOG.md`.
- **Replying**: if the sender left an email, it's in the issue under **Reply to**. Answer from your own mail.
- **Renewing the token** (before it expires): make a new one as in 9.1, then 🖥️ `sudo bash website/deploy/setup-feedback.sh --new-token wren.leangvakhim.com leangvakhim/wren-feedback`. While the token is expired, messages wait in the spool and are delivered once the new token is in.
- **Status**: 🖥️ `sudo systemctl status wren-feedback` and `sudo journalctl -u wren-feedback -n 30 --no-pager` (ids and counts only, never message text). Waiting messages: `sudo ls /var/lib/wren-feedback/spool`.
- **New receiver versions** arrive with a normal `git push` (website workflow). If a new file can't load, the old one keeps running, and the run is red.

**Turning the inbox off:**

```bash
# 🖥️ Server
sudo systemctl disable --now wren-feedback wren-feedback-update.path
sudo rm /etc/nginx/snippets/wren-feedback.conf && sudo nginx -t && sudo systemctl reload nginx
```

Then set `FEEDBACK_DEPLOY` to `false` on GitHub. Wren's Feedback button then says that feedback isn't set up. To remove everything: also `sudo rm -rf /opt/wren-feedback /etc/wren-feedback /etc/systemd/system/wren-feedback*` and `sudo userdel -r wren-fb-deploy`.

---

## Part 10 — Phone relay (use Wren from your phone)

With this, your phone can reach Wren on your Mac from anywhere: chat with the open panes, answer approvals and questions, start tasks, see what changed, browse the project's files, and open the visuals and designs the AI made. The phone uses a web page, so there's no app to install. The pieces:

```
phone ──https──▶ remote.wren.leangvakhim.com (relay) ◀──https── Wren on your Mac
         everything inside is end-to-end encrypted: the relay can't read it and stores none of it
```

| | |
|---|---|
| Address | **`https://remote.wren.leangvakhim.com`** (its own grey Cloudflare record and certificate) |
| Relay | `/opt/wren-relay/app` on **Node 24 LTS** (`/opt/node`, from nodejs.org, checksum checked), service `wren-relay` on `127.0.0.1:18787`, a throw-away system user that can't write anywhere |
| Who can use it | **Every Wren, with nothing to type.** Each Wren makes its own key and proves its own room with it, so nobody can reach another person's Wren, and a phone only gets in after it's paired in that Wren and **Allow** is clicked there. Every phone also needs the user's authenticator code (the first phone sets it up), and Face ID / fingerprint is optional. The only thing the relay keeps is each Wren's readable name (e.g. `amber-falcon-42`) in `/var/lib/wren-relay/names.json`, so a phone that forgot Wren can find it again by name or Wren id. Limits keep one user from crowding out others (200 computers online, 8 phones each, 10 computers per network address, 60 new connections per minute per address, 2 GB per computer per day). You can block one Wren (10.8). |
| Updates | GitHub Actions (**Actions → Relay**) tests the relay and the phone page, then uploads them with a key that can only write into `/opt/wren-relay/app`. New relay code is checked first and only then loaded. A new phone page needs no restart. |

Time needed: about 20 minutes, plus pairing your phone. The website, the feedback inbox and Sitelet keep running.

### 10.1 Cloudflare: add the record

Cloudflare → **leangvakhim.com** → **DNS** → **Records** → **Add record**:

| Type | Name | IPv4 address | Proxy status |
|---|---|---|---|
| A | `remote.wren` | `169.58.206.89` | **DNS only (grey)** |

Keep it **grey**. Cloudflare's free certificate doesn't cover two-level names like `remote.wren.…`, so an orange record would break HTTPS. The server's own Let's Encrypt certificate covers it instead.

```bash
# 💻 Mac, after a minute
dig +short remote.wren.leangvakhim.com      # ✅ 169.58.206.89
```

### 10.2 💻 Build the phone page and copy the files

```bash
# 💻 Mac, in the Wren folder
npm run build:phone
rsync -a --exclude node_modules relay website/deploy vakhim@169.58.206.89:~/wren/ --relative
ssh vakhim@169.58.206.89 'ls ~/wren/relay ~/wren/relay/public ~/wren/website/deploy'
```

✅ `relay` shows `package.json  public  scripts  src …`, `relay/public` shows `index.html  preview.html  design …`, and `website/deploy` shows `setup-relay.sh` among the others.

### 10.3 🖥️ Set up the relay

```bash
ssh vakhim@169.58.206.89
cd ~/wren
sudo bash website/deploy/setup-relay.sh remote.wren.leangvakhim.com YOUR_EMAIL
```

It goes through five steps:

1. **Packages**: all already there.
2. **Node 24 LTS**: downloads the newest 24.x from nodejs.org, checks it against the published checksum, and unpacks it in `/opt`. Ubuntu's own Node is too old for the relay.
3. **Relay**: copies it to `/opt/wren-relay/app`, installs its one package (`ws`), makes the block list `/etc/wren-relay/blocked` (empty), and starts the service `wren-relay`.
4. **HTTPS and Nginx**: gets a Let's Encrypt certificate for `remote.wren.leangvakhim.com` and adds the site (port 443 on `169.58.206.89` only, next to the website, Sitelet and Tailscale).
5. **Upload key for GitHub**: write-only into `/opt/wren-relay/app`.

✅ It ends with **`==> Done`** and prints:

- a **private key** between dashed lines (**`RELAY_SSH_KEY`**), printed **once**.
- the GitHub variables **`RELAY_URL`** and **`RELAY_DEPLOY`**.

❌ **`… doesn't resolve yet`** / **`points to …`**: see 10.1 (wait, or make the record grey).
❌ **`The phone page isn't built`** / **`no design/ folder`**: do 10.2 again (`npm run build:phone` first).
❌ **`The relay didn't start`**: `sudo journalctl -u wren-relay -n 30 --no-pager`, and tell Claude what it says.

### 10.4 Check

```bash
# 💻 Mac
curl -s https://remote.wren.leangvakhim.com/healthz        # ✅ {"rooms":0,"phones":0}
curl -sI https://remote.wren.leangvakhim.com/preview.html | grep -i "connect-src 'none'"   # ✅ one line
```

Open <https://remote.wren.leangvakhim.com> on your phone. ✅ The page **"Pair with Wren"** asks you to scan the code from Wren.

### 10.5 Add the key on GitHub

<https://github.com/leangvakhim/wren> → **Settings** → **Secrets and variables** → **Actions**:

| Tab | Name | Value |
|---|---|---|
| Secrets | `RELAY_SSH_KEY` | The private key from 10.3, BEGIN and END lines included |
| Variables | `RELAY_URL` | `https://remote.wren.leangvakhim.com` |
| Variables | `RELAY_DEPLOY` | `true` (add it last) |

Then **Actions** → **Relay** → **Run workflow**. ✅ Green, ending with `Live: https://remote.wren.leangvakhim.com serves this phone page …`.

### 10.6 Pair your phone

The phone link's new parts (Changes, Files, Previews, the relay address) are in Wren **0.3.0**. Until it's released, run Wren from source on the Mac:

```bash
# 💻 Mac, in the Wren folder
npm run tauri dev
```

1. **Phone** (top bar) → **Turn on**. The relay address is fixed (`remote.wren.leangvakhim.com`) and there's no key to paste. ✅ The status turns green (**Online**).
   Optional, under **Extra checks**: **Authenticator code** (Set up… → scan the QR code with Google/Microsoft Authenticator → type its code) and **Face ID / fingerprint on the phone**.
2. **iPhone, if you want notifications**: open <https://remote.wren.leangvakhim.com> in Safari → Share → **Add to Home Screen**, then open **Wren** from the Home Screen. An iPhone keeps Home Screen apps separate from Safari, so pair from where you'll use it. Android/Chrome: just open the link.
3. On the Mac: **Show pairing code**. On the phone: scan it with the camera (or **paste the pairing link**: Mac → **Copy link**, send it to yourself).
4. Give the phone a name → **Pair**. On the Mac, click **Allow**. If you turned the extra checks on, the phone then asks for the authenticator code and sets up Face ID. ✅ The phone shows the open panes.
5. Try it: send a message to a pane; open **Changes**, **Files** and **Previews** in a pane; answer an approval; in the phone's **Settings**, turn **Notifications** on.

### 10.7 While you're away

Wren on the Mac must be running and awake. The phone talks to it, not to the AI directly.

- Wren → **Settings** → **Start** → **Open Wren when I log in**, so after a restart the phone link comes back by itself.
- Wren → **Phone** → **Keep this computer awake** (on by default) stops idle sleep while the link is on.
- **Closing a MacBook's lid still makes it sleep.** Leave it open, or plug in power and an external display. On power, **System Settings → Battery → Options → Prevent automatic sleeping when the display is off** also helps.
- If the Mac sleeps or Wren is closed, the phone says **"… is asleep or Wren is closed · Last seen 3:12 PM"** and reconnects by itself when the Mac is back.

### 10.8 Everyday

- **Updates**: pushing changes to the relay or the phone page updates the server by itself (**Actions → Relay**). A phone reloads the new page the next time it opens it.
- **After updating from a relay that used an access key**: run the setup command (10.3) once more. It removes the old key, adds the block list, and makes Nginx pass each visitor's address so the per-address limits work (until then they're simply off).
- **Friends and family**: they install Wren and click **Phone → Turn on** on their own computer, then pair their own phone. Nothing to give them; they can't see your Wren and you can't see theirs.
- **After updating to Wren 0.3.5** (phones reconnect with the Wren id): run the setup command (10.3) once more. It gives the relay its state folder for the names. Until then names are kept in memory only and are lost when the relay restarts (Wren claims its name again each time it connects, so nothing breaks).
- **Block a Wren** (someone misuses the relay): ask for its **Wren id** (`WREN-…`) or **Wren name** (Wren → Phone) or find its room in `sudo journalctl -u wren-relay`, then 🖥️ `echo THE_ID | sudo tee -a /etc/wren-relay/blocked`. Within a minute that Wren is disconnected and refused. Delete the line to unblock.
- **A laptop was lost**: on another computer nothing is needed; on the lost Wren's phones use **Unpair**. If Face ID / the authenticator code was on, a stranger with the laptop's phone still can't get in.
- **Remove a phone**: Wren → Phone → paired phones → **Remove**.
- **Node security updates**: 🖥️ the same setup command with `--update-node` (installs the newest 24.x).
- **Status**: 🖥️ `sudo systemctl status wren-relay`, `sudo journalctl -u wren-relay -n 30 --no-pager`. The relay logs no messages (it can't read them anyway).

**Turning the relay off:**

```bash
# 🖥️ Server
sudo systemctl disable --now wren-relay wren-relay-update.path
sudo rm /etc/nginx/sites-enabled/wren-relay && sudo nginx -t && sudo systemctl reload nginx
```

Then set `RELAY_DEPLOY` to `false` on GitHub and turn the phone link off in Wren. To remove everything: also `sudo certbot delete --cert-name remote.wren.leangvakhim.com`, `sudo rm -rf /opt/wren-relay /etc/wren-relay /etc/systemd/system/wren-relay* /etc/nginx/sites-available/wren-relay`, `sudo userdel -r wren-relay-deploy`, and delete the Cloudflare record.

---

## Taking the website down (if you ever need to)

```bash
# 🖥️ Server
sudo rm /etc/nginx/sites-enabled/wren-site /etc/nginx/sites-available/wren-site
sudo nginx -t && sudo systemctl reload nginx
sudo certbot delete --cert-name wren.leangvakhim.com
sudo userdel -r wren-web
sudo rm -rf /var/www/wren
```

Then set `WEBSITE_DEPLOY` to `false` on GitHub and delete the `wren` record in Cloudflare. Sitelet isn't affected.

---

## Troubleshooting

| Problem | Fix |
|---|---|
| Actions: **Upload** and **Check** steps are grey (skipped) | `WEBSITE_DEPLOY` isn't `true` (Part 5). |
| Actions: `Set WEBSITE_SSH_KEY, WEBSITE_KNOWN_HOSTS … and WEBSITE_HOST` | A secret or variable from Part 5 is missing or misspelled. |
| Actions: `Permission denied (publickey)` | `WEBSITE_SSH_KEY` is incomplete (copy the BEGIN and END lines too), or the key was replaced with `--new-key`. Paste the new key. |
| Actions: `Host key verification failed` | `WEBSITE_KNOWN_HOSTS` is wrong or old (e.g. after reinstalling the VPS). Run Part 4 again and paste the new lines. |
| Actions: `rsync error … code 12` | The upload key only allows uploads into `/var/www/wren`. Make sure the workflow file wasn't changed, then run Part 4 again (it repairs the key's settings without changing the key). |
| Actions: `could not read the releases from GitHub` | GitHub's API had a hiccup. Re-run the job (**Re-run all jobs**). |
| Actions: `doesn't show v0.2.x` | Nginx didn't serve the new files. 🖥️ `ls -la /var/www/wren` and `sudo tail -n 20 /var/log/nginx/error.log`. |
| Browser still shows the old page | Reload with `Cmd+Shift+R`. HTML is never cached by Nginx, but the browser may hold it for a moment. With an orange cloud: Cloudflare → **Caching** → **Purge Everything**. |
| `NXDOMAIN` / Certbot `Timeout during connect` | DNS isn't ready, the cloud is orange without `--cloudflare-proxy`, or port 80 is closed. Check `dig +short wren.leangvakhim.com` and `sudo ufw status`. |
| **Unable to connect** on `https://` | 🖥️ `sudo ss -tlnp \| grep ':443'` must show `169.58.206.89:443` for nginx. If not, `sudo nginx -t`, fix the reported line, `sudo systemctl reload nginx`. |
| `bind() to 0.0.0.0:443 failed (98: Address already in use)` in the Nginx log | Some site says `listen 443` (every address) while Tailscale holds 443. 🖥️ `grep -rn 'listen.*443' /etc/nginx/sites-enabled/`: every line must name `169.58.206.89:443`. |
| Sitelet stopped working after Part 4 | 🖥️ `sudo nginx -t`. If it points at `wren-site`, remove that file (see "Taking the website down", first two lines) and tell Claude the error. |
| **Error 526** (orange cloud) | The certificate on the server is missing or expired: `sudo certbot renew`, then `sudo certbot certificates`. |
| **Too many redirects** (orange cloud) | Cloudflare SSL is on Flexible. Set **Full (strict)** (Part 8 step 1). |
| Wren: **"Feedback isn't set up on wren.leangvakhim.com yet"** | `/api/feedback` isn't there: do Part 9 (9.3 and 9.4). |
| Wren: **"The feedback server … isn't answering"** | 🖥️ `sudo systemctl status wren-feedback`, then `sudo systemctl restart wren-feedback`. Messages already received are safe in the spool. |
| Actions: `Set FEEDBACK_SSH_KEY …` | A secret or variable from 9.5 is missing. |
| Actions: **Check the feedback receiver** fails after an upload | The new receiver didn't start. 🖥️ `sudo journalctl -u wren-feedback-update -u wren-feedback -n 30 --no-pager`. |
| Wren → Phone: **"The relay didn't accept this Wren's key"** | The relay runs older code than Wren. **Actions → Relay → Run workflow** (or run `setup-relay.sh` again). |
| Wren → Phone: **"This computer was blocked on the phone relay"** | Its Wren id is in `/etc/wren-relay/blocked`. Remove the line if that was a mistake. |
| Wren → Phone: **"used its phone-link data for today"** | That Wren sent more than 2 GB through the relay today; it works again after midnight UTC. |
| Wren → Phone stays **Connecting…** | 🖥️ `sudo systemctl status wren-relay`. From the Mac: `curl -s https://remote.wren.leangvakhim.com/healthz`. |
| Phone: **"… is asleep or Wren is closed"** | Wren isn't running, isn't connected (Wren → Phone shows the status), or the Mac is asleep (Part 10.7). |
| Phone: the page doesn't load or has no padlock | The `remote.wren` record must be **grey** (Part 10.1). |
| Actions: **Relay** → `Set RELAY_SSH_KEY …` | A secret or variable from 10.5 is missing. |
| Actions: **Check the live relay** fails after an upload | The new code didn't load. 🖥️ `sudo journalctl -u wren-relay-update -u wren-relay -n 30 --no-pager` (a check refuses code that doesn't parse; the old relay keeps running). |
| The site shows an old Wren version | The release is still a draft (a build failed: **Actions → CI**, fix it, **Re-run failed jobs**), or run **Actions → Website → Run workflow**. |

---

## Final checklist

- [ ] `dig +short wren.leangvakhim.com` → `169.58.206.89` (or Cloudflare addresses if orange)
- [ ] <https://wren.leangvakhim.com/> and `/releases/` work with a padlock, on the Mac and on a phone
- [ ] `sudo certbot renew --dry-run` passes (Wren and Sitelet)
- [ ] <https://sitelet.leangvakhim.com/admin/> still works
- [ ] GitHub → Actions → **Website**: the last run is green, including **Upload** and **Check**
- [ ] The private key from Part 4 is only in GitHub's secrets, nowhere else
- [ ] (Part 9) A test message became an issue in `leangvakhim/wren-feedback`, and **Website** runs show the feedback steps green
- [ ] (Part 10) `https://remote.wren.leangvakhim.com/healthz` answers, the **Relay** workflow is green, and your phone is paired
- [ ] Tell Claude it's live, so task 13 in `AGENTS-local.md` can be marked `done`
