/**
 * A stand-in for Wren's desktop side (encryption like src-tauri/src/remote),
 * with sample panes, to check the phone page in a browser:
 *   node --experimental-strip-types phone/test/fake-wren.ts <relay base>
 * Prints the pairing link, then one line per phone request.
 * FAKE_LOCK=code|face shows the lock screens (code 123456; Face ID isn't checked
 * here: src-tauri/src/remote/twofa.rs is tested on its own).
 */
import { b64, pairProof, random, unb64 } from '../src/protocol.ts';

const [relay] = process.argv.slice(2);
const LOCK = process.env.FAKE_LOCK ?? '';
const enc = new TextEncoder();
const dec = new TextDecoder();

const host = (await crypto.subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, true, ['deriveBits'])) as CryptoKeyPair;
const hostPub = new Uint8Array(await crypto.subtle.exportKey('raw', host.publicKey));
// Like Wren: its own signing key proves its room to the relay (relay/src/core.ts).
const signer = (await crypto.subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign', 'verify'])) as CryptoKeyPair;
const signerPub = new Uint8Array(await crypto.subtle.exportKey('raw', signer.publicKey));
let room = '';
const secret = random(32);

class Box {
  n = 0n;
  key: CryptoKey;
  constructor(k: CryptoKey) {
    this.key = k;
  }
  iv() {
    const iv = new Uint8Array(12);
    new DataView(iv.buffer).setBigUint64(4, this.n++);
    return iv;
  }
  async seal(t: string) {
    return b64(new Uint8Array(await crypto.subtle.encrypt({ name: 'AES-GCM', iv: this.iv() }, this.key, enc.encode(t))));
  }
  async open(s: string) {
    return dec.decode(await crypto.subtle.decrypt({ name: 'AES-GCM', iv: this.iv() }, this.key, unb64(s)));
  }
}

const conns = new Map<number, { send: Box; recv: Box; q: Promise<unknown>; lock: string | null; dev: string; name: string }>();
const ws = new WebSocket(relay.replace(/^http/, 'ws') + '/host');
const raw = (c: number, d: unknown) => ws.send(JSON.stringify({ t: 'msg', c, d: JSON.stringify(d) }));
async function sendApp(c: number, m: unknown) {
  const s = conns.get(c);
  if (!s) return;
  const p = s.q.then(async () => raw(c, { t: 'e', d: await s.send.seal(JSON.stringify(m)) }));
  s.q = p;
  await p;
}

// ---- sample state ----
const now = Date.now();
const accounts = [
  { id: 'default-claude', provider: 'claude', name: 'Personal', usable: true },
  { id: 'claude-work', provider: 'claude', name: 'Work', usable: true },
  { id: 'default-codex', provider: 'codex', name: 'Codex', usable: true },
];
type M = Record<string, unknown> & { id: number };
const panes: Record<number, { meta: Record<string, unknown>; msgs: M[] }> = {
  0: {
    meta: {
      slot: 0, pos: 0, provider: 'claude', accountId: 'default-claude', accountName: 'Personal', permission: 'manual', mode: null, model: '', effort: '',
      modelLabel: 'Opus 5.5', cwd: '/Users/me/Projects/shop', title: 'Fix the failing checkout test', convId: 'c1', busy: true, startedAt: now - 83_000,
      thinking: false, waitingFor: 'approval', waitingLimit: null, limitHit: false, problem: null, totals: { input: 1200, output: 300, cost: 0.02, hasCost: true },
    },
    msgs: [
      { id: 1, role: 'user', text: 'Fix the failing checkout test' },
      { id: 2, role: 'tool', text: 'Read', detail: 'src/checkout.test.ts', result: '…' },
      { id: 3, role: 'tool', text: 'Bash', detail: 'npm test -- checkout', result: '1 failed', isError: true },
      { id: 4, role: 'assistant', text: 'The total is rounded before tax. Let me run the fix.' },
      { id: 5, role: 'approval', tool: 'Bash', text: 'npm test -- checkout --update', detail: 'Runs the checkout tests', approvalState: 'waiting', allowSession: true },
    ],
  },
  1: {
    meta: {
      slot: 1, pos: 1, provider: 'codex', accountId: 'default-codex', accountName: 'Codex', permission: 'auto', mode: null, model: '', effort: '',
      modelLabel: 'GPT-6.2-Sol', cwd: '/Users/me/Projects/blog', title: 'Add dark mode', convId: 'c2', busy: false, startedAt: 0, thinking: false,
      waitingFor: 'question', waitingLimit: null, limitHit: false, problem: null, totals: { input: 0, output: 0, cost: 0, hasCost: false },
    },
    msgs: [
      { id: 1, role: 'user', text: 'Add dark mode' },
      { id: 2, role: 'tool', text: 'exec_command', detail: 'ls src', result: 'app.css\nmain.ts' },
      { id: 3, role: 'assistant', text: 'Here is the plan:\n\n```css\n:root[data-theme="dark"] { --bg: #111; }\n```\n\nIt follows the **system** setting.', durationMs: 42_000 },
      {
        id: 4, role: 'question', tool: 'Codex', text: '', questionState: 'waiting',
        questions: [{ id: 'q1', header: 'Toggle', question: 'Where should the theme switch go?', options: [{ label: 'Header', description: 'Top right' }, { label: 'Settings page', description: null }], multi: false, other: true, secret: false }],
      },
    ],
  },
};
const history = [
  { id: 'c1', title: 'Fix the failing checkout test', provider: 'claude', accountId: 'default-claude', cwd: '/Users/me/Projects/shop', createdAt: now - 9e5, updatedAt: now - 6e4 },
  { id: 'c2', title: 'Add dark mode', provider: 'codex', accountId: 'default-codex', cwd: '/Users/me/Projects/blog', createdAt: now - 4e6, updatedAt: now - 3.6e6 },
  { id: 'c3', title: 'Explain quicksort', provider: 'antigravity', accountId: 'default-agy', cwd: '/Users/me/Desktop', createdAt: now - 9e7, updatedAt: now - 8.6e7 },
];
const app = () => ({
  t: 'app', panes: Object.values(panes).map((p) => p.meta), canAdd: true, accounts,
  installed: { claude: true, codex: true, antigravity: false }, folders: ['/Users/me/Projects/shop', '/Users/me/Projects/blog', '/Users/me/Desktop'],
  defaultFolder: '/Users/me/Desktop', history,
});
const pane = (slot: number, reset = false) => ({ t: 'pane', slot, meta: panes[slot].meta, ids: panes[slot].msgs.map((m) => m.id), upd: panes[slot].msgs, reset });
const watching = new Map<number, number | null>();

async function onReq(c: number, r: Record<string, unknown>) {
  const conn = conns.get(c);
  if (conn?.lock !== null && conn?.lock !== undefined && !['unlock_code', 'passkey_register', 'passkey_unlock', 'unlock_ask', 'visible'].includes(String(r.op))) {
    return sendApp(c, { t: 'res', id: r.id, ok: false, error: 'Unlock Wren on this phone first.' });
  }
  if (conn && ['unlock_code', 'passkey_register', 'passkey_unlock', 'unlock_ask'].includes(String(r.op))) return unlockOp(c, conn, r);
  console.log('REQ ' + JSON.stringify(r));
  const reply = (data: unknown = null) => sendApp(c, { t: 'res', id: r.id, ok: true, data });
  const slot = r.slot as number;
  switch (r.op) {
    case 'visible':
      return;
    case 'watch':
      watching.set(c, slot);
      if (slot !== null) await sendApp(c, pane(slot, true));
      return reply();
    case 'approve': {
      const m = panes[slot].msgs.find((x) => x.id === r.msg)!;
      m.approvalState = r.decision === 'allow' ? 'allowed' : r.decision === 'allow_session' ? 'allowed_session' : 'denied';
      panes[slot].meta.waitingFor = null;
      panes[slot].msgs.push({ id: 6, role: 'assistant', text: 'Done: the test passes now. ✅' });
      panes[slot].meta.busy = false;
      await reply();
      await sendApp(c, pane(slot));
      return sendApp(c, app());
    }
    case 'answer': {
      const m = panes[slot].msgs.find((x) => x.id === r.msg)!;
      m.questionState = 'answered';
      m.answers = r.answers;
      panes[slot].meta.waitingFor = null;
      await reply();
      return sendApp(c, pane(slot));
    }
    case 'send': {
      const p = panes[slot];
      const id = Math.max(...p.msgs.map((m) => m.id)) + 1;
      p.msgs.push({ id, role: 'user', text: r.text as string });
      p.msgs.push({ id: id + 1, role: 'assistant', text: `You said: *${r.text}*` });
      await reply();
      return sendApp(c, pane(slot));
    }
    case 'models':
      return reply([
        { id: 'opus', label: 'Opus 5.5', efforts: ['low', 'medium', 'high', 'max'], default_effort: 'high', description: 'Best for complex tasks', resolved: 'claude-opus-5-5', is_default: true },
        { id: 'sonnet', label: 'Sonnet 5.5', efforts: ['low', 'medium', 'high'], default_effort: 'medium', description: 'Fast', resolved: 'claude-sonnet-5-5', is_default: false },
      ]);
    case 'new_task': {
      const cfg = r.config as Record<string, string>;
      panes[2] = {
        meta: { ...panes[1].meta, slot: 2, pos: 2, provider: cfg.provider, accountId: cfg.accountId, accountName: 'Work', permission: cfg.permission, cwd: cfg.cwd, title: r.text, convId: 'c9', busy: true, startedAt: Date.now(), waitingFor: null, modelLabel: cfg.model || 'Opus 5.5' },
        msgs: [{ id: 1, role: 'user', text: r.text as string }, { id: 2, role: 'tool', text: 'Grep', detail: 'TODO' }],
      };
      await sendApp(c, app());
      return reply({ slot: 2 });
    }
    case 'upload': {
      const name = r.name as string;
      const mime = /\.png$/i.test(name) ? 'image/png' : /\.txt$/i.test(name) ? 'text/plain' : 'application/octet-stream';
      return reply(r.last ? { path: `/data/attachments/x/${name}`, name, size: r.size, mime, kind: mime.startsWith('image/') ? 'image' : 'file' } : null);
    }
    case 'changes':
      return reply({
        git: true,
        truncated: false,
        files: [
          { path: 'src/cart.ts', status: 'modified', added: 3, removed: 1 },
          { path: 'src/old.ts', status: 'deleted', added: 0, removed: 12 },
          { path: 'README.md', status: 'untracked', added: 4, removed: 0 },
        ],
      });
    case 'diff':
      return reply(
        `diff --git a/${r.path} b/${r.path}\nindex 1..2 100644\n--- a/${r.path}\n+++ b/${r.path}\n@@ -1,3 +1,5 @@\n import { total } from './total';\n-export const tax = 0.1;\n+export const tax = 0.07;\n+export const shipping = 4;\n+// fixed rounding\n export default total;\n`,
      );
    case 'files': {
      const tree: Record<string, { name: string; dir: boolean; size: number; mtime: number }[]> = {
        '': [
          { name: 'src', dir: true, size: 0, mtime: Date.now() - 60_000 },
          { name: 'big.log', dir: false, size: 600_000, mtime: Date.now() - 3_600_000 },
          { name: 'logo.png', dir: false, size: 70, mtime: Date.now() - 7_200_000 },
          { name: 'README.md', dir: false, size: 40, mtime: Date.now() - 120_000 },
        ],
        src: [{ name: 'cart.ts', dir: false, size: 120, mtime: Date.now() - 30_000 }],
      };
      const path = String(r.path ?? '');
      if (!(path in tree)) return sendApp(c, { t: 'res', id: r.id, ok: false, error: "That file isn't shown on the phone." });
      return reply({ path, entries: tree[path], truncated: false });
    }
    case 'file': {
      const path = String(r.path);
      const name = path.split('/').pop();
      if (path === 'big.log') {
        // ~600 KB of text: sent in parts, like Wren's bridge does above 200,000 characters.
        const text = Array.from({ length: 12_000 }, (_, i) => `line ${i + 1} ${'x'.repeat(40)}`).join('\n');
        const json = JSON.stringify({ kind: 'text', name, path, size: text.length, mtime: Date.now(), text, data: null });
        const parts = Math.ceil(json.length / 200_000);
        for (let i = 0; i < parts; i++) await sendApp(c, { t: 'res', id: r.id, ok: true, part: i, parts, chunk: json.slice(i * 200_000, (i + 1) * 200_000) });
        return;
      }
      if (path === 'logo.png')
        return reply({ kind: 'image', name, path, size: 70, mtime: Date.now(), text: null, data: 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==' });
      return reply({ kind: 'text', name, path, size: 40, mtime: Date.now(), text: path === 'src/cart.ts' ? "export const tax = 0.07;\nexport const shipping = 4;\n" : '# Shop\n\nRun npm start.\n', data: null });
    }
    case 'previews':
      return reply([
        { path: 'designs/pricing.jsx', name: 'pricing.jsx', kind: 'design', mtime: Date.now() - 60_000 },
        { path: 'visuals/sort.html', name: 'sort.html', kind: 'visual', mtime: Date.now() - 600_000 },
      ]);
    case 'preview':
      if (r.path === 'visuals/sort.html')
        return reply({
          kind: 'html',
          name: 'sort.html',
          text: `<!doctype html><title>Sort</title><h1 id="h">Bubble sort</h1><p id="net">network: waiting</p><script>document.getElementById('h').textContent += ' ✓ script ran';fetch('https://example.com/steal').then(()=>{document.getElementById('net').textContent='network: OPEN'}).catch(()=>{document.getElementById('net').textContent='network: blocked'});try{localStorage.setItem('x','1');document.title='storage: OPEN'}catch(e){document.title='storage: blocked'}</script>`,
        });
      return reply({
        kind: 'react',
        name: 'pricing.tsx',
        text: `import { useState } from 'react';\nimport { Check } from 'lucide-react';\ntype P = { n: number };\nexport default function App() {\n  const [n, setN] = useState<number>(1);\n  return <div className="p-6"><h1 className="text-2xl font-bold" id="title">Pricing {n}</h1><button id="more" className="mt-4 rounded bg-black px-3 py-2 text-white" onClick={() => setN(n + 1)}><Check size={14} /> More</button></div>;\n}\n`,
      });
    case 'feedback_info':
      return reply({ app: '0.2.9', os: 'macOS 27.2.1 (arm64)', clis: { agy: null, claude: '2.1.310 (Claude Code)', codex: 'codex-cli 0.171.0', gh: null } });
    case 'feedback':
      return reply('20261207-120000-abc123');
    default:
      return reply();
  }
}

function lockMsg(c: { dev: string; name: string }, need: string, error: string | null = null) {
  return { t: 'lock', need, code: LOCK === 'code' || LOCK === 'face', challenge: b64(random(32)), cred: need === 'unlock' ? b64(random(16)) : null, rp: new URL(relay).hostname, origin: new URL(relay).origin, user: b64(enc.encode(c.dev)), name: c.name, host: "Vakhim's MacBook Air", error };
}

async function unlockOp(c: number, conn: { lock: string | null; dev: string; name: string }, r: Record<string, unknown>) {
  const ok = () => sendApp(c, { t: 'res', id: r.id, ok: true, data: null });
  const open = async () => {
    conn.lock = null;
    await sendApp(c, { t: 'unlocked' });
    await sendApp(c, app());
  };
  if (r.op === 'unlock_code') {
    if (r.code !== '123456') return sendApp(c, { t: 'res', id: r.id, ok: false, error: "That code isn't right (or was already used). Type the newest code from your authenticator app." });
    await ok();
    if (LOCK === 'face' && conn.lock === 'code') {
      conn.lock = 'register';
      return sendApp(c, lockMsg(conn, 'register'));
    }
    return open();
  }
  if (r.op === 'passkey_register' || r.op === 'passkey_unlock') {
    console.log(`PASSKEY ${r.op} cred=${String(r.cred ?? '').slice(0, 8)} client=${JSON.parse(new TextDecoder().decode(unb64(String(r.client)))).type}`);
    await ok();
    return open();
  }
  if (r.op === 'unlock_ask') {
    await ok();
    conn.lock = 'asking';
    await sendApp(c, lockMsg(conn, 'asking'));
    setTimeout(() => void open(), 1500);
  }
}

ws.onmessage = async (ev) => {
  const f = JSON.parse(String(ev.data));
  if (f.t === 'hi') {
    const sig = new Uint8Array(await crypto.subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, signer.privateKey, enc.encode('wren-relay-v2\n' + f.n)));
    ws.send(JSON.stringify({ t: 'auth', v: 2, pub: b64(signerPub), sig: b64(sig) }));
    return;
  }
  if (f.t === 'ok') {
    room = f.room;
    console.log(`PAIR ${relay}/#p=${room}.${b64(hostPub)}.${b64(secret)}`);
    return;
  }
  if (f.t === 'close') return conns.delete(f.c);
  if (f.t !== 'msg') return;
  const m = JSON.parse(f.d);
  if (m.t === 'hello') {
    if (m.mac) {
      const ok = b64(await pairProof(secret, unb64(m.pub), unb64(m.n))) === m.mac;
      console.log(`HELLO pair from "${m.name}" proof ${ok ? 'ok' : 'BAD'}`);
      if (!ok) return raw(f.c, { t: 'deny', why: 'expired' });
      raw(f.c, { t: 'wait' });
      await new Promise((r) => setTimeout(r, 1200));
    }
    const nh = random(16);
    const phone = await crypto.subtle.importKey('raw', unb64(m.pub), { name: 'ECDH', namedCurve: 'P-256' }, false, []);
    const shared = await crypto.subtle.deriveBits({ name: 'ECDH', public: phone }, host.privateKey, 256);
    const ikm = await crypto.subtle.importKey('raw', shared, 'HKDF', false, ['deriveBits']);
    const salt = new Uint8Array([...unb64(m.n), ...nh]);
    const okm = new Uint8Array(await crypto.subtle.deriveBits({ name: 'HKDF', hash: 'SHA-256', salt, info: enc.encode('wren-remote-v1') }, ikm, 512));
    const aes = (b: Uint8Array<ArrayBuffer>) => crypto.subtle.importKey('raw', b, 'AES-GCM', false, ['encrypt', 'decrypt']);
    const conn = { send: new Box(await aes(okm.slice(0, 32))), recv: new Box(await aes(okm.slice(32))), q: Promise.resolve() as Promise<unknown>, lock: null as string | null, dev: m.dev, name: m.name ?? 'Phone' };
    conns.set(f.c, conn);
    raw(f.c, { t: 'welcome', n: b64(nh) });
    await sendApp(f.c, { t: 'ready', host: "Vakhim's MacBook Air", version: '0.1.11', vapid: b64(hostPub), device: { id: m.dev, name: m.name ?? '' }, push_kinds: [] });
    if (LOCK) {
      // A new phone types the code first; a paired one uses Face ID.
      conn.lock = m.mac ? 'code' : LOCK === 'face' ? 'unlock' : 'code';
      await sendApp(f.c, lockMsg(conn, conn.lock));
      return;
    }
    await sendApp(f.c, app());
    return;
  }
  if (m.t === 'e') {
    const s = conns.get(f.c);
    if (!s) return;
    const text = await s.recv.open(m.d);
    await onReq(f.c, JSON.parse(text));
  }
};
ws.onclose = (e) => console.log('CLOSED', e.code, e.reason);
