/** Light / dark on this phone: "system" follows the phone; kept in this browser only. */
export type ThemePref = 'system' | 'light' | 'dark';

const KEY = 'wren.theme';
const dark = matchMedia('(prefers-color-scheme: dark)');

export function themePref(): ThemePref {
  try {
    const v = localStorage.getItem(KEY);
    return v === 'light' || v === 'dark' ? v : 'system';
  } catch {
    return 'system';
  }
}

/** Puts the theme on the page and the browser's bars (theme-color). */
export function applyTheme() {
  const pref = themePref();
  const mode = pref === 'system' ? (dark.matches ? 'dark' : 'light') : pref;
  document.documentElement.dataset.theme = mode;
  document.documentElement.style.colorScheme = mode;
  const bar = mode === 'dark' ? '#111216' : '#f6f6f3';
  for (const m of document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')) {
    m.content = bar;
    if (pref !== 'system') m.removeAttribute('media');
  }
}

export function setThemePref(p: ThemePref) {
  try {
    if (p === 'system') localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, p);
  } catch {}
  applyTheme();
}

export function watchSystemTheme() {
  applyTheme();
  dark.addEventListener('change', applyTheme);
}
