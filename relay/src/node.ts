/**
 * Wren relay on Node (remote.wren.leangvakhim.com, local testing, or your own
 * server). Serves the phone page from ./public and the two WebSocket endpoints:
 *   /host   one Wren (proves it owns its room with its own key; no shared key)
 *   /phone  phones (?room=…); everything they send is end-to-end encrypted
 * and GET /api/find?id=<Wren id or name> (a phone that forgot Wren finds it again).
 *
 * Settings (environment):
 *   PORT             default 8787
 *   HOST             default 127.0.0.1 (use 0.0.0.0 in Docker)
 *   PUBLIC_DIR       default ../public (the built phone page)
 *   WREN_RELAY_BLOCKED  a file with blocked room ids, one per line (# comments);
 *                    read again every minute
 *   WREN_RELAY_CLIENT_HEADER  header with the visitor's address set by the proxy
 *                    in front (Nginx: X-Wren-Client); default: the socket's address
 *   WREN_RELAY_STATE  folder for names.json (Wren names → rooms); default: systemd's
 *                    STATE_DIRECTORY; neither = names are kept in memory only
 *
 * Put it behind HTTPS (e.g. Caddy): phones need HTTPS for encryption,
 * Add to Home Screen and push notifications.
 */
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http';
import { readFile, rename, stat, writeFile } from 'node:fs/promises';
import { readFileSync } from 'node:fs';
import { extname, join, normalize, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { WebSocketServer, type WebSocket } from 'ws';
import { DEFAULT_LIMITS, Relay, type Sock } from './core.ts';

const here = fileURLToPath(new URL('.', import.meta.url));
const PUBLIC = resolve(process.env.PUBLIC_DIR ?? join(here, '..', 'public'));
const PORT = Number(process.env.PORT ?? 8787);
const HOST = process.env.HOST ?? '127.0.0.1';
const BLOCKED = process.env.WREN_RELAY_BLOCKED ?? '';
const CLIENT_HEADER = (process.env.WREN_RELAY_CLIENT_HEADER ?? '').toLowerCase();

if (process.env.WREN_RELAY_KEYS) console.warn('WREN_RELAY_KEYS is no longer used: every Wren proves its own room with its own key.');

const relay = new Relay();

// ---- names (the only thing the relay keeps) ----
const STATE = process.env.WREN_RELAY_STATE ?? process.env.STATE_DIRECTORY?.split(':')[0] ?? '';
const NAMES_FILE = STATE ? join(STATE, 'names.json') : '';
if (NAMES_FILE) {
  try {
    relay.names.load(JSON.parse(readFileSync(NAMES_FILE, 'utf8')));
  } catch (e) {
    if ((e as NodeJS.ErrnoException).code !== 'ENOENT') console.error(`Couldn't read ${NAMES_FILE}: ${(e as Error).message}`);
  }
  let timer: ReturnType<typeof setTimeout> | null = null;
  let writing = Promise.resolve();
  relay.names.save = () => {
    if (timer) return;
    timer = setTimeout(() => {
      timer = null;
      const text = JSON.stringify(relay.names.all());
      writing = writing.then(async () => {
        try {
          await writeFile(NAMES_FILE + '.tmp', text, { mode: 0o600 });
          await rename(NAMES_FILE + '.tmp', NAMES_FILE);
        } catch (e) {
          console.error(`Couldn't save ${NAMES_FILE}: ${(e as Error).message}`);
        }
      });
    }, 1000);
  };
  console.log(`Names: ${Object.keys(relay.names.all()).length} (${NAMES_FILE})`);
} else {
  console.warn('No WREN_RELAY_STATE: Wren names are kept in memory only.');
}

/** The block list: one room id per line (shown in Wren → Phone as "Wren id"). */
let blockedText = '';
async function readBlocked() {
  if (!BLOCKED) return;
  let text = '';
  try {
    text = await readFile(BLOCKED, 'utf8');
  } catch {
    text = '';
  }
  if (text === blockedText) return;
  blockedText = text;
  const rooms = text.split('\n').map((l) => l.replace(/#.*/, '').trim()).filter(Boolean);
  relay.setBlocked(rooms);
  console.log(`Block list: ${rooms.length} room(s)`);
}
void readBlocked();
setInterval(() => void readBlocked(), Number(process.env.WREN_RELAY_BLOCK_CHECK_MS) || 60_000).unref();

const LOOPBACK = new Set(['127.0.0.1', '::1', '::ffff:127.0.0.1']);

/** The visitor's address (for the per-address limits; never stored or logged).
 *  '' = unknown: behind a proxy that doesn't pass it, everyone would look like
 *  127.0.0.1 and share one limit, so the per-address limits are skipped. */
function addressOf(req: IncomingMessage): string {
  if (CLIENT_HEADER) {
    const h = req.headers[CLIENT_HEADER];
    const v = (Array.isArray(h) ? h[0] : h)?.trim();
    return v || '';
  }
  const a = req.socket.remoteAddress ?? '';
  return LOOPBACK.has(a) ? '' : a;
}

const TYPES: Record<string, string> = {
  '.txt': 'text/plain; charset=utf-8',
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json',
  '.webmanifest': 'application/manifest+json',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.ico': 'image/x-icon',
  '.woff2': 'font/woff2',
};

const SECURITY_HEADERS = {
  'Content-Security-Policy':
    "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; connect-src 'self'; worker-src 'self'; manifest-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'; object-src 'none'",
  'X-Content-Type-Options': 'nosniff',
  'Referrer-Policy': 'no-referrer',
  'Cross-Origin-Opener-Policy': 'same-origin',
  'Permissions-Policy': 'camera=(), microphone=(), geolocation=()',
};

/** The sealed preview (phone page → Previews): pages the AI made may run their own
 *  scripts, but only scripts from this relay, and nothing may connect anywhere. */
function previewHeaders(host: string): Record<string, string> {
  const self = /^[A-Za-z0-9.-]+(:\d+)?$/.test(host) ? `https://${host} http://${host}` : "'none'";
  return {
    ...SECURITY_HEADERS,
    'Content-Security-Policy': `default-src 'none'; script-src ${self} 'unsafe-inline' 'unsafe-eval'; style-src ${self} 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; connect-src 'none'; frame-src 'none'; worker-src 'none'; form-action 'none'; base-uri 'none'; object-src 'none'; frame-ancestors ${self}`,
  };
}

async function serveFile(req: IncomingMessage, res: ServerResponse) {
  const url = new URL(req.url ?? '/', 'http://x');
  if (url.pathname === '/api/find') {
    const found = relay.find(url.searchParams.get('id') ?? '', addressOf(req));
    const status = found ? 200 : found === null ? 429 : 404;
    res.writeHead(status, { ...SECURITY_HEADERS, 'Content-Type': 'application/json', 'Cache-Control': 'no-store' });
    return res.end(JSON.stringify(found ?? { error: found === null ? 'busy' : 'not found' }));
  }
  if (url.pathname === '/healthz') {
    res.writeHead(200, { 'Content-Type': 'application/json' });
    return res.end(JSON.stringify(relay.stats()));
  }
  let path = decodeURIComponent(url.pathname);
  if (path.endsWith('/')) path += 'index.html';
  const file = normalize(join(PUBLIC, path));
  if (!file.startsWith(PUBLIC)) {
    res.writeHead(404);
    return res.end();
  }
  try {
    const s = await stat(file);
    if (!s.isFile()) throw new Error('not a file');
    const body = await readFile(file);
    const ext = extname(file);
    res.writeHead(200, {
      ...(path === '/preview.html' ? previewHeaders(req.headers.host ?? '') : SECURITY_HEADERS),
      'Content-Type': TYPES[ext] ?? 'application/octet-stream',
      // The page and service worker always check for updates; hashed assets are kept.
      'Cache-Control': /\/assets\//.test(path) ? 'public, max-age=31536000, immutable' : 'no-cache',
    });
    res.end(body);
  } catch {
    res.writeHead(404, SECURITY_HEADERS);
    res.end('Not found');
  }
}

const server = createServer((req, res) => {
  if (req.method !== 'GET' && req.method !== 'HEAD') {
    res.writeHead(405);
    return res.end();
  }
  serveFile(req, res).catch(() => {
    res.writeHead(500);
    res.end();
  });
});

const wss = new WebSocketServer({ noServer: true, maxPayload: DEFAULT_LIMITS.maxFrame + 1024 });

function adapt(ws: WebSocket): Sock {
  return {
    send: (d) => ws.readyState === ws.OPEN && ws.send(d),
    close: (code, reason) => ws.close(code, reason),
  };
}

const alive = new WeakMap<WebSocket, boolean>();

server.on('upgrade', (req, socket, head) => {
  const url = new URL(req.url ?? '/', 'http://x');
  const origin = req.headers.origin;
  // Phones come from this relay's own page; Wren sends no Origin.
  let sameSite = true;
  try {
    sameSite = !origin || new URL(origin).host === req.headers.host;
  } catch {
    sameSite = false;
  }
  if (!sameSite) return socket.destroy();
  if (url.pathname !== '/host' && url.pathname !== '/phone') return socket.destroy();
  const address = addressOf(req);
  if (address && !relay.allowConnect(address)) {
    socket.write('HTTP/1.1 429 Too Many Requests\r\nConnection: close\r\nContent-Length: 0\r\n\r\n');
    return socket.destroy();
  }
  wss.handleUpgrade(req, socket, head, (ws) => {
    alive.set(ws, true);
    ws.on('pong', () => alive.set(ws, true));
    const sock = adapt(ws);
    const h = url.pathname === '/host' ? relay.host(sock, address) : relay.phone(sock, url.searchParams.get('room') ?? '');
    if (!h) return;
    ws.on('message', (data, isBinary) => {
      if (isBinary) return ws.close(4002, 'text only');
      void h.onMessage(data.toString());
    });
    ws.on('close', () => h.onClose());
    ws.on('error', () => ws.terminate());
  });
});

// Drop connections that stopped answering (e.g. a phone that lost signal).
setInterval(() => {
  for (const ws of wss.clients) {
    if (!alive.get(ws)) {
      ws.terminate();
      continue;
    }
    alive.set(ws, false);
    ws.ping();
  }
}, 30_000).unref();

server.listen(PORT, HOST, () => console.log(`Wren relay on http://${HOST}:${PORT} (phone page from ${PUBLIC})`));
