import type { Question } from './types';

/**
 * Lean project memory (Settings → Saving tokens, on by default): small topic
 * files in .wren/memory/ instead of one big CLAUDE.md / AGENTS.md, and tests
 * run only for what changed. The rule itself goes to the AI with every turn
 * (src-tauri providers.rs LEAN_MEMORY_PROMPT); the files are src-tauri memory.rs.
 */

export interface FileLines {
  path: string;
  lines: number;
}

/** src-tauri memory.rs `Status`. */
export interface MemoryStatus {
  skip: boolean;
  lean: boolean;
  files: FileLines[];
  bigTests: FileLines[];
}

/** The "Split this project's memory" bar: what the user chose per project folder. */
type Choice = 'never' | 'done';
const KEY = 'wren.memory.v1';

function load(): Record<string, Choice> {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '{}');
    if (v && typeof v === 'object') return v;
  } catch {}
  return {};
}

export function memoryChoice(cwd: string): Choice | undefined {
  return load()[cwd];
}

export function setMemoryChoice(cwd: string, c: Choice) {
  const all = load();
  all[cwd] = c;
  try {
    localStorage.setItem(KEY, JSON.stringify(all));
  } catch {}
}

/** Offer the split: memory files that aren't lean yet, or large test files. */
export function offerSplit(st: MemoryStatus): boolean {
  return !st.skip && ((!st.lean && st.files.length > 0) || st.bigTests.length > 0);
}

/** Today as YYYY-MM-DD (local), for backup names. */
export function stamp(d = new Date()): string {
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

/** The message that asks the AI to do the split (`shown` in the chat, `cli` to the AI). */
export function splitMessage(st: MemoryStatus, tests: boolean, backups: string[], month = stamp().slice(0, 7)): { shown: string; cli: string } {
  const doMemory = !st.lean && st.files.length > 0;
  const doTests = tests && st.bigTests.length > 0;
  const shown =
    doMemory && doTests
      ? "Split this project's memory into small files in .wren/memory/, and split the large test files."
      : doMemory
        ? "Split this project's memory into small files in .wren/memory/."
        : 'Split the large test files into small ones, and add the test map.';
  const steps: string[] = [];
  if (doMemory) {
    const names = st.files.map((f) => `${f.path} (${f.lines} lines)`).join(', ');
    steps.push(
      `Memory. This project keeps its notes in ${names}.${backups.length ? ` Wren saved copies in ${backups.join(', ')}.` : ''} Reorganise them so an AI reads only what a task needs:
- Create \`.wren/memory/index.md\`: one line on how to use it (read the index, then only the related files), then a table "File | Read it when the task is about".
- Move the content into topic files in \`.wren/memory/\`, one per part or phase of the project (for example \`setup.md\`, \`auth.md\`, \`phase-2-payments.md\`), each under about 60 lines. Also \`status.md\` (what is done, what is next, what is unverified), \`log-${month}.md\` (the session history, one line per session; older months in their own files) and \`tests.md\` (the test map).
- Lose nothing: every fact, decision, command and warning must land in exactly one file. Reword only to shorten.
- Then rewrite CLAUDE.md as a short pointer: the user's must-follow rules (keep them word for word) and the line \`@.wren/memory/index.md\`. Rewrite AGENTS.md (create it if missing) the same way, but instead of the @ line say "Read .wren/memory/index.md first". A GEMINI.md, if there is one, gets the same short pointer.`,
    );
  }
  if (doTests) {
    const list = st.bigTests.map((f) => `${f.path} (${f.lines} lines)`).join(', ');
    steps.push(
      `Tests. These test files are large: ${list}. Split each into small files, one per feature or module, following the project's own test conventions (framework, folders, naming, helpers):
- Move the tests without changing what they check, their names or their assertions; move shared helpers and fixtures into one shared helper file.
- Make sure the test runner still finds every test (config, imports, module declarations). If a file can't be split safely (for example generated tests, or tests that depend on running in one file), leave it and say why.
- Run only the moved tests to show they still pass, and compare the number of tests before and after: it must be the same.
- Write \`.wren/memory/tests.md\`: a table "Feature | Test files | Command that runs only these".`,
    );
  } else if (doMemory) {
    steps.push('Tests. Look at how the project tests and write `.wren/memory/tests.md`: a table "Feature | Test files | Command that runs only these". Don\'t move or change any tests.');
  }
  const cli = `(Task from Wren: lean project memory, to save tokens.)

${steps.map((s, i) => `${i + 1}. ${s}`).join('\n\n')}

${steps.length + 1}. When done, add one line to the log and reply with a short summary: the files you made, what moved where, and the test counts before and after.`;
  return { shown, cli };
}

/**
 * Codex and Antigravity have no question form here: with "Ask me first" they
 * write the questions as a ```wren-questions block (src-tauri ASK_TEXT) and
 * Wren shows a form. Returns the text without the block, and the questions.
 */
export function parseQuestionBlock(text: string): { text: string; questions: Question[] } | null {
  const m = /```wren-questions[ \t]*\r?\n([\s\S]*?)\r?\n?```[ \t]*/.exec(text);
  if (!m) return null;
  let raw: unknown;
  try {
    raw = JSON.parse(m[1]);
  } catch {
    return null;
  }
  const arr = Array.isArray(raw) ? raw : raw && typeof raw === 'object' && Array.isArray((raw as { questions?: unknown }).questions) ? (raw as { questions: unknown[] }).questions : null;
  if (!arr) return null;
  const str = (v: unknown, max: number) => (typeof v === 'string' ? v.trim().slice(0, max) : '');
  const questions: Question[] = [];
  for (const q of arr.slice(0, 12)) {
    if (!q || typeof q !== 'object') continue;
    const o = q as Record<string, unknown>;
    const question = str(o.question, 600);
    if (!question) continue;
    const options = (Array.isArray(o.options) ? o.options : [])
      .slice(0, 8)
      .map((x) => (typeof x === 'string' ? { label: x.trim().slice(0, 200), description: null } : x && typeof x === 'object' ? { label: str((x as Record<string, unknown>).label, 200), description: str((x as Record<string, unknown>).description, 400) || null } : null))
      .filter((x): x is { label: string; description: string | null } => !!x && !!x.label);
    questions.push({ id: `q${questions.length + 1}`, header: str(o.header, 30) || `Question ${questions.length + 1}`, question, options, multi: o.multi === true, other: true, secret: false });
  }
  if (!questions.length) return null;
  return { text: (text.slice(0, m.index) + text.slice(m.index + m[0].length)).trim(), questions };
}

/** The answers as the next message: `"question"="answer"` lines (like Claude's own forms). */
export function answersMessage(questions: Question[], answers: Record<string, string[]>): string {
  const lines = questions.map((q) => `"${q.question}"="${(answers[q.id] ?? []).join(', ') || '(no answer)'}"`);
  return `My answers:\n${lines.join('\n')}`;
}

/** Project folders whose starter files were checked since Wren started (every pane). */
export const memoryStarted = new Set<string>();
