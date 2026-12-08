import { marked, type TokenizerAndRendererExtension } from 'marked';
import DOMPurify from 'dompurify';
import { escapeHtml, mathHtml, mathState, protectMath } from './math.svelte';

marked.setOptions({ gfm: true, breaks: false });

/**
 * Formulas are taken out before Markdown sees them (protectMath) and come
 * back as empty placeholders that are only filled with KaTeX's output after
 * sanitizing (KaTeX needs inline styles and MathML, which the AI's own HTML
 * may not use). The nonce changes per render, so a placeholder typed by the
 * AI can't pull in anything.
 */
let nonce = '';

const mathRef: TokenizerAndRendererExtension = {
  name: 'mathRef',
  level: 'inline',
  start(src) {
    const i = src.indexOf('\uE000');
    return i < 0 ? undefined : i;
  },
  tokenizer(src) {
    const m = /^\uE000(\d+)\uE001/.exec(src);
    if (m) return { type: 'mathRef', raw: m[0], n: m[1] };
  },
  renderer: (tok) => `<span data-wm="${nonce}:${tok.n}"></span>`,
};

marked.use({ extensions: [mathRef] });

/**
 * Model output can repeat text from web pages or files, so it is untrusted.
 * Render markdown, then strip anything active or anything that would load
 * from the network (images, frames, forms, styles).
 */
export function renderMarkdown(text: string): string {
  void mathState.ready; // re-render once KaTeX has loaded
  const { text: md, items } = protectMath(text);
  nonce = Math.random().toString(36).slice(2, 10);
  const html = marked.parse(md, { async: false }) as string;
  let clean = DOMPurify.sanitize(html, {
    FORBID_TAGS: ['img', 'style', 'iframe', 'form', 'input', 'button', 'video', 'audio', 'source', 'object', 'embed', 'svg', 'math', 'link', 'meta'],
    FORBID_ATTR: ['style', 'srcset'],
  });
  // Wren's own copy button on every code block, added after sanitizing (the
  // AI's text can't add buttons). Clicks are handled by the chat (copyCode).
  clean = clean.replace(/<pre>/g, `<div class="codeblock">${COPY_BUTTON}<pre>`).replace(/<\/pre>/g, '</pre></div>');
  if (!items.length) return clean;
  return clean
    .replace(new RegExp(`<span data-wm="${nonce}:(\\d+)"></span>`, 'g'), (_, i) => {
      const m = items[Number(i)];
      return m ? mathHtml(m.tex, m.raw, m.display) : '';
    })
    .replace(/\uE000(\d+)\uE001/g, (_, i) => escapeHtml(items[Number(i)]?.raw ?? ''));
}

const COPY_ICON =
  '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>';
export const CHECK_ICON =
  '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5"/></svg>';
const COPY_BUTTON = `<button type="button" class="copybtn" aria-label="Copy" title="Copy">${COPY_ICON}</button>`;
/** Pencil, for Edit on the messages you sent. */
export const EDIT_ICON =
  '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20h9"/><path d="M16.4 3.6a2.1 2.1 0 1 1 3 3L7 19l-4 1 1-4Z"/></svg>';
export { COPY_ICON };

/** Put text on the clipboard (with a fallback for webviews without the async API). */
export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.setAttribute('readonly', '');
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand('copy');
    ta.remove();
    return ok;
  }
}

/** "Copy LaTeX" on a formula block (added by renderMarkdown): copies the formula as written. */
export async function copyMath(btn: HTMLButtonElement) {
  const tex = btn.closest<HTMLElement>('.mathblock')?.dataset.tex;
  if (!tex) return;
  const ok = await copyText(tex);
  const label = btn.querySelector('span');
  btn.classList.add('copied');
  if (label) label.textContent = ok ? 'Copied' : 'Copy failed';
  setTimeout(() => {
    btn.classList.remove('copied');
    if (label) label.textContent = 'Copy LaTeX';
  }, 2000);
}
