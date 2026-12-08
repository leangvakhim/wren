import type Katex from 'katex';
import './math.css';

/**
 * Formulas in answers ($…$, $$…$$, \(…\), \[…\]) drawn with KaTeX, which
 * ships inside Wren (fonts included) and loads the first time a formula
 * shows up. Until then a formula shows as its source. KaTeX gets
 * `trust: false`, so commands like \href or \includegraphics are refused.
 */
export const mathState = $state({ ready: false });

let katex: typeof Katex | null = null;
let loading: Promise<void> | null = null;

export function loadMath(): Promise<void> {
  loading ??= Promise.all([import('katex'), import('katex/dist/katex.min.css')])
    .then(([m]) => {
      katex = m.default;
      mathState.ready = true;
    })
    .catch(() => {
      loading = null;
    });
  return loading;
}

const cache = new Map<string, string>();

export const escapeHtml = (s: string) =>
  s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);

const COPY_ICON =
  '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>';
const WARN =
  '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 9v4M12 17h.01"/><path d="M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0Z"/></svg>';

/**
 * HTML for one formula. `raw` is the formula as written (with its markers),
 * `tex` what's between them. Reading `mathState.ready` here makes callers
 * re-render once KaTeX has loaded.
 */
export function mathHtml(tex: string, raw: string, display: boolean): string {
  if (!mathState.ready || !katex) {
    void loadMath();
    return `<span class="mathsrc${display ? ' d' : ''}">${escapeHtml(raw)}</span>`;
  }
  const key = `${display ? 'D' : 'I'}${tex}`;
  let html = cache.get(key);
  if (html === undefined) {
    try {
      html = katex.renderToString(tex, {
        displayMode: display,
        throwOnError: true,
        trust: false,
        strict: 'ignore',
        maxSize: 40,
        maxExpand: 500,
        output: 'htmlAndMathml',
      });
    } catch (e) {
      const why = String((e as Error)?.message ?? e).replace(/^KaTeX parse error:\s*/, '');
      html = display
        ? `<span class="matherr" role="note"><span class="why">${WARN}Couldn't draw this formula: ${escapeHtml(why)}</span><code>${escapeHtml(raw)}</code></span>`
        : `<code class="matherr-i" title="${escapeHtml(`Couldn't draw this formula: ${why}`)}">${escapeHtml(raw)}</code>`;
      remember(key, html);
      return html;
    }
    remember(key, html);
  }
  if (!display) return html;
  return (
    `<span class="mathblock" data-tex="${escapeHtml(raw)}">` +
    `<span class="mathscroll" tabindex="0" role="group" aria-label="Formula">${html}</span>` +
    `<button type="button" class="mathcopy" aria-label="Copy LaTeX" title="Copy LaTeX">${COPY_ICON}<span>Copy LaTeX</span></button>` +
    `</span>`
  );
}

function remember(key: string, html: string) {
  if (cache.size > 400) cache.delete(cache.keys().next().value!);
  cache.set(key, html);
}

/** One formula found in plain text. */
export interface MathMatch {
  raw: string;
  tex: string;
  display: boolean;
}

/**
 * A formula starting exactly at the beginning of `src`, or null.
 * A single `$` needs a non-space right after it and right before the closing
 * `$`, which isn't followed by a digit, so "$5 and $10" stays text.
 */
export function matchMath(src: string): MathMatch | null {
  let m = /^\$\$([\s\S]+?)\$\$/.exec(src);
  if (m) return { raw: m[0], tex: m[1].trim(), display: true };
  m = /^\\\[([\s\S]+?)\\\]/.exec(src);
  if (m) return { raw: m[0], tex: m[1].trim(), display: true };
  m = /^\\\(([\s\S]+?)\\\)/.exec(src);
  if (m) return { raw: m[0], tex: m[1].trim(), display: false };
  m = /^\$(?![\s$])((?:\\.|[^\\$\n])+?)(?<![\s\\])\$(?!\d)/.exec(src);
  if (m) return { raw: m[0], tex: m[1], display: false };
  return null;
}

/** Where the next formula could start (for the Markdown tokenizer). */
export const mathStart = (src: string) => {
  const i = src.search(/\$|\\[([]/);
  return i < 0 ? undefined : i;
};

/**
 * Plain text (question forms) with its formulas drawn: everything else is
 * escaped, so the result is safe for {@html}.
 */
export function textWithMath(text: string): string {
  let out = '';
  let i = 0;
  while (i < text.length) {
    const rest = text.slice(i);
    const at = mathStart(rest);
    if (at === undefined) {
      out += escapeHtml(rest);
      break;
    }
    out += escapeHtml(rest.slice(0, at));
    i += at;
    const m = text[i - 1] === '\\' ? null : matchMath(text.slice(i));
    if (m) {
      out += mathHtml(m.tex, m.raw, false);
      i += m.raw.length;
    } else {
      out += escapeHtml(text[i]);
      i += 1;
    }
  }
  return out;
}

/**
 * Takes the formulas out of Markdown text before it's parsed, so their `_`,
 * `*` and `\` never meet Markdown (an italic sentence holding `$k^*$`
 * would otherwise end at that `*`). Each formula becomes \uE000<n>\uE001 (private-use characters).
 * Code (fenced blocks and `spans`) is left alone.
 */
export function protectMath(src: string): { text: string; items: MathMatch[] } {
  src = src.replace(/[\uE000\uE001]/g, '');
  const items: MathMatch[] = [];
  let out = '';
  let i = 0;
  let lineStart = true;
  let fence: string | null = null;
  while (i < src.length) {
    if (lineStart) {
      const end = src.indexOf('\n', i);
      const line = src.slice(i, end < 0 ? src.length : end + 1);
      const f = /^ {0,3}(`{3,}|~{3,})/.exec(line);
      if (fence) {
        if (f && f[1][0] === fence[0] && f[1].length >= fence.length && /^ {0,3}(`+|~+)[ \t]*\r?\n?$/.test(line)) fence = null;
        out += line;
        i += line.length;
        continue;
      }
      if (f) {
        fence = f[1];
        out += line;
        i += line.length;
        continue;
      }
      lineStart = false;
    }
    const c = src[i];
    if (c === '\n') {
      out += c;
      i++;
      lineStart = true;
      continue;
    }
    if (c === '`') {
      const run = /^`+/.exec(src.slice(i))![0];
      const close = new RegExp(`(?<!\`)${run}(?!\`)`, 'g');
      close.lastIndex = i + run.length;
      const m = close.exec(src);
      const stop = m ? m.index + run.length : i + run.length;
      out += src.slice(i, stop);
      i = stop;
      continue;
    }
    if (c === '\\' && src[i + 1] !== '(' && src[i + 1] !== '[') {
      out += src.slice(i, i + 2);
      i += 2;
      continue;
    }
    if (c === '$' || c === '\\') {
      const m = matchMath(src.slice(i));
      if (m) {
        out += `\uE000${items.length}\uE001`;
        items.push(m);
        i += m.raw.length;
        continue;
      }
    }
    out += c;
    i++;
  }
  return { text: out, items };
}
