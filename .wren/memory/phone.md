# Phone link: decisions

What the user chose for the phone link and the design notes.

## Phone link (AGENTS-local task "link wren to smartphones", decided 2026-11-27)

User chose via the forms:
- **Connection: a relay on the user's website** (changes the earlier "no Wren
  server" decision for this feature only). The relay only passes along
  END-TO-END ENCRYPTED messages and stores nothing. Address e.g.
  `remote.wren.leangvakhim.com`. (Built before the website existed; the
  website itself is task #13, see "Website".)
- **Hosting: decide later.** Build and test with a relay running on this Mac;
  choose Cloudflare Workers or a Docker server before release.
- **Who: only the user's own devices.** The relay accepts only Wren copies that
  present an access key set in Settings; other people's Wren has the feature
  off unless they run their own relay (address changeable).
- **Phone can:** answer approvals/questions, message open panes (+ Stop),
  start new tasks (AI, account, model, folder), open saved chats.
- **Safety: same as desktop** (Full access allowed from the phone).
- **Push notifications to the phone: yes** (Web Push sent straight from the Mac,
  payload end-to-end encrypted; iPhone needs Add to Home Screen, iOS 16.4+).
- **Secrets (Wren's phone-link key, VAPID key, relay access key): a private
  file (0600) in Wren's data folder, NOT the keychain** (user's choice: an
  ad-hoc signed app would get a keychain password prompt after every update).
  Exception to the keychain rule for these secrets only.

Design notes (mine, not asked): pairing = QR code with the pairing secret in
the URL fragment (never reaches the relay) + a confirm on the desktop; each
phone has its own key and can be removed; the desktop UI stays the source of
truth (phone commands go through the same Pane code as typing on the Mac);
keep the Mac awake while the phone link is on.
