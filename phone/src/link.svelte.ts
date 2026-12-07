import { b64, connect, newDeviceKey, parsePairFragment, parseWrenId, random, unb64, type PairInfo } from './protocol';
import { forgetPairing, loadPairing, savePairing, type Pairing } from './store';
import type { FromWren, PhoneApp, PhoneLock, PhoneMsg, PhonePaneMeta, PhoneRequest, Uploaded } from '../../src/lib/remoteTypes';

export type Stage =
  | 'loading'
  /** Not paired, no pairing link. */
  | 'unpaired'
  /** A pairing link was opened: ask before pairing. */
  | 'offer'
  | 'connecting'
  /** Waiting for "Allow" on the computer. */
  | 'waiting'
  | 'ready'
  | 'offline'
  | 'denied';

export interface PaneState {
  meta: PhonePaneMeta;
  ids: number[];
  byId: Record<number, PhoneMsg>;
}

export const link = $state<{
  stage: Stage;
  why: string;
  host: string;
  version: string;
  vapid: string;
  pushKinds: string[];
  app: PhoneApp | null;
  panes: Record<number, PaneState>;
  offer: PairInfo | null;
  /** Wren answered at least once on this connection. */
  everReady: boolean;
  /** When Wren on the computer was last heard from (ms; 0 = never), kept on this phone. */
  lastSeen: number;
  /** Wren wants Face ID / the authenticator code / the computer's OK first. */
  lock: PhoneLock | null;
  /** This Wren's readable name and fixed code (Settings shows them for reconnecting). */
  wren: { name: string; code: string } | null;
  /** This phone has Face ID set up for Wren. */
  passkey: boolean;
  /** Coming back with the Wren id (until Wren says "paired"). */
  reconnecting: boolean;
}>({ stage: 'loading', why: '', host: '', version: '', vapid: '', pushKinds: [], app: null, panes: {}, offer: null, everReady: false, lastSeen: readLastSeen(), lock: null, wren: null, passkey: false, reconnecting: false });

const LAST_SEEN = 'wren.lastSeen';
function readLastSeen(): number {
  try {
    return Number(localStorage.getItem(LAST_SEEN)) || 0;
  } catch {
    return 0;
  }
}
let lastSaved = 0;
function seen() {
  const now = Date.now();
  link.lastSeen = now;
  if (now - lastSaved > 15_000) {
    lastSaved = now;
    try {
      localStorage.setItem(LAST_SEEN, String(now));
    } catch {}
  }
}

/** The relay says Wren isn't connected (computer asleep, Wren closed, or no network there). */
export const computerAway = () => link.why === 'Wren is offline' || link.why === 'Wren went offline';

/** Parts of large answers, by request id. */
const partial = new Map<number, string[]>();

let pairing: Pairing | null = null;
let current: ReturnType<typeof connect> | null = null;
let nextId = 1;
const waiting = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void; timer: ReturnType<typeof setTimeout> }>();
let watching: number | null = null;
let wake: (() => void) | null = null;
let running = false;

const socketUrl = (room: string) => {
  const u = new URL(`./phone?room=${room}`, location.href);
  u.protocol = u.protocol === 'https:' ? 'wss:' : 'ws:';
  u.hash = '';
  return u.href;
};

export function deviceName(): string {
  const ua = navigator.userAgent;
  const device = /iPhone/.test(ua) ? 'iPhone' : /iPad/.test(ua) ? 'iPad' : /Android/.test(ua) ? 'Android phone' : 'Phone';
  const browser = /CriOS|Chrome/.test(ua) ? 'Chrome' : /FxiOS|Firefox/.test(ua) ? 'Firefox' : /Safari/.test(ua) ? 'Safari' : '';
  return browser ? `${device} · ${browser}` : device;
}

export const standalone = () => matchMedia('(display-mode: standalone)').matches || (navigator as { standalone?: boolean }).standalone === true;
export const isIOS = () => /iPhone|iPad|iPod/.test(navigator.userAgent);

export async function boot() {
  const offer = parsePairFragment(location.hash);
  pairing = (await loadPairing()) ?? null;
  if (offer && (!pairing || pairing.room !== offer.room || pairing.hostKey !== offer.hostKey)) {
    link.offer = offer;
    link.stage = 'offer';
    return;
  }
  if (offer) history.replaceState(null, '', location.pathname);
  if (pairing?.pending) {
    // A reconnect that never finished: start over.
    await forgetPairing();
    pairing = null;
  }
  if (pairing) {
    link.host = pairing.host;
    link.wren = pairing.wren ?? null;
    loop();
  } else {
    link.stage = 'unpaired';
  }
}

/** "Paste the pairing link" (for a Home Screen app, which can't open the QR link itself). */
export function usePairLink(text: string): boolean {
  const i = text.indexOf('#');
  const offer = i >= 0 ? parsePairFragment(text.slice(i)) : null;
  if (!offer) return false;
  link.offer = offer;
  link.stage = 'offer';
  return true;
}

export async function pair(name: string) {
  const offer = link.offer;
  if (!offer) return;
  const key = await newDeviceKey();
  const dev = 'ph-' + b64(random(12));
  pairing = { room: offer.room, hostKey: offer.hostKey, dev, key, host: '', name: name.trim() || deviceName() };
  history.replaceState(null, '', location.pathname);
  loop(offer.secret);
}

export interface FoundWren {
  room: string;
  code: string;
  name: string;
  online: boolean;
  /** The code the person typed (null = they typed the name). */
  typed: string | null;
}

/** Looks up a typed Wren id (code or name) on the relay. */
export async function findWren(text: string): Promise<FoundWren> {
  const id = parseWrenId(text);
  if (!id) throw new Error('That isn’t a Wren id. It looks like WREN-XXXX-XXXX-XXXX-XXXX, or a name like amber-falcon-42.');
  const q = 'code' in id ? id.code : id.name;
  let res: Response;
  try {
    res = await fetch(`./api/find?id=${encodeURIComponent(q)}`, { cache: 'no-store' });
  } catch {
    throw new Error('Couldn’t reach Wren’s relay. Check this phone’s internet connection.');
  }
  if (res.status === 404) throw new Error(`No Wren has the id “${q}”. Check it on your computer: Wren → Phone → Connection.`);
  if (res.status === 429) throw new Error('Too many tries from this network. Wait a minute and try again.');
  if (!res.ok) throw new Error('The relay couldn’t look that up right now. Try again in a moment.');
  const f = (await res.json()) as Omit<FoundWren, 'typed'>;
  return { ...f, typed: 'code' in id ? id.code : null };
}

/** Come back to a Wren this phone forgot: the code / Face ID are asked next. */
export async function reconnect(found: FoundWren, name: string) {
  const key = await newDeviceKey();
  const dev = 'ph-' + b64(random(12));
  pairing = { room: found.room, hostKey: '', dev, key, host: '', name: name.trim() || deviceName(), pending: true, code: found.typed, wren: { name: found.name, code: found.code } };
  link.wren = pairing.wren!;
  link.reconnecting = true;
  link.everReady = false;
  link.why = '';
  loop();
}

export async function unpair() {
  running = false;
  current?.close();
  await forgetPairing();
  pairing = null;
  link.stage = 'unpaired';
  link.app = null;
  link.panes = {};
  link.everReady = false;
  link.lock = null;
  link.reconnecting = false;
  link.wren = null;
}

/** Keep a connection to Wren, reconnecting after drops (also when the page comes back). */
async function loop(secret?: string) {
  if (running) return;
  running = true;
  let wait = 1000;
  let pairSecret = secret;
  while (running && pairing) {
    const p = pairing;
    let denied = false;
    current = connect({
      url: socketUrl(p.room),
      hostKey: p.hostKey,
      dev: p.dev,
      key: p.key,
      pair: pairSecret ? { secret: pairSecret, name: p.name } : undefined,
      re: p.pending ? { name: p.name, room: p.room, code: p.code ?? null } : undefined,
      onident: (k) => (p.hostKey = k),
      onstate: (s, why) => {
        if (s === 'denied') denied = true;
        if (s === 'offline' && link.stage === 'denied') return;
        link.stage = s === 'connecting' && link.everReady ? 'offline' : s;
        link.why = why ?? '';
        if (s === 'ready') wait = 1000;
      },
      onmessage: onMessage,
    });
    await current.done;
    current = null;
    for (const [, w] of waiting) {
      clearTimeout(w.timer);
      w.reject(new Error('The connection to Wren dropped. Try again.'));
    }
    waiting.clear();
    partial.clear();
    link.lock = null;
    if (denied) {
      // Refused, removed on the computer, or an old QR code: start over.
      running = false;
      link.stage = 'denied';
      if (!pairSecret) await forgetPairing();
      pairing = null;
      link.reconnecting = false;
      return;
    }
    // Paired: later connections don't need (or have) the secret.
    if (link.everReady) pairSecret = undefined;
    if (!running) return;
    link.stage = 'offline';
    await new Promise<void>((r) => {
      const t = setTimeout(r, wait);
      wake = () => {
        clearTimeout(t);
        r();
      };
    });
    wake = null;
    wait = Math.min(wait * 2, 30_000);
  }
  running = false;
}

/** Try again now (the page came back to the front, or the network returned). */
export function reconnectNow() {
  wake?.();
}

async function onMessage(raw: Record<string, unknown>) {
  const m = raw as unknown as FromWren;
  seen();
  switch (m.t) {
    case 'lock':
      link.lock = m;
      // Nothing of the chats stays on this page while it's locked.
      link.app = null;
      link.panes = {};
      break;
    case 'paired':
      // Back in with the Wren id: from now on this phone is paired (saved).
      if (pairing) {
        pairing.pending = false;
        pairing.code = null;
        pairing.dev = m.device.id;
        pairing.name = m.device.name;
        pairing.host = m.host;
        await savePairing(pairing);
      }
      link.host = m.host;
      link.passkey = m.passkey;
      link.reconnecting = false;
      break;
    case 'unlocked':
      link.lock = null;
      sendVisible();
      request({ op: 'watch', slot: watching }).catch(() => {});
      break;
    case 'ready':
      link.lock = null;
      link.host = m.host;
      link.version = m.version;
      link.vapid = m.vapid;
      link.pushKinds = m.push_kinds ?? [];
      link.everReady = true;
      link.passkey = !!m.passkey;
      if (m.wren) link.wren = m.wren;
      if (pairing && !pairing.pending && (!pairing.host || pairing.host !== m.host || (m.wren && pairing.wren?.name !== m.wren.name))) {
        pairing.host = m.host;
        if (m.wren) pairing.wren = m.wren;
        await savePairing(pairing);
      }
      sendVisible();
      if (watching !== null) request({ op: 'watch', slot: watching }).catch(() => {});
      break;
    case 'app':
      link.app = m;
      for (const k of Object.keys(link.panes)) if (!m.panes.some((p) => p.slot === Number(k))) delete link.panes[Number(k)];
      for (const p of m.panes) if (link.panes[p.slot]) link.panes[p.slot].meta = p;
      break;
    case 'pane': {
      let ps = link.panes[m.slot];
      if (!ps || m.reset) ps = link.panes[m.slot] = { meta: m.meta, ids: [], byId: {} };
      ps.meta = m.meta;
      for (const u of m.upd) ps.byId[u.id] = u;
      ps.ids = m.ids;
      const keep = new Set(m.ids);
      for (const k of Object.keys(ps.byId)) if (!keep.has(Number(k))) delete ps.byId[Number(k)];
      break;
    }
    case 'res': {
      const w = waiting.get(m.id);
      if (!w) break;
      let data = m.data;
      if (m.ok && m.parts !== undefined && m.part !== undefined) {
        const got = partial.get(m.id) ?? [];
        got[m.part] = m.chunk ?? '';
        partial.set(m.id, got);
        if (got.filter((x) => x !== undefined).length < m.parts) break;
        partial.delete(m.id);
        try {
          data = JSON.parse(got.join(''));
        } catch {
          waiting.delete(m.id);
          clearTimeout(w.timer);
          w.reject(new Error('The answer from Wren arrived damaged. Try again.'));
          break;
        }
      }
      waiting.delete(m.id);
      clearTimeout(w.timer);
      if (m.ok) w.resolve(data);
      else w.reject(new Error(m.error ?? 'Wren could not do that.'));
      break;
    }
  }
}

/** Ask Wren to do something; resolves with its answer. */
export function request<T = unknown>(r: PhoneRequest | { op: string; [k: string]: unknown }, timeoutMs = 60_000): Promise<T> {
  if (!current || link.stage !== 'ready') return Promise.reject(new Error('Not connected to Wren.'));
  const id = nextId++;
  const p = new Promise<T>((resolve, reject) => {
    const timer = setTimeout(() => {
      waiting.delete(id);
      reject(new Error("Wren didn't answer in time."));
    }, timeoutMs);
    waiting.set(id, { resolve: resolve as (v: unknown) => void, reject, timer });
  });
  current.send({ t: 'req', id, ...r }).catch((e) => {
    const w = waiting.get(id);
    waiting.delete(id);
    if (w) {
      clearTimeout(w.timer);
      w.reject(e instanceof Error ? e : new Error(String(e)));
    }
  });
  return p;
}

/** The pane on screen (Wren sends its chat while it's watched). */
export function watch(slot: number | null) {
  watching = slot;
  if (link.stage === 'ready') request({ op: 'watch', slot }).catch(() => {});
}

/** Tell Wren whether this page is on screen (no push needed then). */
export function sendVisible() {
  if (link.stage !== 'ready' || !current) return;
  current.send({ t: 'req', id: 0, op: 'visible', on: document.visibilityState === 'visible' }).catch(() => {});
}

// ---- files from the phone ----

const CHUNK = 192 * 1024;

export async function upload(file: File, progress?: (done: number) => void): Promise<Uploaded> {
  const u = b64(random(9));
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (!bytes.length) throw new Error(`"${file.name}" is empty.`);
  let res: unknown = null;
  for (let i = 0; i < bytes.length; i += CHUNK) {
    const end = Math.min(bytes.length, i + CHUNK);
    res = await request({ op: 'upload', u, name: file.name || 'photo.jpg', size: bytes.length, last: end === bytes.length, data: b64(bytes.subarray(i, end)) }, 120_000);
    progress?.(end / bytes.length);
  }
  return res as Uploaded;
}

// ---- push notifications ----

export const pushSupported = () => 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window;

export async function setPush(kinds: string[]) {
  const reg = await navigator.serviceWorker.ready;
  let sub = await reg.pushManager.getSubscription();
  if (!kinds.length) {
    await request({ op: 'push', sub: null, kinds: [] });
    await sub?.unsubscribe();
    link.pushKinds = [];
    return;
  }
  if ((await Notification.requestPermission()) !== 'granted') {
    throw new Error('Notifications are blocked for this page. Allow them in the phone settings.');
  }
  const key = unb64(link.vapid);
  // A subscription made for another Wren (another key) can't be reused.
  const old = sub?.options.applicationServerKey;
  if (sub && old && b64(new Uint8Array(old)) !== link.vapid) {
    await sub.unsubscribe();
    sub = null;
  }
  sub ??= await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
  await request({ op: 'push', sub: sub.toJSON(), kinds });
  link.pushKinds = kinds;
}
