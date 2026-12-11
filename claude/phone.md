# Phone link (first build)

Decisions + as built in 0.2.0: crypto, relay protocol, Rust side, desktop bridge, phone page, push.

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

As built (2026-11-27, released in v0.2.0; AGENTS-local task NOT marked done yet):
- **Relay** `relay/` (Node ≥22.6, dep `ws`): `src/core.ts` platform-neutral (rooms, routing, limits 8 phones/room, 50 rooms, 1 MiB frames; host auth = SHA-256 of the access key vs `WREN_RELAY_KEYS`; phones only reach an online Wren; close codes 4000 replaced / 4001 bad key / 4003 kicked / 4004 no host / 4005 full), `src/node.ts` (HTTP static phone page from `relay/public` with strict CSP + `/host` `/phone?room=` WebSockets, Origin must match Host, 30 s ping), `src/key.ts` (`npm run key`), `test/core.test.ts` (`npm test`, 5 tests), README (Caddy/tunnel). Hosting still undecided (Cloudflare = new adapter around core.ts).
- **Crypto** (`src-tauri/src/remote/crypto.rs` ⇄ `phone/src/protocol.ts`, must match byte for byte): P-256 ECDH; QR = `<relay>/#p=<room 22>.<host pub 87>.<secret 43>`; phone hello `{t:hello,v:1,dev,pub,n,name?,mac?}` with mac = HMAC(secret, "wren-pair-v1"‖pub‖n); Wren replies `wait` (new phone, desktop asks) / `deny{why}` / `welcome{n}`; HKDF-SHA256(salt n_phone‖n_host, info "wren-remote-v1") → [0,32) Wren→phone, [32,64) phone→Wren; AES-256-GCM, IV = 4 zero bytes ‖ u64 counter (implicit; replay/reorder = kick). QR secret: one use, 10 min.
- **Rust** `src-tauri/src/remote/`: `mod.rs` (`Remote` managed state: one WS to the relay over tokio-rustls + rustls-platform-verifier (ring), backoff 1→60 s, wrong key = stop with "error"; handshake; `RemoteEvent` to the UI: status / connected / disconnected / request / pair_request; Rust itself handles `upload` (chunks ≤25 MB → `attachments::Store::save`), `push` (subscription + kinds per device), `visible`), `store.rs` (`<app_data>/remote.json` 0600 atomic: enabled, relay, access_key, room, host_key, vapid_key, keep_awake, devices[{id,name,key,added_at,last_seen,push,push_kinds}]; `check_relay` = https only, http only for localhost), `push.rs` (RFC 8291 aes128gcm + RFC 8292 VAPID ES256, only known push services: apple/googleapis/mozilla/windows; 404/410 forgets the subscription; RFC test vector passes), `awake.rs` (macOS `caffeinate -i -w <pid>`, Linux `systemd-inhibit`, Windows SetThreadExecutionState; untested on Linux/Windows). Commands (in build.rs + capability + generate_handler): remote_attach, remote_configure, remote_pair, remote_cancel_pair, remote_confirm, remote_remove_device, remote_rename_device, remote_send, remote_push. Reset Wren and app exit call `Remote::stop`.
- **Desktop UI**: `src/lib/remoteTypes.ts` (app protocol shared with the phone: PhoneApp, PhonePane {meta, ids, upd, reset}, PhoneMsg, PhoneRequest ops watch/send/stop/approve/answer/new_chat/close/config/limit/new_task/open_chat/models), `src/lib/remote.svelte.ts` (bridge: per-phone watched pane, per-message JSON diff, ≤250 KB batches, 250 ms / 400 ms throttles, only runs while a phone is connected; `freePane` = an empty pane on screen or a new one), `PhoneDialog.svelte` (top-bar **Phone** button with a green dot when connected: relay address, access key, keep-awake, Turn on/off, status, QR + Copy link + countdown, paired phones rename/remove), "Allow "X" to use Wren?" dialog in +page.svelte. Pane.svelte: `phoneApi` (PaneRemote) registered per slot, `send()` split into `send()`/`submit()`, `pickFolder()`/`setFolder()`, `tell()` also calls `pushToPhones`. Shared chat layout moved to `src/lib/chatView.ts` (groupTurns, stepLabel, cardLabel, fmtDuration, BIRD_WORDS) used by Pane and the phone.
- **Phone page** `phone/` (Svelte, `npm run build:phone` → `relay/public`, `npm run check:phone`): App (pair offer with phone name, "Allow on your computer", paste-link fallback, home "Open now"/"Saved chats", offline banner with reconnect), Chat (step groups, approval/plan/refused cards, QuestionCard, limit banners, composer with file upload), PaneSettings/Setup (AI, account, model, effort, permission, mode, folder), NewTask, Settings (push kinds, unpair), `link.svelte.ts` (reconnect loop, requests with timeouts, uploads in 192 KB chunks, Web Push subscribe), `store.ts` (IndexedDB, non-extractable key), `public/sw.js` (push + notification click → `#pane=N`), manifest + icons. iPhone: Home Screen apps don't share Safari's storage → the offer screen says "add to Home Screen before pairing"; manifest has no start_url so the fragment may survive (UNVERIFIED).
- **Found and fixed** an older bug: a failed plan-limits read with no numbers re-ran the pane's effect in a loop (would spawn `claude` every ~8 s on the user's Mac where the usage service times out). Now `untrack` in Pane + `failedAt` backoff in `refreshLimits`.
- **Verified**: cargo test 80 (+ `WREN_RELAY_E2E=1 cargo test real_relay_round_trip`: real relay + Rust side + the phone's WebCrypto under Node: wrong key refused, pairing waits for Allow, sealed round trip, 95 KB upload, reconnect without QR, reused QR refused), clippy clean, relay `npm test` 5/5, svelte-check 0/0 (app and phone), vite builds. Phone UI in Playwright (iPhone 15, light + dark) against the real relay + `phone/test/fake-wren.ts` (a Node stand-in for Wren): pair, home, approve, answer, send, new task, chats, settings, reconnect after reload, no page errors. Desktop bridge in Playwright with a mocked Tauri backend (scratch scripts in /tmp/wren-pw, not in the repo): 21 checks (app state, watch, send → send_message, streamed answer + approval card reach the phone, push on approval, Allow → answer_approval, second answer refused, send while busy refused, live permission, new task opens pane 2 with the phone's settings, close from phone, last pane can't close, pair Allow → remote_confirm).
- **NOT verified**: the real app (`tauri dev`) with a real phone end to end; iPhone Safari / Home Screen pairing; real Web Push delivery (Apple/Google); keep-awake effect; Linux/Windows build of awake.rs; hosting.
