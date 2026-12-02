// Builds the offline libraries for Design mode into src-tauri/design-runtime/
// (Wren embeds them in the app and its local server sends them to designs):
//   runtime.js   React, React DOM, Lucide icons, Recharts, Sucrase + renderer
//   tailwind.js  Tailwind CSS's browser build (@tailwindcss/browser)
//   LICENSES.txt the license of every package inside them
// Run with `npm run build:design` after changing design-runtime/ or the
// library versions in package.json.
import { build } from 'vite';
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const out = path.join(root, 'src-tauri', 'design-runtime');
fs.mkdirSync(out, { recursive: true });

await build({ configFile: path.join(root, 'design-runtime', 'vite.config.ts') });

const require = createRequire(path.join(root, 'package.json'));
fs.copyFileSync(require.resolve('@tailwindcss/browser'), path.join(out, 'tailwind.js'));

// Licenses: the packages above and everything they depend on at run time.
const seen = new Map();
function walk(name, from) {
  let dir;
  try {
    dir = path.dirname(createRequire(path.join(from, 'package.json')).resolve(`${name}/package.json`));
  } catch {
    return;
  }
  if (seen.has(dir)) return;
  const pkg = JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8'));
  seen.set(dir, pkg);
  for (const dep of Object.keys(pkg.dependencies ?? {})) walk(dep, dir);
}
for (const top of ['react', 'react-dom', 'lucide-react', 'recharts', 'sucrase', '@tailwindcss/browser']) walk(top, root);

// The output is committed and CI rebuilds it to check it's up to date, so it must come out
// byte for byte the same on every system: plain code-point order (not the locale's), sorted
// folder listings, and LF line endings (some packages ship CRLF license files).
const byCodePoint = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
let text = 'Wren design runtime: third-party licenses\n\n';
for (const [dir, pkg] of [...seen].sort((a, b) => byCodePoint(a[1].name, b[1].name))) {
  const file = fs.readdirSync(dir).sort(byCodePoint).find((f) => /^(licen[cs]e|copying)(\.|$)/i.test(f));
  text += `${'='.repeat(72)}\n${pkg.name} ${pkg.version} (${pkg.license ?? 'see below'})\n${'='.repeat(72)}\n`;
  text += file ? fs.readFileSync(path.join(dir, file), 'utf8').replace(/\r\n?/g, '\n').trim() + '\n\n' : '(no license file in the package)\n\n';
}
fs.writeFileSync(path.join(out, 'LICENSES.txt'), text);

for (const f of fs.readdirSync(out)) console.log(`${f}: ${(fs.statSync(path.join(out, f)).size / 1024).toFixed(0)} KB`);
console.log(`${seen.size} packages`);
