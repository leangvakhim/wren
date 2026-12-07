// Checks that the relay's TypeScript parses, without running it:
//   node --no-warnings relay/scripts/check.mjs relay/src
// Used by GitHub Actions before uploading, and by the server before it
// restarts the relay with uploaded code (website/deploy/systemd/wren-relay-update.service).
// (`node --check` alone accepts broken TypeScript on Node 24.)
import { stripTypeScriptTypes } from 'node:module';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const dir = process.argv[2];
if (!dir) {
  console.error('usage: node relay/scripts/check.mjs <folder with .ts files>');
  process.exit(2);
}
const tmp = mkdtempSync(join(tmpdir(), 'wren-relay-check-'));
let bad = 0;
try {
  const files = readdirSync(dir).filter((f) => f.endsWith('.ts'));
  if (!files.length) throw new Error(`no .ts files in ${dir}`);
  for (const f of files) {
    try {
      const js = stripTypeScriptTypes(readFileSync(join(dir, f), 'utf8'));
      const out = join(tmp, f.replace(/\.ts$/, '.mjs'));
      writeFileSync(out, js);
      execFileSync(process.execPath, ['--check', out], { stdio: 'pipe' });
    } catch (e) {
      bad++;
      console.error(`${f}: ${String(e.stderr || e.message).split('\n').slice(0, 6).join('\n')}`);
    }
  }
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
if (bad) process.exit(1);
console.log('The relay code parses.');
