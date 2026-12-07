/**
 * A phone for the end-to-end test (src-tauri/src/remote/mod.rs,
 * `real_relay_round_trip`): pairs with the QR link, asks Wren something,
 * sends a file, then reconnects without the QR secret like a paired phone.
 * On the way it sets up the authenticator code (the first phone does), skips
 * Face ID, and at the end "forgets" Wren and comes back with the Wren id + code.
 * Usage: node --experimental-strip-types e2e-phone.ts <relay base url> <pair url>
 * Prints one line per step; the last line is "ALL OK" on success.
 */
import { b64, codeOf, connect, newDeviceKey, parsePairFragment, random } from '../src/protocol.ts';

/** RFC 6238 code (HMAC-SHA1, 6 digits, 30 s) from a base32 secret, like an authenticator app. */
async function totp(base32: string, offset = 0): Promise<string> {
  const A = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
  let bits = '';
  for (const c of base32.replace(/[\s=]/g, '').toUpperCase()) bits += A.indexOf(c).toString(2).padStart(5, '0');
  const key = new Uint8Array(Math.floor(bits.length / 8)).map((_, i) => parseInt(bits.slice(i * 8, i * 8 + 8), 2));
  const step = BigInt(Math.floor(Date.now() / 30_000) + offset);
  const msg = new Uint8Array(8);
  new DataView(msg.buffer).setBigUint64(0, step);
  const k = await crypto.subtle.importKey('raw', key, { name: 'HMAC', hash: 'SHA-1' }, false, ['sign']);
  const h = new Uint8Array(await crypto.subtle.sign('HMAC', k, msg));
  const o = h[19] & 15;
  const n = (((h[o] & 0x7f) << 24) | (h[o + 1] << 16) | (h[o + 2] << 8) | h[o + 3]) % 1_000_000;
  return String(n).padStart(6, '0');
}
let secret = '';

const [relay, pairUrl] = process.argv.slice(2);
const info = parsePairFragment(new URL(pairUrl).hash);
if (!info) throw new Error('bad pair link');
const wsUrl = `${relay.replace(/^http/, 'ws')}/phone?room=${info.room}`;
const key = await newDeviceKey();
const dev = 'test-' + b64(random(9));

type Next = () => Promise<Record<string, unknown>>;
type Send = (m: unknown) => Promise<void>;

/** Answers Wren's lock screens like a person would: sets up the code (keeping the secret), skips Face ID. */
async function unlock(name: string, send: Send, next: Next) {
  let lastCode = '';
  let tries = 0;
  for (let id = 900; ; id++) {
    const m = await next();
    if (m.t === 'unlocked' || m.t === 'paired') {
      if (m.t === 'unlocked') return;
      continue;
    }
    if (m.t === 'res') {
      // A code from the 30 s step just used (codes work once): the next one, as an app would show.
      if (!m.ok && lastCode) {
        console.log(`${name}: ${m.error}`);
        // Already used too (an earlier step in this test): wait for the app's next code.
        if (tries++ > 0) await new Promise((r) => setTimeout(r, 30_000 - (Date.now() % 30_000) + 200));
        await send({ t: 'req', id, op: lastCode, code: await totp(secret, tries > 1 ? 0 : 1) });
      } else if (m.ok) {
        lastCode = '';
      }
      continue;
    }
    if (m.t !== 'lock') throw new Error(`${name}: expected a lock step, got ${JSON.stringify(m)}`);
    console.log(`${name}: lock step "${m.need}"`);
    if (m.need === 'setup') {
      secret = (m.totp as { secret: string }).secret;
      lastCode = 'totp_setup';
      await send({ t: 'req', id, op: 'totp_setup', code: await totp(secret) });
    } else if (m.need === 'code' || m.need === 'reconnect') {
      lastCode = 'unlock_code';
      await send({ t: 'req', id, op: 'unlock_code', code: await totp(secret) });
      continue;
    } else if (m.need === 'offer') {
      await send({ t: 'req', id, op: 'passkey_skip' });
    } else if (m.need === 'which') {
      const phones = m.phones as { id: string; name: string }[];
      if (!phones.some((p) => p.name === 'Node test phone')) throw new Error(`${name}: the paired phone isn't listed`);
      await send({ t: 'req', id, op: 'reconnect_pick', device: phones.find((p) => p.name === 'Node test phone')!.id });
    } else {
      throw new Error(`${name}: unexpected lock step ${m.need}`);
    }
  }
}

function step(name: string, pair: boolean, run: (send: Send, next: Next) => Promise<void>, re?: { room: string; code: string | null }) {
  return new Promise<void>((resolve, reject) => {
    const inbox: Record<string, unknown>[] = [];
    const waiters: ((m: Record<string, unknown>) => void)[] = [];
    const next = () =>
      new Promise<Record<string, unknown>>((res) => {
        const m = inbox.shift();
        if (m) res(m);
        else waiters.push(res);
      });
    const link = connect({
      url: re ? `${relay.replace(/^http/, 'ws')}/phone?room=${re.room}` : wsUrl,
      hostKey: re ? '' : info.hostKey,
      dev: re ? reDev : dev,
      key: re ? reKey! : key,
      pair: pair ? { secret: info.secret, name: 'Node test phone' } : undefined,
      re: re ? { name: 'Node phone, cleared', ...re } : undefined,
      onident: (k) => {
        if (k !== info.hostKey) reject(new Error('the checked key differs from the QR code'));
        console.log(`${name}: Wren's key checked against the Wren id`);
      },
      onstate: (s, why) => {
        console.log(`${name}: ${s}${why ? ` (${why})` : ''}`);
        if (s === 'denied') reject(new Error(`denied: ${why}`));
      },
      onmessage: (m) => {
        const w = waiters.shift();
        if (w) w(m);
        else inbox.push(m);
      },
    });
    const timer = setTimeout(() => reject(new Error(`${name}: timed out`)), 80_000);
    (async () => {
      const ready = await next();
      if (ready.t !== 'ready') throw new Error(`expected ready, got ${JSON.stringify(ready)}`);
      console.log(`${name}: Wren is "${ready.host}" ${ready.version}`);
      if (pair || re) await unlock(name, link.send, next);
      await run(link.send, next);
      link.close();
      await link.done;
      clearTimeout(timer);
      resolve();
    })().catch(reject);
  });
}

await step('pair', true, async (send, next) => {
  await send({ t: 'req', id: 1, op: 'ping', text: 'hello from the phone' });
  const res = await next();
  if (res.t !== 'res' || res.id !== 1 || (res.data as { echo?: string })?.echo !== 'hello from the phone') throw new Error(`bad answer ${JSON.stringify(res)}`);
  console.log('pair: Wren answered');
  const file = new TextEncoder().encode('name,score\nwren,10\n'.repeat(5000));
  const chunk = 32 * 1024;
  let last: Record<string, unknown> = {};
  for (let i = 0; i < file.length; i += chunk) {
    const end = Math.min(file.length, i + chunk);
    await send({ t: 'req', id: 100 + i, op: 'upload', u: 'up1', name: 'scores.csv', size: file.length, last: end === file.length, data: b64(file.subarray(i, end)) });
    last = await next();
    if (!last.ok) throw new Error(`upload failed ${JSON.stringify(last)}`);
  }
  const a = last.data as { path: string; size: number; name: string };
  if (a.size !== file.length || a.name !== 'scores.csv') throw new Error(`bad attachment ${JSON.stringify(a)}`);
  console.log(`pair: file saved at ${a.path}`);
});

// Same phone again: no QR secret needed.
await step('again', false, async (send, next) => {
  await send({ t: 'req', id: 2, op: 'ping', text: 'again' });
  const res = await next();
  if ((res.data as { echo?: string })?.echo !== 'again') throw new Error('bad second answer');
});

// The phone forgets Wren (new key, nothing saved) and comes back with the Wren id.
let reKey: CryptoKeyPair | null = null;
let reDev = '';
for (const by of ['code', 'name']) {
  reDev = 'test-' + b64(random(9));
  const ready = await (async () => {
    // The relay finds the room by the code typed (sloppily) or by the name Wren claimed.
    const code = codeOf(info.room);
    let id = code.toLowerCase().replace(/-/g, ' ');
    if (by === 'name') {
      const r = await fetch(`${relay}/api/find?id=${encodeURIComponent(id)}`);
      id = ((await r.json()) as { name: string }).name;
      if (!id) throw new Error('Wren claimed no name on the relay');
    }
    const r = await fetch(`${relay}/api/find?id=${encodeURIComponent(id)}`);
    const found = (await r.json()) as { room: string; code: string; name: string; online: boolean };
    if (found.room !== info.room || found.code !== code || !found.online) throw new Error(`find ${by}: ${JSON.stringify(found)}`);
    console.log(`find by ${by}: ${by === 'name' ? found.name : found.code}`);
    return found;
  })();
  reKey = await newDeviceKey();
  await step(`back by ${by}`, false, async (send, next) => {
    await send({ t: 'req', id: 3, op: 'ping', text: 'back' });
    let res = await next();
    while (res.t !== 'res') res = await next();
    if ((res.data as { echo?: string })?.echo !== 'back') throw new Error(`bad answer after reconnecting ${JSON.stringify(res)}`);
    console.log(`back by ${by}: Wren answered`);
  }, { room: ready.room, code: by === 'code' ? ready.code : null });
}
if ((await fetch(`${relay}/api/find?id=nobody-has-this`)).status !== 404) throw new Error('find: unknown name not 404');

// Another phone with the old QR link: refused (one QR code = one phone).
await new Promise<void>((resolve, reject) => {
  newDeviceKey().then((k) => {
    connect({
      url: wsUrl,
      hostKey: info.hostKey,
      dev: 'test-' + b64(random(9)),
      key: k,
      pair: { secret: info.secret, name: 'Thief' },
      onstate: (s, why) => {
        if (s === 'denied') {
          console.log(`thief: denied (${why})`);
          resolve();
        }
        if (s === 'ready') reject(new Error('a second phone got in with the same QR code'));
      },
      onmessage: () => {},
    });
  });
  setTimeout(() => reject(new Error('thief: no answer')), 10_000);
});

console.log('ALL OK');
process.exit(0);
