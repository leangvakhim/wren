/**
 * Messages between Wren's window and a paired phone (inside the encrypted
 * phone link; see src-tauri/src/remote). Shared by the desktop UI
 * (remote.svelte.ts) and the phone page (phone/src).
 */
import type { ConversationMeta, Mode, ModelInfo, Msg, Permission, Provider, Question } from './types';

/** What the phone shows about one pane. */
export interface PhonePaneMeta {
  /** Wren's pane slot (0-3); stays the same while the pane is open. */
  slot: number;
  /** Position on the computer's screen (0 = first). */
  pos: number;
  provider: Provider;
  accountId: string;
  accountName: string;
  permission: Permission;
  /** The first built-in skill that is on (the phone picks one). */
  mode: Mode | null;
  /** Every skill that is on (any mix), by name. */
  skillNames?: string[];
  model: string;
  effort: string;
  /** "Opus 5.5", "GPT-6.2-Sol"… ('' = the CLI's default). */
  modelLabel: string;
  cwd: string;
  title: string;
  convId: string | null;
  busy: boolean;
  /** ms, when the current task started (0 = not working). */
  startedAt: number;
  thinking: boolean;
  /** Paused on the computer or the phone (frozen until Resume). */
  paused?: boolean;
  /** ms, when the pause started. */
  pausedAt?: number;
  /** A message waiting to be sent when the task finishes. */
  queued?: string | null;
  waitingFor: 'approval' | 'question' | null;
  /** Waiting for a usage reset before continuing by itself. */
  waitingLimit: { until: number; known: boolean } | null;
  /** The account hit its usage limit: the phone can pick another account. */
  limitHit: boolean;
  /** Why the pane can't work right now (CLI missing, no account…). */
  problem: string | null;
  totals: { input: number; output: number; cost: number; hasCost: boolean };
}

export interface PhoneFile {
  name: string;
  size: number;
  kind: 'image' | 'file';
}

/** A chat message as the phone gets it (long outputs shortened). */
export interface PhoneMsg {
  id: number;
  role: Msg['role'];
  text: string;
  detail?: string;
  result?: string;
  isError?: boolean;
  files?: PhoneFile[];
  durationMs?: number;
  /** Your messages: changed with Edit. */
  edited?: boolean;
  /** Your messages that can be edited (not recaps Wren wrote, not shortened for the phone). */
  editable?: boolean;
  step?: boolean;
  tool?: string;
  approvalState?: Msg['approvalState'];
  autoBy?: string;
  allowSession?: boolean;
  questions?: Question[];
  answers?: Record<string, string[]>;
  questionState?: Msg['questionState'];
}

export interface PhoneAccount {
  id: string;
  provider: Provider;
  name: string;
  usable: boolean;
}

/** Everything the phone's home screen needs. */
export interface PhoneApp {
  t: 'app';
  panes: PhonePaneMeta[];
  /** Panes can still be added on the computer (at most 4). */
  canAdd: boolean;
  accounts: PhoneAccount[];
  installed: Record<Provider, boolean>;
  /** Project folders used recently (newest first). */
  folders: string[];
  defaultFolder: string;
  history: ConversationMeta[];
}

/** One pane's chat: `ids` = every message in order; `upd` = the ones that changed. */
export interface PhonePane {
  t: 'pane';
  slot: number;
  meta: PhonePaneMeta;
  ids: number[];
  upd: PhoneMsg[];
  /** The phone should forget what it had for this pane. */
  reset?: boolean;
}

export interface PhoneReady {
  t: 'ready';
  host: string;
  version: string;
  vapid: string;
  device: { id: string; name: string };
  push_kinds: string[];
  /** This phone has Face ID set up (older Wren: missing). */
  passkey?: boolean;
  /** This Wren's readable name and fixed code (for reconnecting; older Wren: missing). */
  wren?: { name: string; code: string };
}

/** A phone that came back with the Wren id is paired again (save it now). */
export interface PhonePaired {
  t: 'paired';
  device: { id: string; name: string };
  host: string;
  passkey: boolean;
}

/** The phone must unlock first (src-tauri/src/remote/mod.rs, `Lock`). */
export interface PhoneLock {
  t: 'lock';
  /** code = type the authenticator code; setup = set up the authenticator app (first phone);
   *  register = set up Face ID (Face ID lock on); offer = Face ID offered ("Not now" allowed);
   *  unlock = use Face ID; ask = may ask the person at the computer; asking = they were asked;
   *  reconnect = came back with the Wren id: code or Face ID; which = which paired phone is this. */
  need: 'code' | 'setup' | 'register' | 'offer' | 'unlock' | 'ask' | 'asking' | 'reconnect' | 'which';
  /** The authenticator code works too. */
  code: boolean;
  challenge: string;
  cred: string | null;
  rp: string;
  origin: string;
  user: string;
  name: string;
  host: string;
  /** This Wren's readable name. */
  wren?: string;
  error: string | null;
  /** setup: the authenticator secret (typed in groups) and its otpauth:// link. */
  totp?: { secret: string; uri: string };
  /** reconnect: the passkeys of this computer's phones. */
  creds?: string[];
  /** which: the paired phones, and the one whose Face ID was used. */
  phones?: { id: string; name: string; last_seen: number }[];
  via?: string | null;
}

export interface PhoneUnlocked {
  t: 'unlocked';
}

export interface PhoneRes {
  t: 'res';
  id: number;
  ok: boolean;
  data?: unknown;
  error?: string;
  /** Large answers come in parts: `chunk` = part `part` (0-based) of `parts` of the JSON text of `data`. */
  part?: number;
  parts?: number;
  chunk?: string;
}

export type FromWren = PhoneApp | PhonePane | PhoneReady | PhoneRes | PhoneLock | PhoneUnlocked | PhonePaired;

/** Changes the phone can make to a pane. */
export interface PanePatch {
  provider?: Provider;
  accountId?: string;
  permission?: Permission;
  model?: string;
  effort?: string;
  mode?: Mode | null;
  cwd?: string;
}

export interface NewTask {
  provider: Provider;
  accountId: string;
  permission: Permission;
  model: string;
  effort: string;
  mode: Mode | null;
  cwd: string;
}

/** An attachment the phone uploaded (a private copy in Wren's folder). */
export interface Uploaded {
  path: string;
  name: string;
  size: number;
  mime: string;
  kind: 'image' | 'file';
}

/** Requests from the phone: {t:'req', id, op, ...}. */
export type PhoneRequest =
  | { op: 'watch'; slot: number | null }
  | { op: 'send'; slot: number; text: string; files?: Uploaded[] }
  | { op: 'stop'; slot: number }
  /** Edit one of your messages: everything after it goes and the AI continues from there. `keepFiles` = keep its attached files. */
  | { op: 'edit'; slot: number; msg: number; text: string; keepFiles: boolean }
  | { op: 'pause'; slot: number; paused: boolean }
  | { op: 'approve'; slot: number; msg: number; decision: 'allow' | 'allow_session' | 'deny' | 'retry' | 'keep' }
  | { op: 'answer'; slot: number; msg: number; answers: Record<string, string[]> | null }
  | { op: 'new_chat'; slot: number }
  | { op: 'close'; slot: number }
  | { op: 'config'; slot: number; patch: PanePatch }
  | { op: 'limit'; slot: number; action: 'switch' | 'continue' | 'cancel' | 'dismiss'; accountId?: string }
  | { op: 'new_task'; config: NewTask; text: string; files?: Uploaded[] }
  | { op: 'open_chat'; convId: string }
  | { op: 'models'; provider: Provider; accountId: string }
  /** The pane's project folder, read-only (Wren picks the folder from the pane; paths are inside it). */
  | { op: 'changes'; slot: number }
  | { op: 'diff'; slot: number; path: string }
  | { op: 'files'; slot: number; path: string }
  | { op: 'file'; slot: number; path: string }
  | { op: 'previews'; slot: number }
  | { op: 'preview'; slot: number; path: string }
  /** The technical info the feedback form shows (the computer's Wren, system and CLIs). */
  | { op: 'feedback_info' }
  /** Feedback to Wren's maker, sent by Wren on the computer. `device` = e.g. "iPhone · Safari". */
  | { op: 'feedback'; kind: 'bug' | 'idea' | 'other'; rating: number | null; message: string; email: string; includeDiagnostics: boolean; files?: Uploaded[]; device: string };

export type ModelList = ModelInfo[];

// ---- the pane's project folder (read-only views on the phone) ----

export interface ProjectEntry {
  name: string;
  dir: boolean;
  size: number;
  mtime: number;
}

export interface ProjectListing {
  /** Folder inside the project ('' = the project folder). */
  path: string;
  entries: ProjectEntry[];
  truncated: boolean;
}

export interface ProjectFile {
  kind: 'text' | 'image' | 'binary' | 'too_big';
  name: string;
  path: string;
  size: number;
  mtime: number;
  text: string | null;
  /** data: URL (pictures). */
  data: string | null;
}

export interface ProjectChange {
  path: string;
  status: 'modified' | 'added' | 'deleted' | 'renamed' | 'untracked';
  added: number | null;
  removed: number | null;
}

/** A file the AI edited in this chat (for folders that aren't git projects). */
export interface AiEdit {
  /** Path inside the project when it is inside it, else as the AI wrote it. */
  path: string;
  inside: boolean;
  /** What the edit tools answered, newest last. */
  results: string[];
}

export interface ProjectChanges {
  git: boolean;
  files: ProjectChange[];
  truncated: boolean;
  /** Only when `git` is false. */
  edits?: AiEdit[];
}

export interface PreviewItem {
  path: string;
  name: string;
  kind: 'visual' | 'design';
  mtime: number;
}

export interface PreviewPage {
  /** 'html' = a page, 'react' = a design component. */
  kind: 'html' | 'react';
  name: string;
  text: string;
}
