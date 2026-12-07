import { test } from 'node:test';
import assert from 'node:assert/strict';
import { AUTH_LABEL, CLOSE, Relay, b64url, roomFor, type Sock } from '../src/core.ts';

class FakeSock implements Sock {
  sent: Record<string, unknown>[] = [];
  closed: [number, string] | null = null;
  send(d: string) {
    this.sent.push(JSON.parse(d));
  }
  close(code: number, reason: string) {
    this.closed = [code, reason];
  }
}

/** A Wren's own signing key, like src-tauri/src/remote (P-256, raw public key). */
async function wrenKey() {
  const k = (await crypto.subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign', 'verify'])) as CryptoKeyPair;
  const pub = new Uint8Array(await crypto.subtle.exportKey('raw', k.publicKey));
  return { k, pub, room: await roomFor(pub) };
}

async function answer(sock: FakeSock, key: Awaited<ReturnType<typeof wrenKey>>, nonce?: string) {
  const n = nonce ?? (sock.sent.find((m) => m.t === 'hi')!.n as string);
  const sig = new Uint8Array(await crypto.subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, key.k.privateKey, new TextEncoder().encode(AUTH_LABEL + n)));
  return JSON.stringify({ t: 'auth', v: 2, pub: b64url(key.pub), sig: b64url(sig) });
}

async function online(limits = {}, address = '') {
  const relay = new Relay({ maxFrame: 1000, maxPhonesPerRoom: 2, maxRooms: 5, ...limits });
  const key = await wrenKey();
  const host = new FakeSock();
  const h = relay.host(host, address);
  await h.onMessage(await answer(host, key));
  return { relay, host, h, key, room: key.room };
}

test('any Wren gets in with its own key; its room comes from that key', async () => {
  const { relay, host, room } = await online();
  assert.equal(host.sent[0].t, 'hi');
  assert.deepEqual(host.sent[1], { t: 'ok', room });
  assert.equal(room.length, 22);
  assert.deepEqual(relay.stats(), { rooms: 1, phones: 0 });
});

test('a wrong proof, a replayed proof, or an old access key is refused', async () => {
  const relay = new Relay();
  const key = await wrenKey();
  const other = await wrenKey();
  // Signed by another key than the one it claims.
  const a = new FakeSock();
  const fake = JSON.parse(await answer(a, other, (relay.host(a), a.sent[0].n as string)));
  fake.pub = b64url(key.pub);
  const ha = relay.host(a);
  await ha.onMessage(JSON.stringify(fake));
  assert.equal(a.closed?.[0], CLOSE.badKey);
  // A proof made for an earlier connection's challenge.
  const b = new FakeSock();
  relay.host(b);
  const old = await answer(b, key);
  const c = new FakeSock();
  await relay.host(c).onMessage(old);
  assert.equal(c.closed?.[0], CLOSE.badKey);
  // Wren 0.2.x sent {t:"auth", room, key}.
  const d = new FakeSock();
  await relay.host(d).onMessage(JSON.stringify({ t: 'auth', room: 'AAAAAAAAAAAAAAAAAAAAAA', key: 'wren_old_access_key_000' }));
  assert.equal(d.closed?.[0], CLOSE.badKey);
  assert.deepEqual(relay.stats(), { rooms: 0, phones: 0 });
});

test('nobody else can take over a room: only the same key replaces the connection', async () => {
  const { relay, host, key, room } = await online();
  const again = new FakeSock();
  await relay.host(again).onMessage(await answer(again, key));
  assert.equal(host.closed?.[0], CLOSE.replaced);
  assert.deepEqual(again.sent[1], { t: 'ok', room });
  // A different Wren lands in its own room, not this one.
  const stranger = new FakeSock();
  await relay.host(stranger).onMessage(await answer(stranger, await wrenKey()));
  assert.notEqual(stranger.sent[1].room, room);
  assert.equal(again.closed, null);
});

test('phones only reach a Wren that is online', async () => {
  const relay = new Relay();
  const phone = new FakeSock();
  assert.equal(relay.phone(phone, 'AAAAAAAAAAAAAAAAAAAAAA'), null);
  assert.equal(phone.closed?.[0], CLOSE.noHost);
  assert.equal(relay.phone(new FakeSock(), '../etc'), null);
});

test('messages pass both ways, only to the right phone', async () => {
  const { relay, host, h, room } = await online();
  const a = new FakeSock();
  const b = new FakeSock();
  const pa = relay.phone(a, room)!;
  relay.phone(b, room);
  const opens = host.sent.filter((m) => m.t === 'open').map((m) => m.c as number);
  assert.equal(opens.length, 2);
  pa.onMessage(JSON.stringify({ t: 'msg', d: 'sealed-1' }));
  assert.deepEqual(host.sent.at(-1), { t: 'msg', c: opens[0], d: 'sealed-1' });
  await h.onMessage(JSON.stringify({ t: 'msg', c: opens[1], d: 'for-b' }));
  assert.deepEqual(b.sent.at(-1), { t: 'msg', d: 'for-b' });
  assert.ok(!a.sent.some((m) => m.d === 'for-b'));
  // A third phone is over the limit.
  const c = new FakeSock();
  assert.equal(relay.phone(c, room), null);
  assert.equal(c.closed?.[0], CLOSE.full);
  // Wren kicks a phone.
  await h.onMessage(JSON.stringify({ t: 'kick', c: opens[0] }));
  assert.equal(a.closed?.[0], CLOSE.kicked);
});

test('big or odd frames close the sender; Wren leaving closes its phones', async () => {
  const { relay, h, room } = await online();
  const p = new FakeSock();
  const ph = relay.phone(p, room)!;
  ph.onMessage('x'.repeat(2000));
  assert.equal(p.closed?.[0], CLOSE.tooBig);
  ph.onClose(); // a real socket reports its close
  const q = new FakeSock();
  const qh = relay.phone(q, room)!;
  qh.onMessage('{"t":"other"}');
  assert.equal(q.closed?.[0], CLOSE.badFrame);
  qh.onClose();
  const r = new FakeSock();
  relay.phone(r, room);
  h.onClose();
  assert.equal(r.closed?.[0], CLOSE.noHost);
  assert.equal(relay.stats().rooms, 0);
});

test('limits: computers per address, connections per minute, data per day', async () => {
  // Two computers from one address at most (here).
  const { relay } = await online({ maxRoomsPerAddress: 2 }, '203.0.113.9');
  const second = new FakeSock();
  await relay.host(second, '203.0.113.9').onMessage(await answer(second, await wrenKey()));
  assert.equal(second.sent[1]?.t, 'ok');
  const third = new FakeSock();
  await relay.host(third, '203.0.113.9').onMessage(await answer(third, await wrenKey()));
  assert.equal(third.closed?.[0], CLOSE.busy);
  const elsewhere = new FakeSock();
  await relay.host(elsewhere, '198.51.100.1').onMessage(await answer(elsewhere, await wrenKey()));
  assert.equal(elsewhere.sent[1]?.t, 'ok');

  // New connections per minute, per address.
  const r2 = new Relay({ connectsPerMinute: 3 });
  let t = 1_000_000;
  r2.now = () => t;
  assert.ok(r2.allowConnect('a') && r2.allowConnect('a') && r2.allowConnect('a'));
  assert.ok(!r2.allowConnect('a'));
  assert.ok(r2.allowConnect('b'));
  t += 61_000;
  assert.ok(r2.allowConnect('a'));

  // Data per day: over the limit closes Wren, and it can't come back until tomorrow.
  const o = await online({ bytesPerDay: 100 });
  let now = Date.UTC(2026, 11, 7, 10);
  o.relay.now = () => now;
  const p = new FakeSock();
  const ph = o.relay.phone(p, o.room)!;
  ph.onMessage(JSON.stringify({ t: 'msg', d: 'x'.repeat(60) }));
  assert.equal(o.host.closed, null);
  ph.onMessage(JSON.stringify({ t: 'msg', d: 'x'.repeat(60) }));
  assert.equal(o.host.closed?.[0], CLOSE.daily);
  o.h.onClose();
  const back = new FakeSock();
  await o.relay.host(back).onMessage(await answer(back, o.key));
  assert.equal(back.closed?.[0], CLOSE.daily);
  now += 86_400_000;
  const tomorrow = new FakeSock();
  await o.relay.host(tomorrow).onMessage(await answer(tomorrow, o.key));
  assert.equal(tomorrow.sent[1]?.t, 'ok');
});

test("the server's owner can block a Wren", async () => {
  const { relay, host, key, room } = await online();
  relay.setBlocked([room, 'not a room']);
  assert.equal(host.closed?.[0], CLOSE.blocked);
  const again = new FakeSock();
  await relay.host(again).onMessage(await answer(again, key));
  assert.equal(again.closed?.[0], CLOSE.blocked);
  relay.setBlocked([]);
  const later = new FakeSock();
  await relay.host(later).onMessage(await answer(later, key));
  assert.equal(later.sent[1]?.t, 'ok');
});
