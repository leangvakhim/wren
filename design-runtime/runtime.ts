/**
 * Wren's design runtime: renders a React design (designs/<name>.jsx or .tsx)
 * in the browser panel, offline. Wren's local server answers
 * `designs/<name>.jsx` with a small page that loads Tailwind (tailwind.js)
 * and this file, then calls `WrenDesign.render("<name>.jsx?raw")`.
 *
 * Built into src-tauri/design-runtime/runtime.js by
 * `npm run build:design` (scripts/build-design-runtime.mjs).
 */
import * as React from 'react';
import * as ReactDOM from 'react-dom';
import * as ReactDOMClient from 'react-dom/client';
import * as JsxRuntime from 'react/jsx-runtime';
import * as Lucide from 'lucide-react';
import * as Recharts from 'recharts';
import { transform } from 'sucrase';

type Mod = Record<string, unknown>;

/** CommonJS view of an ES module, so `import X from` and `import { a } from` both work. */
function cjs(ns: Mod): Mod {
  return { ...ns, __esModule: true, default: (ns as { default?: unknown }).default ?? ns };
}

const MODULES: Record<string, Mod> = {
  react: cjs(React as unknown as Mod),
  'react-dom': cjs(ReactDOM as unknown as Mod),
  'react-dom/client': cjs(ReactDOMClient as unknown as Mod),
  'react/jsx-runtime': cjs(JsxRuntime as unknown as Mod),
  'react/jsx-dev-runtime': cjs(JsxRuntime as unknown as Mod),
  'lucide-react': cjs(Lucide as unknown as Mod),
  recharts: cjs(Recharts as unknown as Mod),
};

export const libraries = Object.keys(MODULES);

function require(name: string): Mod {
  const m = MODULES[name];
  if (m) return m;
  throw new Error(`"${name}" isn't available in Wren designs. Designs can import: react, react-dom, lucide-react and recharts (Tailwind classes work without an import).`);
}

/** Shows what went wrong over the page (the AI can be asked to fix it). */
function showError(title: string, err: unknown) {
  // Only the message: the stack points into the minified runtime.
  const msg = err instanceof Error ? err.message : String(err);
  let box = document.getElementById('wren-design-error');
  if (!box) {
    box = document.createElement('div');
    box.id = 'wren-design-error';
    box.setAttribute('role', 'alert');
    box.style.cssText =
      'position:fixed;inset:0;z-index:2147483647;overflow:auto;padding:24px;background:#fff7f5;color:#3b1d16;font:13px/1.5 ui-sans-serif,system-ui,sans-serif';
    if (matchMedia('(prefers-color-scheme: dark)').matches) box.style.background = '#1f1412', (box.style.color = '#f6dcd5');
    document.body.appendChild(box);
  }
  box.textContent = '';
  const h = document.createElement('strong');
  h.textContent = title;
  h.style.cssText = 'display:block;font-size:15px;margin-bottom:6px';
  const p = document.createElement('p');
  p.textContent = 'Tell the AI in the chat what this says and ask it to fix the design.';
  p.style.cssText = 'margin:0 0 12px;opacity:.8';
  const pre = document.createElement('pre');
  pre.textContent = msg;
  pre.style.cssText = 'white-space:pre-wrap;font:12px/1.5 ui-monospace,SFMono-Regular,Menlo,monospace;margin:0';
  box.append(h, p, pre);
}

class Boundary extends React.Component<{ children?: React.ReactNode }, { err: unknown }> {
  state = { err: null as unknown };
  static getDerivedStateFromError(err: unknown) {
    return { err };
  }
  componentDidCatch(err: unknown) {
    showError('This design stopped with an error', err);
  }
  render() {
    return this.state.err ? null : this.props.children;
  }
}

/** Turns the design's source into a component. */
export function compile(source: string, file: string): React.ComponentType {
  const code = transform(source, {
    transforms: /\.tsx$/i.test(file) ? ['typescript', 'jsx', 'imports'] : ['jsx', 'imports'],
    jsxRuntime: 'automatic',
    production: true,
    filePath: file,
  }).code;
  const module = { exports: {} as Mod };
  new Function('require', 'module', 'exports', 'React', code)(require, module, module.exports, React);
  const ex = module.exports;
  const found = ex.default ?? ex.App ?? Object.values(ex).find((v) => typeof v === 'function');
  if (typeof found !== 'function' && typeof found !== 'object') {
    throw new Error('The design has no component to show. Add `export default function App() { … }`.');
  }
  return found as React.ComponentType;
}

/** Fetch the design's source (`src`, relative to this page) and show it. */
export async function render(src: string) {
  let source: string;
  try {
    const r = await fetch(src, { cache: 'no-store' });
    if (!r.ok) throw new Error(`Couldn't read the design (${r.status}).`);
    source = await r.text();
  } catch (e) {
    watchErrors();
    showError("Couldn't load this design", e);
    return;
  }
  renderSource(source, decodeURIComponent(src.replace(/[?#].*$/, '')));
}

let watching = false;
function watchErrors() {
  if (watching) return;
  watching = true;
  window.addEventListener('error', (e) => showError('This design stopped with an error', e.error ?? e.message));
  window.addEventListener('unhandledrejection', (e) => showError('This design stopped with an error', e.reason));
}

/** Show a design from its source text (`file` = its name, e.g. "pricing.tsx"); used by the phone page's sealed preview. */
export function renderSource(source: string, file: string) {
  watchErrors();
  let App: React.ComponentType;
  try {
    App = compile(source, file);
  } catch (e) {
    showError("This design couldn't be built", e);
    return;
  }
  const root = document.getElementById('root') ?? document.body.appendChild(document.createElement('div'));
  ReactDOMClient.createRoot(root).render(React.createElement(Boundary, null, React.createElement(App)));
}
