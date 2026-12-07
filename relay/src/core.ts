/**
 * Wren's phone relay: passes messages between one Wren ("host") and the
 * phones paired with it. Everything the relay forwards is end-to-end
 * encrypted by Wren and the phone (see phone/src/protocol.ts and
 * src-tauri/src/remote/crypto.rs); the relay can't read it and stores nothing.
 *
 * Anyone's Wren may connect; nobody shares a key. Each Wren has its own
 * signing key (P-256) and its room is derived from it, so only that Wren can
 * be the host of its room:
 *   relay → host   {t:"hi", v:2, n}                 n = 32 random bytes (base64url)
 *   host  → relay  {t:"auth", v:2, pub, sig}        pub = raw public key (65 bytes),
 *                                                   sig = ECDSA-SHA256 (r‖s) of "wren-relay-v2\n" + n
 *   relay → host   {t:"ok", room} | {t:"open", c} | {t:"close", c} | {t:"msg", c, d}
 *   host  → relay  {t:"msg", c, d} | {t:"kick", c}
 *   relay → phone  {t:"host", on} | {t:"msg", d}
 *   phone → relay  {t:"msg", d}
 * room = base64url(first 16 bytes of SHA-256(pub)); `c` = the relay's number
 * for a phone connection, `d` = an opaque string.
 *
 * Limits keep one user from crowding out the others: computers online, phones
 * per computer, computers per network address, new connections per minute,
 * and data per computer per day. The server's owner can block a room.
 *
 * Platform-neutral: the Node server (node.ts) and a future Cloudflare Worker
 * only adapt their WebSockets to `Sock`.
 */

export interface Sock {
  send(data: string): void;
  close(code: number, reason: string): void;
}

export interface Limits {
  /** Largest frame (characters) in either direction. */
  maxFrame: number;
  /** Phones connected to one Wren at the same time. */
  maxPhonesPerRoom: number;
  /** Wren copies connected at the same time. */
  maxRooms: number;
  /** Wren copies online from one network address. */
  maxRoomsPerAddress: number;
  /** New connections (Wren or phone) from one network address per minute. */
  connectsPerMinute: number;
  /** Characters forwarded for one Wren (both ways) per UTC day. */
  bytesPerDay: number;
}

export const DEFAULT_LIMITS: Limits = {
  maxFrame: 1_048_576,
  maxPhonesPerRoom: 8,
  maxRooms: 200,
  maxRoomsPerAddress: 10,
  connectsPerMinute: 60,
  bytesPerDay: 2 * 1024 ** 3,
};

/** Room ids are 16 bytes, base64url (derived from the Wren's key). */
export const ROOM_RE = /^[A-Za-z0-9_-]{22}$/;

export const AUTH_LABEL = 'wren-relay-v2\n';

/** Close codes (4000-4999 are free for applications). */
export const CLOSE = {
  replaced: 4000,
  /** The Wren's proof didn't check out (or an old Wren that sends an access key). */
  badKey: 4001,
  badFrame: 4002,
  kicked: 4003,
  noHost: 4004,
  full: 4005,
  /** This Wren used its data for today. */
  daily: 4006,
  /** The server's owner blocked this Wren. */
  blocked: 4007,
  /** Too many connections from one address. */
  busy: 4008,
  tooBig: 4009,
} as const;

interface Room {
  host: Sock | null;
  address: string;
  phones: Map<number, Sock>;
}

export function b64url(bytes: Uint8Array): string {
  let s = '';
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

export function unb64url(s: string): Uint8Array | null {
  if (!/^[A-Za-z0-9_-]*$/.test(s)) return null;
  try {
    const bin = atob(s.replace(/-/g, '+').replace(/_/g, '/') + '='.repeat((4 - (s.length % 4)) % 4));
    return Uint8Array.from(bin, (c) => c.charCodeAt(0));
  } catch {
    return null;
  }
}

/** The room that belongs to a Wren's public key. */
export async function roomFor(pub: Uint8Array): Promise<string> {
  const h = new Uint8Array(await crypto.subtle.digest('SHA-256', pub));
  return b64url(h.subarray(0, 16));
}

/** Checks a Wren's answer to the relay's challenge; returns its room or null. */
export async function checkProof(nonce: string, pubB64: unknown, sigB64: unknown): Promise<string | null> {
  if (typeof pubB64 !== 'string' || typeof sigB64 !== 'string') return null;
  const pub = unb64url(pubB64);
  const sig = unb64url(sigB64);
  if (!pub || !sig || pub.length !== 65 || pub[0] !== 4 || sig.length !== 64) return null;
  try {
    const key = await crypto.subtle.importKey('raw', pub, { name: 'ECDSA', namedCurve: 'P-256' }, false, ['verify']);
    const ok = await crypto.subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, key, sig, new TextEncoder().encode(AUTH_LABEL + nonce));
    return ok ? await roomFor(pub) : null;
  } catch {
    return null;
  }
}

function parse(data: string): Record<string, unknown> | null {
  try {
    const v = JSON.parse(data);
    return v && typeof v === 'object' && !Array.isArray(v) ? v : null;
  } catch {
    return null;
  }
}

const day = (now: number) => Math.floor(now / 86_400_000);

export class Relay {
  private rooms = new Map<string, Room>();
  private nextPhone = 1;
  private limits: Limits;
  private blocked = new Set<string>();
  /** Data used today, per room (kept while the room is offline, so reconnecting doesn't reset it). */
  private usage = new Map<string, { day: number; bytes: number }>();
  /** Recent connection times per address. */
  private connects = new Map<string, number[]>();
  /** For tests. */
  now: () => number = () => Date.now();

  constructor(limits: Partial<Limits> = {}) {
    this.limits = { ...DEFAULT_LIMITS, ...limits };
  }

  stats() {
    let phones = 0;
    for (const r of this.rooms.values()) phones += r.phones.size;
    return { rooms: this.rooms.size, phones };
  }

  /** Rooms the server's owner blocked (from a file, see node.ts). Online ones are closed. */
  setBlocked(rooms: Iterable<string>) {
    this.blocked = new Set([...rooms].filter((r) => ROOM_RE.test(r)));
    for (const [id, r] of this.rooms) if (this.blocked.has(id)) r.host?.close(CLOSE.blocked, 'blocked on this relay');
  }

  /** False (and the connection is refused) when one address connects too often. */
  allowConnect(address: string): boolean {
    const now = this.now();
    const recent = (this.connects.get(address) ?? []).filter((t) => now - t < 60_000);
    if (recent.length >= this.limits.connectsPerMinute) {
      this.connects.set(address, recent);
      return false;
    }
    recent.push(now);
    this.connects.set(address, recent);
    if (this.connects.size > 10_000) {
      for (const [a, ts] of this.connects) if (!ts.some((t) => now - t < 60_000)) this.connects.delete(a);
    }
    return true;
  }

  /** Counts forwarded data; false when the room used its share for today. */
  private spend(room: string, n: number): boolean {
    const today = day(this.now());
    let u = this.usage.get(room);
    if (!u || u.day !== today) {
      u = { day: today, bytes: 0 };
      this.usage.set(room, u);
      if (this.usage.size > 5_000) for (const [k, v] of this.usage) if (v.day !== today) this.usage.delete(k);
    }
    u.bytes += n;
    return u.bytes <= this.limits.bytesPerDay;
  }

  private overToday(room: string): boolean {
    const u = this.usage.get(room);
    return !!u && u.day === day(this.now()) && u.bytes > this.limits.bytesPerDay;
  }

  /** The room used its data for today: close Wren and its phones. */
  private stopForToday(room: string) {
    const r = this.rooms.get(room);
    r?.host?.close(CLOSE.daily, 'daily limit reached');
  }

  // ---------------- Wren (host) ----------------

  /** A Wren connected. Returns handlers for its frames and its close. */
  host(sock: Sock, address = '') {
    let room: string | null = null;
    let authing = false;
    let closed = false;
    const nonce = b64url(crypto.getRandomValues(new Uint8Array(32)));
    sock.send(JSON.stringify({ t: 'hi', v: 2, n: nonce }));
    const onMessage = async (data: string) => {
      if (data.length > this.limits.maxFrame) return sock.close(CLOSE.tooBig, 'frame too big');
      const m = parse(data);
      if (!m) return sock.close(CLOSE.badFrame, 'bad frame');
      if (room === null) {
        if (m.t !== 'auth' || authing) return sock.close(CLOSE.badFrame, 'auth first');
        authing = true;
        if (m.v !== 2) return sock.close(CLOSE.badKey, 'this relay needs a newer Wren');
        const id = await checkProof(nonce, m.pub, m.sig);
        if (!id) return sock.close(CLOSE.badKey, 'proof not accepted');
        if (closed) return;
        if (this.blocked.has(id)) return sock.close(CLOSE.blocked, 'blocked on this relay');
        if (this.overToday(id)) return sock.close(CLOSE.daily, 'daily limit reached');
        let r = this.rooms.get(id);
        if (!r) {
          if (this.rooms.size >= this.limits.maxRooms) return sock.close(CLOSE.full, 'relay full');
          let fromHere = 0;
          for (const x of this.rooms.values()) if (x.address === address) fromHere++;
          if (address && fromHere >= this.limits.maxRoomsPerAddress) return sock.close(CLOSE.busy, 'too many computers from this network');
          r = { host: null, address, phones: new Map() };
          this.rooms.set(id, r);
        }
        // The same Wren reconnecting (e.g. after a network change) replaces its old connection.
        if (r.host) r.host.close(CLOSE.replaced, 'replaced by a newer connection');
        r.host = sock;
        r.address = address;
        room = id;
        sock.send(JSON.stringify({ t: 'ok', room: id }));
        for (const [c, p] of r.phones) {
          sock.send(JSON.stringify({ t: 'open', c }));
          p.send(JSON.stringify({ t: 'host', on: true }));
        }
        return;
      }
      const r = this.rooms.get(room);
      if (!r || r.host !== sock) return;
      if (m.t === 'msg' && typeof m.c === 'number' && typeof m.d === 'string') {
        if (!this.spend(room, m.d.length)) return this.stopForToday(room);
        r.phones.get(m.c)?.send(JSON.stringify({ t: 'msg', d: m.d }));
      } else if (m.t === 'kick' && typeof m.c === 'number') {
        const p = r.phones.get(m.c);
        r.phones.delete(m.c);
        p?.close(CLOSE.kicked, 'closed by Wren');
      }
    };
    const onClose = () => {
      closed = true;
      if (room === null) return;
      const r = this.rooms.get(room);
      if (!r || r.host !== sock) return;
      r.host = null;
      // Phones wait for Wren on their own (they reconnect); the room goes away.
      for (const p of r.phones.values()) p.close(CLOSE.noHost, 'Wren went offline');
      this.rooms.delete(room);
    };
    return { onMessage, onClose };
  }

  // ---------------- phones ----------------

  /** A phone connected to `room`. Returns null (and closes it) if that Wren isn't online. */
  phone(sock: Sock, room: string) {
    const r = ROOM_RE.test(room) ? this.rooms.get(room) : undefined;
    if (!r?.host) {
      sock.send(JSON.stringify({ t: 'host', on: false }));
      sock.close(CLOSE.noHost, 'Wren is offline');
      return null;
    }
    if (r.phones.size >= this.limits.maxPhonesPerRoom) {
      sock.close(CLOSE.full, 'too many phones');
      return null;
    }
    const c = this.nextPhone++;
    r.phones.set(c, sock);
    sock.send(JSON.stringify({ t: 'host', on: true }));
    r.host.send(JSON.stringify({ t: 'open', c }));
    const onMessage = (data: string) => {
      if (data.length > this.limits.maxFrame) return sock.close(CLOSE.tooBig, 'frame too big');
      const m = parse(data);
      if (!m || m.t !== 'msg' || typeof m.d !== 'string') return sock.close(CLOSE.badFrame, 'bad frame');
      if (r.phones.get(c) !== sock) return;
      if (!this.spend(room, m.d.length)) return this.stopForToday(room);
      r.host?.send(JSON.stringify({ t: 'msg', c, d: m.d }));
    };
    const onClose = () => {
      if (r.phones.get(c) !== sock) return;
      r.phones.delete(c);
      r.host?.send(JSON.stringify({ t: 'close', c }));
    };
    return { onMessage, onClose };
  }
}
