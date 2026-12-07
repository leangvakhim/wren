# Wren relay (phone link)

The relay lets your phone reach Wren on your computer from anywhere. It only
passes messages along: Wren and the phone encrypt everything end to end
(P-256 keys, AES-256-GCM), so the relay can't read your chats, approvals or
files, and it stores none of them. It also serves the phone page.

```
phone ──https/wss──▶ relay ◀──wss── Wren on your computer
          (sealed boxes only; the pairing secret never reaches the relay)
```

Any Wren can connect, with no shared key: each Wren has its own P-256 key, its
room is derived from it (first 16 bytes of SHA-256 of the public key), and it
signs the relay's random challenge to get in. So nobody can take over another
person's room. Phones need no key; they still can't do anything until they're
paired in that Wren and **Allow** is clicked on the computer (plus, if that
the authenticator code, and Face ID if that person turned it on).

## Names (the one thing it keeps)

Each Wren claims a readable name (`{t:"name", name}` on its connection; e.g.
`amber-falcon-42`, renameable in Wren → Phone). A phone that forgot Wren
(cleared data) types that name or the fixed Wren id `WREN-XXXX-XXXX-XXXX-XXXX`
(the room's first 10 bytes, base32) and asks `GET /api/find?id=…` for the room.
The phone then checks Wren's link key against the room (signed by the key the
room comes from, and the typed code must match the room), so the relay can't
send it elsewhere; Wren asks for the authenticator code or Face ID before
anything else. Names are saved in `$WREN_RELAY_STATE/names.json` (systemd:
`StateDirectory`), one per Wren, unique; a rename frees the old name at once;
names of Wren copies that haven't connected for a year are dropped. Look-ups
are limited to 20 a minute per address.

## Wren's own relay

Wren's maker runs this relay at **https://remote.wren.leangvakhim.com**; Wren
always uses it (the address can't be changed in the app). It's set up by
`website/deploy/setup-relay.sh` and updated by `.github/workflows/relay.yml`;
step by step: [website/deploy.md, Part 10](../website/deploy.md). To try
another relay, run a debug build with `WREN_RELAY_URL=http://localhost:8787`.

`npm test` checks the routing rules; `node --no-warnings scripts/check.mjs src`
checks that the code parses (the server runs it before loading new code).

The phone page also has a sealed **preview** page (`public/preview.html`) for
the visuals and designs the AI made. The relay sends it with its own policy:
the page's scripts may run, but it can't connect anywhere, and the phone page
shows it in a sandboxed frame without access to the phone's keys or storage.
`npm run build:phone` copies Wren's design runtime into `public/design/` for it.

## Run it

Needs Node 22.6 or newer.

```sh
cd relay
npm install
PORT=8787 npm start
```

Build the phone page into `relay/public` first (from the repository root):

```sh
npm run build:phone
```

Then start a debug Wren pointed at it (`WREN_RELAY_URL=http://localhost:8787
npm run tauri dev`): **Phone** (top bar) → **Turn on** → **Show pairing code**,
and scan it with the phone.

## HTTPS is required

Phones only allow the encryption, Add to Home Screen and notifications on
HTTPS pages. Put the relay behind HTTPS, for example with Caddy:

```
remote.example.com {
    reverse_proxy 127.0.0.1:8787
}
```

(`http://localhost` is accepted only for testing on the same computer; Face ID
works there too, but not on `127.0.0.1`.)

## Settings

| Variable | Default | |
|---|---|---|
| `PORT` | `8787` | |
| `WREN_RELAY_BLOCKED` | (none) | file with blocked Wren ids (room ids), one per line, `#` comments; read again every minute |
| `WREN_RELAY_CLIENT_HEADER` | (none) | header with the visitor's address set by the proxy in front (Wren's server: `X-Wren-Client`); without it, the socket's address |
| `HOST` | `127.0.0.1` | use `0.0.0.0` in a container |
| `PUBLIC_DIR` | `./public` | the built phone page |

`GET /healthz` shows how many Wren copies and phones are connected.

Limits (`DEFAULT_LIMITS` in `src/core.ts`): 200 Wren copies online, 8 phones
per Wren, 10 Wren copies per network address, 60 new connections per minute per
address, 2 GB forwarded per Wren per UTC day, 1 MB per message (Wren sends
bigger files in pieces; phone uploads are up to 25 MB). Addresses are kept in
memory for a minute only and never logged.

## Tests

```sh
npm test                                   # relay rules
cd ../src-tauri && WREN_RELAY_E2E=1 cargo test real_relay_round_trip -- --nocapture
                                           # Wren's side + this relay + the phone's crypto
```

The core (`src/core.ts`) doesn't depend on Node, so a Cloudflare Worker
version only needs a small adapter.
