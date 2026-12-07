// Feedback form rules shared by Wren and the phone page (no Tauri imports here).
// The receiver (website/feedback/wren_feedback.py) applies the same limits.

export type FeedbackKind = 'bug' | 'idea' | 'other';

/** Exactly what is sent as "technical info". */
export interface Diagnostics {
  app: string;
  os: string;
  clis: Record<string, string | null>;
}

export const FEEDBACK_MAX_FILES = 5;
export const FEEDBACK_MAX_MB = 10;
export const FEEDBACK_MAX_CHARS = 10_000;

export const KINDS: { value: FeedbackKind; label: string; placeholder: string }[] = [
  { value: 'bug', label: 'Bug', placeholder: 'What happened, and what did you expect? Steps to make it happen again help a lot.' },
  { value: 'idea', label: 'Idea', placeholder: 'What would you like Wren to do, and what would it help you with?' },
  { value: 'other', label: 'Something else', placeholder: 'Your message' },
];

export const FACES = [
  { value: 1, face: '😞', label: 'Very unhappy' },
  { value: 2, face: '🙁', label: 'Unhappy' },
  { value: 3, face: '😐', label: 'Okay' },
  { value: 4, face: '🙂', label: 'Happy' },
  { value: 5, face: '😄', label: 'Very happy' },
];

/** The CLIs' names as people know them. */
export const CLI_NAMES: Record<string, string> = { claude: 'Claude Code', codex: 'Codex', agy: 'Antigravity', gh: 'GitHub CLI' };

/** The CLI versions in a fixed order (Claude Code, Codex, Antigravity, GitHub CLI, others). */
export function cliRows(clis: Record<string, string | null>): [string, string | null][] {
  const order = Object.keys(CLI_NAMES);
  const rank = (k: string) => (order.includes(k) ? order.indexOf(k) : order.length);
  return Object.entries(clis)
    .sort(([a], [b]) => rank(a) - rank(b) || a.localeCompare(b))
    .map(([k, v]) => [CLI_NAMES[k] ?? k, v]);
}

/** Same rules as the receiver: pictures, PDFs, text files and zip files. */
export function feedbackFileOk(name: string, mime: string): boolean {
  if (mime.startsWith('image/')) return ['image/png', 'image/jpeg', 'image/gif', 'image/webp'].includes(mime);
  if (mime === 'application/pdf' || mime === 'application/json') return true;
  if (mime === 'application/zip') return /\.zip$/i.test(name);
  return /\.(txt|log|md|csv|json)$/i.test(name);
}

export const EMAIL_RE = /^[^@\s<>()[\]`]+@[^@\s<>()[\]`]+\.[^@\s<>()[\]`]+$/;
