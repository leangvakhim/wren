<script lang="ts">
  import { invoke, Channel } from '@tauri-apps/api/core';
  import { open } from '@tauri-apps/plugin-dialog';
  import { onMount, onDestroy, tick, untrack } from 'svelte';
  import { fade } from 'svelte/transition';
  import Logo from './Logo.svelte';
  import PeckingWren from './PeckingWren.svelte';
  import ModelPicker from './ModelPicker.svelte';
  import SkillsMenu from './SkillsMenu.svelte';
  import ImageSizeMenu from './ImageSizeMenu.svelte';
  import { imageNote } from './imageSizes';
  import SkillIcon from './SkillIcon.svelte';
  import PaneHeader from './PaneHeader.svelte';
  import { SKILLS, isMode, liveSkills, matchSkills, skillById, skillsPayload, slashQuery } from './skills';
  import { answersMessage, memoryChoice, memoryStarted, offerSplit, parseQuestionBlock, setMemoryChoice, splitMessage, stamp, type MemoryStatus } from './leanMemory';
  import QuestionCard from './QuestionCard.svelte';
  import BrowserPanel from './BrowserPanel.svelte';
  import ChangeBlock from './ChangeBlock.svelte';
  import ChangesPanel from './ChangesPanel.svelte';
  import { couldChange, filesChanged, folderKnown, folderRead, namedIn, nothingText, pathFor, shared, untrackedText, withRefs, workEnded, workStarted, type LineRef } from './changes';
  import { applyLimitEvent, dismissedWarnings, levelOf, planLimits, refreshLimits, resetText, usedNow } from './planLimits.svelte';
  import { estimateCost } from './pricing';
  import { getConversation, history, renameConversation, saveConversation } from './history.svelte';
  import { ensureModels, modelLists, modelName, modelsKey } from './models.svelte';
  import { currentModel, modelsFor, startWith } from './myModels.svelte';
  import { settings } from './settings.svelte';
  import { firstLine, notify, type NotifyKind } from './notify.svelte';
  import { buildRecap, formatWait, isLimitMessage, isRecapBubble, parseResetTime } from './limits';
  import FolderIcon from './FolderIcon.svelte';
  import { CHECK_ICON, COPY_ICON, EDIT_ICON, copyMath, copyText, renderMarkdown } from './markdown';
  import { accountLabel, accountsFor, bestAccountId, findAccount, isUsable } from './accounts.svelte';
  import { findGithub, github, githubLabel } from './github.svelte';
  import { paneChanged, pushToPhones, registerPane, remote, unregisterPane, type PaneRemote } from './remote.svelte';
  import type { PhonePaneMeta } from './remoteTypes';
  import { BIRD_WORDS, cardLabel, fmtDuration, groupTurns, stepLabel, type Item as ChatItem } from './chatView';
  import { MODES, PROVIDERS, PERMISSIONS, normalizePermission, type AnswerChanges, type ChangedFile, type ChangeHunk, type Mode, type Permission, type Question, type Attachment, type SentFile, type Conversation, type Msg, type PaneActions, type PaneConfig, type PaneWork, type Provider, type Totals, type UiEvent, type UsageRecord } from './types';

  let {
    paneId,
    index,
    config = $bindable(),
    installed,
    active,
    defaultFolder,
    onactivate,
    onopenaccounts,
    onconv,
    closable = false,
    onclose,
    onwork,
    background = false,
    onleave,
    onmodels,
  }: {
    paneId: string;
    index: number;
    config: PaneConfig;
    installed: Partial<Record<Provider, string | null>>;
    active: boolean;
    defaultFolder: string;
    onactivate: () => void;
    /** Opens the Accounts window (on this AI's tab, or GitHub). */
    onopenaccounts: (tab?: Provider | 'github') => void;
    /** Tells the window which saved conversation this pane shows. */
    onconv?: (id: string | null) => void;
    /** Show the × button (hidden when this is the only pane). */
    closable?: boolean;
    /** Removes this pane from the window; `working` = its task goes on in the background. */
    onclose?: (working: boolean) => void;
    /** Tells the window whether this pane works / is paused (for "Pause all"). */
    onwork?: (w: PaneWork) => void;
    /** The task runs without a pane on screen (this component stays alive, hidden). */
    background?: boolean;
    /** This pane works and something else should be shown here: the window moves
     *  the task to the background and returns the pane that takes its place. */
    onleave?: () => Promise<PaneActions | null>;
    /** Opens Settings → Models on this AI. */
    onmodels?: () => void;
  } = $props();

  // Older saves had one skill in `mode`.
  untrack(() => {
    if (config.mode !== undefined) {
      if (!config.skills && config.mode) config.skills = [config.mode];
      delete config.mode;
    }
    config.skills ??= [];
  });
  const hasSkill = (id: string) => liveSkills(config.skills).includes(id);
  /** The first built-in skill that is on (the phone shows and sets one). */
  const firstMode = (): Mode | null => (liveSkills(config.skills).find(isMode) as Mode | undefined) ?? null;
  /** The pane's settings as the backend reads them (skills with their instructions). */
  function cfgOut() {
    const { mode: _old, ...c } = $state.snapshot(config);
    return { ...c, skills: skillsPayload(c.skills, settings.leanMemory) };
  }

  let messages = $state<Msg[]>([]);
  let busy = $state(false);
  let input = $state('');
  /** Model name the CLI reported (e.g. Antigravity's display name). */
  let reportedModel = $state<string | null>(null);
  const emptyTotals = (): Totals => ({ input: 0, output: 0, cost: 0, hasCost: false, unpriced: false });
  let totals = $state<Totals>(emptyTotals());

  // The saved conversation this pane is showing (local history).
  let convId = $state<string | null>(null);
  /** One record per answered turn (for the Usage window). */
  let usageLog: UsageRecord[] = [];
  /** Last thing the user asked (re-sent after a wait, or carried to another AI). */
  let lastUserText = '';
  /** Files sent with the last message (re-sent by Continue / Allow & retry). */
  let lastUserFiles: SentFile[] = [];

  // ---- files attached to the next message ----
  const MAX_FILES = 10;
  const MAX_FILE_MB = 100;
  let attachments = $state<Attachment[]>([]);
  let dragOver = $state(false);
  /** Image thumbnails by path (also for images in saved conversations). */
  let previews = $state<Record<string, string>>({});
  let viewing = $state<string | null>(null);

  function remember(a: Attachment) {
    if (a.preview) previews[a.path] = a.preview;
  }

  function roomFor(n: number): boolean {
    if (attachments.length + n > MAX_FILES) {
      push({ role: 'error', text: `At most ${MAX_FILES} files per message.` });
      return false;
    }
    return true;
  }

  /** Pasted or dropped files: the raw bytes go to Wren, which keeps a private copy. */
  async function addBlobs(files: File[]) {
    if (!files.length || !roomFor(files.length)) return;
    for (const f of files) {
      const name = f.name || (f.type.startsWith('image/') ? `pasted-image.${f.type.split('/')[1] || 'png'}` : 'pasted-file');
      if (f.size > MAX_FILE_MB * 1024 * 1024) {
        push({ role: 'error', text: `"${name}" is larger than ${MAX_FILE_MB} MB.` });
        continue;
      }
      try {
        const bytes = new Uint8Array(await f.arrayBuffer());
        const a = await invoke<Attachment>('attach_bytes', bytes, { headers: { 'x-file-name': encodeURIComponent(name) } });
        remember(a);
        attachments.push(a);
      } catch (e) {
        push({ role: 'error', text: String(e) });
      }
    }
  }

  /** "Add files…" in the + menu: the system file picker (any file). */
  async function pickFiles() {
    const picked = await open({ multiple: true, directory: false, title: 'Attach files' });
    const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
    if (!paths.length || !roomFor(paths.length)) return;
    for (const p of paths) {
      try {
        const a = await invoke<Attachment>('attach_file', { path: p });
        remember(a);
        attachments.push(a);
      } catch (e) {
        push({ role: 'error', text: String(e) });
      }
    }
  }

  function onPaste(e: ClipboardEvent) {
    const files = [...(e.clipboardData?.files ?? [])];
    if (!files.length) return; // plain text pastes as usual
    e.preventDefault();
    addBlobs(files);
  }

  function onDrop(e: DragEvent) {
    dragOver = false;
    const files = [...(e.dataTransfer?.files ?? [])];
    if (!files.length) return;
    e.preventDefault();
    addBlobs(files);
  }

  const fmtSize = (n: number) => (n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : n >= 1024 ? `${Math.ceil(n / 1024)} KB` : `${n} B`);
  /** Short type label on a file chip: "CSV", "XLSX", "PDF", "ZIP"… */
  const fileTag = (name: string) => (name.includes('.') ? name.split('.').pop()!.slice(0, 5).toUpperCase() : 'FILE');

  /** Files of a sent message (older saves only have image paths). */
  const sentFiles = (m: Msg): SentFile[] =>
    m.files ?? (m.images ?? []).map((p) => ({ path: p, name: p.split(/[\\/]/).pop() ?? 'image', size: 0, mime: 'image/*', kind: 'image' as const }));

  /** Thumbnails of saved conversations are read back from Wren's folder. */
  $effect(() => {
    for (const m of messages) {
      for (const f of sentFiles(m)) {
        const p = f.path;
        if (f.kind !== 'image') continue;
        if (previews[p] === undefined) {
          previews[p] = '';
          invoke<string>('attachment_preview', { path: p })
            .then((url) => (previews[p] = url))
            .catch(() => (previews[p] = 'missing'));
        }
      }
    }
  });
  /** A usage-limit message seen during this turn, handled when the turn ends. */
  let pendingLimit: string | null = null;
  /** Waiting for a usage reset before continuing automatically. */
  let waiting = $state<{ until: number; known: boolean } | null>(null);
  let waitTimer: ReturnType<typeof setTimeout> | undefined;
  let clock = $state(Date.now());
  let clockTimer: ReturnType<typeof setInterval> | undefined;
  let convCreated = 0;
  let convTitle = $state('');
  let sessionId: string | null = null;
  let listEl: HTMLDivElement | undefined = $state();
  let opened = $state(false);
  /** The account the CLI process was last started with (the pane's menu can change later, e.g. when the first account is added). */
  let appliedAccount: string | null = null;
  /** The AI the CLI process was last started with. */
  let appliedProvider: Provider = config.provider;
  /** The conversation moved to another AI that hasn't been told about it yet:
   *  the next message carries a recap (label of the AI it came from). */
  let recapFrom: string | null = null;
  /** The project folder changed during the chat; the next message tells the AI. */
  let folderMoved: { from: string; to: string } | null = null;
  /** You restored an older version of a design in the browser panel: the AI learns it with the next message. */
  let designNote: string | null = null;

  function markApplied() {
    appliedAccount = config.accountId;
    appliedProvider = config.provider;
  }
  let limitHit = $state(false);
  let switchTo = $state('');

  /** Index in `messages` where the current turn's answer starts (for Deep research reports). */
  let turnStart = 0;
  /** When the current turn was sent (ms), to find the pages it made. */
  let turnSentAt = 0;

  // ---- the browser panel next to the chat ----
  let browserOpen = $state(false);
  let browser: BrowserPanel | undefined = $state();
  /** Share of the pane's width the browser takes (drag the divider). */
  let browserShare = $state(0.5);
  let bodyEl: HTMLDivElement | undefined = $state();

  /** Open an address in this pane's browser panel. */
  async function openInBrowser(url: string) {
    browserOpen = true;
    panelTab = 'preview';
    await tick();
    browser?.go(url);
  }

  /** Open a page from the project (e.g. visuals/quicksort.html) in the panel. */
  async function openVisual(path: string) {
    try {
      openInBrowser(await invoke<string>('visual_url', { cwd: config.cwd, path }));
    } catch (e) {
      push({ role: 'error', text: String(e) });
    }
  }

  // ---- what each answer changed in the code (changes.rs, ChangeBlock.svelte) ----
  let panelTab = $state<'preview' | 'code' | 'changes'>('preview');
  /** The project folder before the last message; every end of its task compares with it. */
  let snap: { root: string; tree: string } | null = null;
  let snapFor = -1;
  /** Why there is no `snap` (`Why` in changes.rs), and whether the AI started before it was ready. */
  let snapWhy = '';
  let snapLate = false;
  /** The message went out (it waits for the snapshot first). */
  let snapDone = false;
  /** The first look at a large folder takes a few seconds: shown as the task's status. */
  let preparing = $state(false);
  /** Undone / redone changes the AI doesn't know about yet: sent with the next message. */
  let undoNotes = new Map<string, string>();
  /** Lines you want to ask about, shown above the message box. */
  let refs = $state<LineRef[]>([]);

  const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

  /**
   * Before a message goes out. The first look at a folder may take a while
   * (15 s at most); after that a slow disk holds a message up only for a moment.
   */
  async function beginChanges(turn: number) {
    snap = null;
    snapFor = turn;
    snapWhy = '';
    snapLate = snapDone = false;
    const cwd = config.cwd;
    let ready = false;
    const taking = invoke<{ snap: { root: string; tree: string } | null; why: string | null }>('changes_begin', { cwd })
      .then((r) => {
        if (r.snap) folderRead(cwd);
        if (snapFor !== turn) return;
        snap = r.snap;
        if (!r.snap) snapWhy = r.why ?? 'failed';
        else if (busy) workStarted(paneId, r.snap.root);
      })
      .catch(() => {
        if (snapFor === turn) snapWhy = 'failed';
      })
      .then(() => (ready = true));
    const slow = setTimeout(() => (preparing = snapFor === turn), 500);
    await Promise.race([taking, sleep(folderKnown(cwd) ? 2500 : 15_000)]);
    clearTimeout(slow);
    if (snapFor !== turn) return;
    preparing = false;
    snapLate = !ready;
    snapDone = true;
  }

  /**
   * The task ended (or was stopped): its block goes under the answer. When
   * there is nothing to show, a line says so, or why Wren couldn't look:
   * a missing block is never silent. Returns how many files changed.
   */
  async function recordChanges(): Promise<number> {
    workEnded(paneId);
    // Stopped before the message went out.
    if (!snapDone) {
      snapFor = -1;
      preparing = false;
      return 0;
    }
    const s = snap;
    const turn = snapFor;
    const conv = convId;
    const sentAt = turnSentAt;
    let c: AnswerChanges | null = null;
    let why = s ? '' : snapWhy || 'late';
    if (s) {
      try {
        c = { root: s.root, ...(await invoke<Omit<AnswerChanges, 'root'>>('changes_end', s)), ...(snapLate ? { late: true } : {}) };
      } catch {
        why = 'compare';
      }
    }
    const u = conv === convId ? messages.findIndex((m) => m.id === turn && m.role === 'user') : -1;
    if (u < 0) return 0;
    let end = messages.findIndex((m, i) => i > u && m.role === 'user');
    if (end < 0) end = messages.length;
    const steps = messages.slice(u, end);
    // Another pane worked in the same folder meanwhile: only the files this chat's steps name.
    if (c && shared(paneId, c.root, sentAt)) c = namedIn(c, config.cwd, steps);
    const before = steps.findIndex((m) => m.role === 'changes');
    // The AI went on after the first end (a background command finished): the block is made again.
    if (before >= 0) {
      const old = steps[before].id;
      freshChanges = freshChanges.filter((x) => x.id !== old);
      messages.splice(u + before, 1);
      end--;
    }
    const n = c ? c.files.length + c.more : 0;
    const id = nextId++;
    if (c && n) {
      messages.splice(end, 0, { role: 'changes', id, text: '', changes: c });
      // The badge comes only if you don't see the block at once.
      setTimeout(() => {
        if (byId(id) && !lookingAt(id)) freshChanges = [...freshChanges, { id, n }];
      }, 400);
    } else if (!c) messages.splice(end, 0, { role: 'changes', id, text: untrackedText(why), track: 'off' });
    else if (couldChange(steps) || c.others?.length) messages.splice(end, 0, { role: 'changes', id, text: nothingText(c), track: 'none' });
    persist();
    scrollToEnd();
    return n;
  }

  // ---- the "3 files changed" badge in the header, until you have seen the block ----
  let freshChanges = $state<{ id: number; n: number }[]>([]);
  const freshCount = $derived(freshChanges.reduce((sum, x) => sum + (messages.some((m) => m.id === x.id) ? x.n : 0), 0));
  /** Change blocks that are on the screen now. */
  const inView = new Set<number>();
  const lookingAt = (id: number) => inView.has(id) && !background && document.hasFocus();
  function checkSeen() {
    if (freshChanges.some((x) => lookingAt(x.id))) freshChanges = freshChanges.filter((x) => !lookingAt(x.id));
  }
  function watchBlock(node: HTMLElement, id: number) {
    const io = new IntersectionObserver((es) => {
      if (es[es.length - 1].isIntersecting) inView.add(id);
      else inView.delete(id);
      checkSeen();
    });
    io.observe(node);
    return {
      destroy() {
        io.disconnect();
        inView.delete(id);
      },
    };
  }
  $effect(() => {
    if (!background) untrack(checkSeen);
  });
  /** The badge: go to the oldest block you haven't seen. */
  function goToFresh() {
    const id = freshChanges[0]?.id;
    if (id === undefined) return;
    freshChanges = freshChanges.slice(1);
    pinned = false;
    listEl?.querySelector(`[data-chg="${id}"]`)?.scrollIntoView({ block: 'start', behavior: reduceMotion() ? 'auto' : 'smooth' });
  }
  /** The last answer couldn't be tracked. */
  const untracked = $derived(messages.filter((m) => m.role === 'changes').at(-1)?.track === 'off');

  const answersWithChanges = $derived.by(() => {
    const out: { m: Msg; asked: string }[] = [];
    let asked = '';
    for (const m of messages) {
      if (m.role === 'user') asked = m.text;
      else if (m.role === 'changes' && m.changes) out.push({ m, asked });
    }
    return out;
  });

  function showChanges() {
    freshChanges = [];
    panelTab = 'changes';
    browserOpen = true;
  }

  /** Undo / redo lines of an answer. Returns what couldn't be done ('' = all done). */
  async function undoChanges(m: Msg, picks: { file: ChangedFile; hunks: ChangeHunk[] }[], undo: boolean): Promise<string> {
    if (busy) return 'Wait until the task finishes.';
    const c = m.changes;
    if (!c || !picks.length) return '';
    let failed: { path: string; why: string }[];
    try {
      failed = await invoke('changes_apply', { root: c.root, files: picks.map((p) => ({ ...$state.snapshot(p.file), hunks: $state.snapshot(p.hunks) })), undo });
    } catch (e) {
      return String(e);
    }
    for (const p of picks) {
      if (failed.some((x) => x.path === p.file.path)) continue;
      for (const h of p.hunks) {
        h.undone = undo;
        const key = `${m.id}|${p.file.path}|${h.new}`;
        const what = `${undo ? 'undid' : 'put back'} your change in ${pathFor(config.cwd, c.root, p.file.path)} (around line ${Math.max(1, h.new)})`;
        // Undone and redone before the next message: nothing to tell.
        if (undoNotes.has(key)) undoNotes.delete(key);
        else undoNotes.set(key, what);
      }
    }
    persist();
    return failed.length ? `Couldn't ${undo ? 'undo' : 'redo'} ${failed.map((x) => `${x.path}: ${x.why}`).join('; ')}.` : '';
  }

  function askAbout(m: Msg, r: LineRef) {
    const ref = { ...r, path: pathFor(config.cwd, m.changes!.root, r.path) };
    refs = [...refs.filter((x) => x.path !== ref.path || x.lines !== ref.lines), ref].slice(-6);
    // In a narrow pane the panel covers the message box.
    if (wcls !== 'l' && panelTab === 'changes') browserOpen = false;
    tick().then(() => inputEl?.focus());
  }

  /** Same page twice (relative and full path) counts once. */
  const fullPath = (p: string) => (/^([a-zA-Z]:)?[\\/]/.test(p) ? p : `${config.cwd.replace(/[\\/]+$/, '')}/${p.replace(/^\.\//, '')}`);

  /**
   * After a turn: pages the AI wrote (any .html in its tool calls, or new
   * files in visuals/) get a card. In Visualize mode the newest opens by itself.
   * Designs (designs/) get a new version kept by Wren and a card saying which;
   * in Design mode the newest opens by itself. Images (images/) the same, and
   * Wren exports each new version (Illustrate mode opens the newest).
   */
  async function showNewVisuals() {
    if (!config.cwd) return;
    const designed = new Set<string>();
    let firstDesign: string | null = null;
    try {
      const snaps = await invoke<{ path: string; file: string; version: number; count: number }[]>('design_snapshot', { cwd: config.cwd, since: Math.max(0, turnSentAt - 2000) });
      for (const d of snaps) {
        const full = fullPath(d.path);
        designed.add(full);
        push({ role: 'visual', text: `${d.file} · version ${d.version}`, detail: full });
        firstDesign ??= full;
      }
    } catch {}
    // Pictures Codex's image tool saved this turn (Wren copies them into images/assets/).
    const generated = messages
      .slice(turnStart)
      .filter((m) => m.role === 'tool' && !m.isError && /^(image_gen|generate_image|image_generation)$/i.test(m.text) && m.result && /[\\/]/.test(m.result))
      .map((m) => m.result!.trim());
    let firstImage: string | null = null;
    try {
      type ImageSnap = { path: string; file: string; version: number; export?: { files: string[]; width: number; height: number; dpi: number; note?: string | null } | null; error?: string | null };
      const snaps = await invoke<ImageSnap[]>('image_snapshot', { cwd: config.cwd, since: Math.max(0, turnSentAt - 2000), generated });
      for (const d of snaps) {
        const full = fullPath(d.path);
        designed.add(full);
        const e = d.export;
        const out = e ? ` · ${e.width} × ${e.height} px, ${e.dpi} dpi · exported ${e.files.map((f) => f.split('.').pop()!.toUpperCase()).join(', ')}` : '';
        push({ role: 'visual', text: `${d.file} · version ${d.version}${out}`, detail: full });
        if (e?.note) push({ role: 'notice', text: e.note });
        if (d.error) push({ role: 'notice', text: `${d.file} couldn't be exported: ${d.error}` });
        firstImage ??= full;
      }
    } catch {}
    if (firstDesign || firstImage) browser?.refreshDesign();
    // Newest pages in visuals/ first, then any other .html the AI wrote.
    const paths = new Set<string>();
    try {
      for (const p of await invoke<string[]>('recent_visuals', { cwd: config.cwd, since: Math.max(0, turnSentAt - 2000) })) paths.add(fullPath(p));
    } catch {}
    for (const m of messages.slice(turnStart)) {
      if (m.role !== 'tool' || m.isError || !m.detail) continue;
      if (!/^(write|edit|multiedit|write_to_file|create_file|replace_file_content|apply_patch)$/i.test(m.text)) continue;
      for (const hit of m.detail.matchAll(/([^\s,'"]+\.html?)\b/gi)) paths.add(fullPath(hit[1]));
    }
    let first: string | null = null;
    for (const full of paths) {
      // Designs only get a card when they have a new version (above).
      if (designed.has(full) || /[\\/](designs|images)[\\/][^\\/]+$/.test(full)) continue;
      push({ role: 'visual', text: full.split(/[\\/]/).pop() ?? full, detail: full });
      first ??= full;
    }
    if (first || firstDesign || firstImage) persist();
    if (firstImage && hasSkill('illustrate')) openVisual(firstImage);
    else if (firstDesign && hasSkill('design')) openVisual(firstDesign);
    else if (first && hasSkill('visualize')) openVisual(first);
  }

  /** Drag the divider between the chat and the browser. */
  function dragDivider(e: PointerEvent) {
    const el = bodyEl;
    if (!el) return;
    const target = e.currentTarget as HTMLElement;
    target.setPointerCapture(e.pointerId);
    const r = el.getBoundingClientRect();
    const move = (ev: PointerEvent) => {
      const share = 1 - (ev.clientX - r.left) / r.width;
      browserShare = Math.min(0.8, Math.max(0.2, share));
    };
    const up = () => {
      target.removeEventListener('pointermove', move);
      target.removeEventListener('pointerup', up);
    };
    target.addEventListener('pointermove', move);
    target.addEventListener('pointerup', up);
  }

  function nudgeDivider(e: KeyboardEvent) {
    if (e.key === 'ArrowLeft') browserShare = Math.min(0.8, browserShare + 0.05);
    else if (e.key === 'ArrowRight') browserShare = Math.max(0.2, browserShare - 0.05);
  }

  /** "Browser for the AI" switched: the CLI restarts with (or without) the tool; the conversation continues. */
  async function changeAiBrowser() {
    try {
      if (opened) await invoke('set_ai_browser', { paneId, on: !!config.aiBrowser });
      push({
        role: 'info',
        text: config.aiBrowser
          ? `Browser for the AI is on. ${providerLabel} can open pages in its own Chrome window${config.permission === 'manual' ? ' (it asks first)' : ''}. The first start downloads the browser tool.`
          : 'Browser for the AI is off.',
      });
      scrollToEnd(true);
    } catch (e) {
      push({ role: 'error', text: String(e) });
    }
  }
  /** Claude sent fresh limit numbers during this turn. */
  let sawLimitEvent = false;
  /** Ticks every minute so "resets in …" and reset windows stay current. */
  let now = $state(Date.now());
  /** The model is thinking (Claude/Codex report it); cleared when text or a tool call arrives. */
  let thinking = $state(false);
  /** When the current turn started, for the "Working… 0:42" timer. */
  let turnStartedAt = $state(0);
  let tickNow = $state(Date.now());
  let tickTimer: ReturnType<typeof setInterval> | undefined;
  /** The final answer of the latest turn. */
  function lastAnswer(): string {
    for (let i = messages.length - 1; i >= 0 && messages[i].role !== 'user'; i--) {
      if (messages[i].role === 'assistant' && messages[i].text.trim()) return messages[i].text;
    }
    return '';
  }

  /** Stop was pressed: late lines from the stopped CLI don't make the pane work again. */
  let stopped = false;

  // ---- Pause / Resume: the CLI and its commands are frozen where they are ----
  let paused = $state(false);
  /** When the current pause started (ms). */
  let pausedAt = $state(0);
  let pauseReminder: ReturnType<typeof setTimeout> | undefined;
  /** A pause of 30 s or more happened during this task (the AI's connection may have dropped). */
  let longPause = false;
  /** Wren already sent "continue" once after a dropped connection (no loops). */
  let autoContinued = false;
  /** A message sent while paused: it goes out when the task finishes. */
  let queued = $state<{ text: string; files: SentFile[] } | null>(null);

  $effect(() => {
    onwork?.({
      busy,
      paused,
      waiting: !!waiting,
      needs: waitingQuestion ? 'question' : waitingApproval ? 'approval' : limitHit ? 'limit' : null,
      ask: pendingAsk,
      provider: config.provider,
      title: headerTitle || 'New conversation',
      since: turnStartedAt,
      now: busy ? (lastStep ?? (thinking ? 'Thinking' : 'Working')) : '',
      // A task that ends with an error says so in the background list.
      failed: !busy && messages.filter((m) => m.role !== 'changes').at(-1)?.role === 'error',
    });
  });
  const pendingAsk = $derived.by(() => {
    const m = messages.find((x) => x.role === 'approval' && x.approvalState === 'waiting');
    return m?.approvalId && m.tool !== 'ExitPlanMode' ? { id: m.id, title: `${m.tool}: ${m.text}` } : null;
  });
  /** Allow / Deny from the background list. */
  export async function answerAsk(id: number, allow: boolean) {
    const m = byId(id);
    if (m?.approvalState === 'waiting') await answerApproval(m, allow ? 'allow' : 'deny');
  }
  /** What the AI does right now, for the background list ("Ran a command"). */
  const lastStep = $derived.by(() => {
    for (let i = messages.length - 1; i >= 0 && messages[i].role !== 'user'; i--) {
      if (messages[i].role !== 'tool') continue;
      const s = stepLabel(messages[i]);
      return s.subject ? `${s.label}: ${s.subject}` : s.label;
    }
    return null;
  });

  /** The pause is over (resumed, stopped, or the process went away): the work timer goes on without the paused time. */
  function clearPause() {
    if (!paused) return;
    const ms = Date.now() - pausedAt;
    if (turnStartedAt) turnStartedAt += ms;
    if (ms >= 30_000) longPause = true;
    paused = false;
    pausedAt = 0;
    clearTimeout(pauseReminder);
  }

  /** Pause (true) or Resume (false) this pane's task. */
  async function setPaused(want: boolean) {
    if (want === paused || (want && !busy)) return;
    try {
      const ok = await invoke<boolean>('pause_pane', { paneId, paused: want });
      if (!want) {
        clearPause();
        tickNow = Date.now();
        return;
      }
      if (!ok || !busy) return; // the task ended meanwhile
      paused = true;
      pausedAt = tickNow = Date.now();
      clearTimeout(pauseReminder);
      pauseReminder = setTimeout(() => tell('approval', 'is still paused', 'Resume it in Wren when you are ready.'), 10 * 60_000);
    } catch (e) {
      push({ role: 'error', text: String(e) });
    }
  }

  /** ⌘P / the Pause button. */
  export function togglePause() {
    return setPaused(!paused);
  }
  export function pause(want: boolean) {
    return setPaused(want);
  }

  /** Sending while paused: the message waits for the end of the task (several are joined). */
  function queueMessage(text: string, files: SentFile[]) {
    queued = queued ? { text: [queued.text, text].filter(Boolean).join('\n\n'), files: [...queued.files, ...files] } : { text, files };
  }

  /** Cancel the queued message: it goes back into the message box. */
  function unqueue() {
    if (!queued) return;
    const q = queued;
    queued = null;
    input = [q.text, input].filter((t) => t.trim()).join('\n\n');
    attachments.push(...q.files.map((f) => ({ ...f, preview: previews[f.path] || null })));
  }

  /** Error texts that mean the connection to the AI's server broke (e.g. during a long pause). */
  const DROPPED = /network|connection|connect|socket|timed? ?out|timeout|ECONNRESET|ETIMEDOUT|EPIPE|terminated|fetch failed|stream (was )?(closed|ended|interrupted)|aborted|disconnect/i;

  /** After a long pause the AI's connection dropped: ask it once to go on with the task. */
  function continueAfterPause(why: string | null): boolean {
    if (!longPause || autoContinued || !lastUserText || (why && (isLimitMessage(why) || !DROPPED.test(why)))) return false;
    autoContinued = true;
    push({ role: 'notice', text: `The connection to ${providerLabel} dropped during the pause. Wren asked it to continue the task.` });
    const files = lastUserFiles;
    sendText(
      'The connection was interrupted while the task was paused. Continue the task you were working on from where you stopped; do not start over.',
      '(Continue after the pause)',
      [],
      lastUserText,
    ).then(() => (lastUserFiles = files));
    return true;
  }

  /** The task is over: a queued message goes out now. */
  function sendQueued() {
    if (!queued || busy) return;
    const q = queued;
    queued = null;
    submit(q.text, q.files);
  }

  /** The CLI works again although Wren thought the task was over (Claude after a background command or sub-agent finished): show it as working. */
  function resumeWorking() {
    if (busy || stopped) return;
    const u = [...messages].reverse().find((m) => m.role === 'user');
    if (!u) return;
    busy = true;
    thinking = false;
    refusedThisTurn = false;
    // The timer goes on from the time already worked; the steps open again.
    turnStartedAt = tickNow = Date.now() - (u.durationMs ?? 0);
    u.durationMs = undefined;
    delete openTurns[u.id];
    clearInterval(tickTimer);
    tickTimer = setInterval(() => (tickNow = Date.now()), 1000);
  }

  /** The turn ended (answered, failed, stopped): stop the timer and remember how long it worked. */
  function endTurn() {
    clearPause();
    clearInterval(tickTimer);
    thinking = false;
    if (!turnStartedAt) return;
    const u = [...messages].reverse().find((m) => m.role === 'user');
    if (u && u.durationMs === undefined) u.durationMs = Date.now() - turnStartedAt;
    turnStartedAt = 0;
  }

  // ---- Cowork-style step groups: one collapsible group per turn ----

  /** Steps open/closed by the user, per turn (the user message id). */
  let openTurns = $state<Record<number, boolean>>({});

  type Item = ChatItem<Msg>;

  const items = $derived(groupTurns(messages, busy));

  /** The latest turn (from the last message you sent) is shown on its own, at least one screen tall, so it can sit at the top like in Claude Desktop. */
  const itemKey = (it: Item) => (it.kind === 'group' ? `g${it.key}` : it.m.id);
  const lastUserAt = $derived.by(() => {
    for (let i = items.length - 1; i >= 0; i--) {
      const it = items[i];
      if (it.kind === 'msg' && it.m.role === 'user') return i;
    }
    return -1;
  });
  const older = $derived(lastUserAt < 0 ? items : items.slice(0, lastUserAt));
  const latest = $derived(lastUserAt < 0 ? [] : items.slice(lastUserAt));
  /** Height of the chat area minus room for the bottom padding and a small gap above the turn. */
  let viewH = $state(0);
  /** Keep scrolling down with new output (only after you scroll to the end of a long answer yourself). */
  let followTail = false;
  let turnEl: HTMLDivElement | undefined = $state();

  /** Set by the ↓ button: keep following new output until you scroll up again. */
  let pinned = false;
  /** The ↓ button's smooth scroll is still moving (its scroll events aren't "you scrolling up"). */
  let jumping = false;
  let jumpTimer: ReturnType<typeof setTimeout> | undefined;
  let lastTop = 0;
  let lastHeight = 0;
  /** You are scrolled up from the end of the chat: show the ↓ button. */
  let awayFromEnd = $state(false);
  /** Something new came in below while you were scrolled up. */
  let unseen = $state(false);

  const distanceToEnd = (el: HTMLElement) => el.scrollHeight - el.scrollTop - el.clientHeight;

  /** Show or hide the ↓ button; `fromOutput` = called because the AI sent something. */
  function updateJump(fromOutput = false) {
    const el = listEl;
    if (!el) return;
    const away = distanceToEnd(el) > 100;
    if (fromOutput && away && el.scrollHeight > lastHeight + 1) unseen = true;
    if (!away) unseen = false;
    lastHeight = el.scrollHeight;
    awayFromEnd = away;
  }

  function onListScroll() {
    if (!listEl) return;
    const nearBottom = distanceToEnd(listEl) < 40;
    if (jumping && nearBottom) endJump();
    if (!jumping && pinned && listEl.scrollTop < lastTop - 2) pinned = false;
    lastTop = listEl.scrollTop;
    followTail = nearBottom && !!turnEl && turnEl.offsetHeight > viewH + 4;
    updateJump(false);
  }

  function endJump() {
    jumping = false;
    clearTimeout(jumpTimer);
  }

  /** The ↓ button: go to the end, then follow the output until you scroll up. */
  function jumpToEnd() {
    if (!listEl) return;
    pinned = true;
    jumping = true;
    unseen = false;
    clearTimeout(jumpTimer);
    jumpTimer = setTimeout(endJump, 1500);
    listEl.scrollTo({ top: listEl.scrollHeight, behavior: reduceMotion() ? 'auto' : 'smooth' });
  }

  /** Scrolling up with the wheel, a finger or the keys stops the ↓ button's scroll and the following. */
  function userScrolls(e: Event) {
    if (e instanceof WheelEvent && e.deltaY >= 0) return;
    if (e instanceof KeyboardEvent && !['ArrowUp', 'PageUp', 'Home'].includes(e.key)) return;
    endJump();
    pinned = false;
  }

  // Back from the background (a hidden list forgets its place): the newest is in view.
  let wasHidden = false;
  $effect(() => {
    if (!background && wasHidden) tick().then(() => listEl && (listEl.scrollTop = listEl.scrollHeight));
    wasHidden = background;
  });

  const reduceMotion = () => window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  /** After sending: your message rolls up to the top; the progress and the answer come in under it. */
  function scrollToTurn() {
    followTail = false;
    pinned = false;
    tick().then(() => {
      if (listEl && turnEl) listEl.scrollTo({ top: turnEl.offsetTop - 8, behavior: 'smooth' });
    });
  }

  // ---- long messages you sent: first lines only, with Show more ----
  let expanded = $state<Record<number, boolean>>({});
  let tall = $state<Record<number, boolean>>({});
  function measureTall(node: HTMLElement, id: number) {
    const check = () => {
      if (!expanded[id]) tall[id] = node.scrollHeight > node.clientHeight + 2;
    };
    const ro = new ResizeObserver(check);
    ro.observe(node);
    check();
    return { destroy: () => ro.disconnect() };
  }

  // ---- the message box grows with its text, up to half the pane ----
  let paneEl: HTMLElement | undefined = $state();
  let inputEl: HTMLTextAreaElement | undefined = $state();
  function autosize() {
    if (!inputEl) return;
    const max = Math.max(80, Math.floor((paneEl?.clientHeight ?? 600) / 2));
    inputEl.style.height = 'auto';
    const h = Math.min(inputEl.scrollHeight, max);
    inputEl.style.height = `${h}px`;
    inputEl.style.overflowY = inputEl.scrollHeight > max ? 'auto' : 'hidden';
  }
  $effect(() => {
    void input;
    tick().then(autosize);
  });

  $effect(() => {
    const el = listEl;
    if (!el) return;
    const ro = new ResizeObserver(() => {
      viewH = Math.max(0, el.clientHeight - 24);
      autosize();
      updateJump(false);
    });
    ro.observe(el);
    return () => ro.disconnect();
  });

  /** Copy buttons on code blocks (added by renderMarkdown). */
  async function copyCode(btn: HTMLButtonElement) {
    const pre = btn.parentElement?.querySelector('pre');
    if (!pre) return;
    const ok = await copyText(pre.innerText.replace(/\n$/, ''));
    btn.innerHTML = ok ? `${CHECK_ICON}<span>Copied</span>` : 'Copy failed';
    btn.classList.add('copied');
    setTimeout(() => {
      btn.innerHTML = COPY_ICON;
      btn.classList.remove('copied');
    }, 2000);
  }

  /** The copy button under an answer copies its Markdown text. */
  let copiedAnswer = $state<number | null>(null);
  let copiedTimer: ReturnType<typeof setTimeout> | undefined;
  async function copyAnswer(m: Msg) {
    if (!(await copyText(m.text.trim()))) {
      push({ role: 'error', text: "Couldn't copy the response." });
      return;
    }
    copiedAnswer = m.id;
    clearTimeout(copiedTimer);
    copiedTimer = setTimeout(() => (copiedAnswer = null), 2000);
  }

  /** Copy under your own messages: the text exactly as you typed it. */
  async function copyMine(m: Msg) {
    if (!(await copyText(m.text))) {
      push({ role: 'error', text: "Couldn't copy the message." });
      return;
    }
    copiedAnswer = m.id;
    clearTimeout(copiedTimer);
    copiedTimer = setTimeout(() => (copiedAnswer = null), 2000);
  }

  // ---- Edit a message you sent: everything after it goes, and the AI continues from there ----

  /** Messages Wren wrote for you (recaps, "continue after the pause") can't be edited. */
  const editable = (m: Msg) => m.role === 'user' && !isRecapBubble(m.text) && !m.text.startsWith('(Continue after the pause)');
  let editingId = $state<number | null>(null);
  let editText = $state('');
  let editFiles = $state<SentFile[]>([]);
  /** Asking "remove N later messages?" before sending the edit. */
  let editConfirm = $state(false);
  let editEl: HTMLTextAreaElement | undefined = $state();

  function startEdit(m: Msg) {
    editingId = m.id;
    editText = m.text;
    editFiles = sentFiles(m);
    editConfirm = false;
    tick().then(() => {
      if (!editEl) return;
      editEl.focus();
      editEl.setSelectionRange(editText.length, editText.length);
      sizeEdit();
    });
  }

  function cancelEdit() {
    editingId = null;
    editConfirm = false;
  }

  function sizeEdit() {
    if (!editEl) return;
    const max = Math.max(120, Math.floor((paneEl?.clientHeight ?? 600) / 2));
    editEl.style.height = 'auto';
    editEl.style.height = `${Math.min(editEl.scrollHeight, max)}px`;
    editEl.style.overflowY = editEl.scrollHeight > max ? 'auto' : 'hidden';
  }

  /** Your later messages that the edit removes (with their answers). */
  const laterTurns = (id: number) => {
    const k = messages.findIndex((x) => x.id === id);
    return k < 0 ? 0 : messages.slice(k + 1).filter((x) => x.role === 'user').length;
  };

  function submitEdit(confirmed = false) {
    const m = editingId === null ? undefined : byId(editingId);
    if (!m) return cancelEdit();
    const text = editText.trim();
    if (!text && !editFiles.length) return;
    // More than the edited turn would go: ask first.
    if (!confirmed && laterTurns(m.id) > 0) {
      editConfirm = true;
      return;
    }
    const files = editFiles;
    cancelEdit();
    resendEdited(m, text, files);
  }

  function onEditKey(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      submitEdit(editConfirm);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      cancelEdit();
    }
  }

  /**
   * Send an edited version of message `m`. Wren stops the task if one is
   * running, removes `m` and everything after it, and the AI continues as if
   * the edited text had been sent there:
   * - Claude Code: its saved conversation goes back to the end of the turn
   *   before (`--resume-session-at`); Codex: the thread is reverted before
   *   that turn (`thread/revert`). Files the AI changed are NOT undone.
   * - First message: a fresh conversation.
   * - Antigravity, or no saved point: the AI starts again with a recap of
   *   the chat before the edited message.
   */
  async function resendEdited(m: Msg, text: string, files: SentFile[]) {
    const k = messages.findIndex((x) => x.id === m.id);
    if (k < 0) return;
    if (!config.cwd) return void push({ role: 'error', text: 'Choose a project folder for this pane first.' });
    if (busy) {
      // Stop quietly: the stopped turn is removed with the rest.
      busy = false;
      clearPause();
      streamingId = null;
      expireApprovals();
      endTurn();
      revertAfterRetry();
      permissionChangedLive = false;
    }
    stopWaiting();
    limitHit = false;
    pendingLimit = null;
    const prev = [...messages.slice(0, k)].reverse().find((x) => x.role === 'user');
    const ai = appliedProvider;
    let how: 'fresh' | 'rewind' | 'recap' = 'recap';
    let why = '';
    try {
      if (config.accountId !== appliedAccount || config.provider !== ai) {
        // The menus changed since the CLI started: it starts again on the new account / AI.
        await invoke('update_pane', { paneId, config: cfgOut() });
        markApplied();
        how = prev ? 'recap' : 'fresh';
      } else if (!prev) {
        await invoke('new_conversation', { paneId });
        how = 'fresh';
      } else {
        // Claude goes back to the end of the turn before; Codex reverts the edited turn.
        const point = ai === 'claude' ? prev : m;
        const fits = ai !== 'antigravity' && !!point.cp && point.cpSid === sessionId && point.cpProvider === ai;
        if (fits || (ai === 'codex' && privateCodex() && sessionId)) {
          try {
            await invoke('rewind_pane', { paneId, at: point.cp ?? '' });
            how = 'rewind';
          } catch (e) {
            why = String(e);
          }
        }
        if (how !== 'rewind') await invoke('new_conversation', { paneId });
      }
    } catch (e) {
      push({ role: 'error', text: String(e) });
      return;
    }
    if (how !== 'rewind') sessionId = null;
    // The edited message and everything after it go.
    for (const x of messages.slice(k)) {
      delete openTurns[x.id];
      delete expanded[x.id];
      delete tall[x.id];
    }
    messages = messages.slice(0, k);
    recapFrom = null;
    autoContinued = false;
    if (how === 'recap') {
      const label = PROVIDERS[config.provider].label;
      const note =
        config.provider === 'antigravity'
          ? `Antigravity can't go back in its own conversation, so Wren started it again with a recap of the chat before your edit.`
          : `${label} couldn't go back to before this message${why ? ` (${why.replace(/\.$/, '')})` : ''}, so Wren started it again with a recap of the chat before your edit.`;
      const recap = buildRecap(recapSource(), text, label, 8000, 'edit');
      await sendText(recap, text, files, text, { note, edited: true });
      return;
    }
    // A Codex thread that can't be cut back (or a private one) gets the chat before the edit.
    await sendText(text, text, files, text, { edited: true, history: ai === 'codex' && how === 'rewind' });
  }

  const verb = $derived.by(() => {
    if (paused) return 'Paused';
    if (preparing) return 'Getting ready to track changes';
    if (waitingQuestion) return 'Waiting for your answer';
    if (waitingApproval) return 'Waiting for your approval';
    if (thinking) return 'Thinking';
    const sec = Math.floor((tickNow - turnStartedAt) / 1000);
    return BIRD_WORDS[Math.floor(sec / 3) % BIRD_WORDS.length];
  });

  /** Approval cards still waiting for the user. */
  const waitingApproval = $derived(messages.some((m) => (m.role === 'approval' && m.approvalState === 'waiting') || (m.role === 'question' && m.questionState === 'waiting')));
  const waitingQuestion = $derived(messages.some((m) => m.role === 'question' && m.questionState === 'waiting'));
  /** Antigravity "Allow & retry": the permission to go back to after the retried turn. */
  let revertPermission: string | null = null;
  /** One "refused" card per turn is enough. */
  let refusedThisTurn = false;
  let lastToolSummary = '';

  /** Antigravity can't ask in headless mode; these texts mean it refused something. */
  const REFUSAL = /cannot prompt|can't prompt|auto-?denied|needs? (your )?approval|requires? (your )?approval|permission (was )?denied|not allowed to run|blocked by (the )?permission/i;

  function checkRefusal(text: string | null | undefined) {
    if (!text || refusedThisTurn || config.provider !== 'antigravity' || config.permission !== 'manual') return;
    if (!REFUSAL.test(text)) return;
    refusedThisTurn = true;
    push({ role: 'approval', tool: 'Antigravity', text: lastToolSummary || 'An action that needs your permission', detail: text.slice(0, 600), approvalState: 'refused' });
    tell('approval', 'refused an action', 'Open Wren to Allow & retry, or keep it refused.');
  }

  /** Approval cards and question forms the CLI can no longer receive an answer for. */
  function expireApprovals() {
    for (const m of messages) {
      if (m.role === 'approval' && m.approvalState === 'waiting') m.approvalState = 'expired';
      if (m.role === 'question' && m.questionState === 'waiting') m.questionState = 'expired';
    }
  }

  /** Saved/reopened conversations: nothing can still be waiting. */
  function expireSaved(m: Msg): Msg {
    if (m.approvalState === 'waiting') return { ...m, approvalState: 'expired' };
    if (m.questionState === 'waiting') return { ...m, questionState: 'expired' };
    return m;
  }

  async function answerQuestion(m: Msg, answers: Record<string, string[]> | null) {
    if (!m.approvalId) return;
    if (m.approvalId.startsWith(FORM_ID)) {
      // A form Wren made from the AI's text: the answers go as the next message.
      m.answers = answers ?? undefined;
      m.questionState = answers ? 'answered' : 'skipped';
      persist();
      if (answers) {
        if (busy) queueOrSend(answersMessage(m.questions ?? [], answers));
        else await submit(answersMessage(m.questions ?? [], answers), []);
      }
      return;
    }
    try {
      await invoke('answer_question', { paneId, id: m.approvalId, answers });
      // Secret answers are never kept in the saved conversation.
      const secret = new Set((m.questions ?? []).filter((q) => q.secret).map((q) => q.id));
      m.answers = answers ? Object.fromEntries(Object.entries(answers).map(([k, v]) => [k, secret.has(k) ? ['(hidden)'] : v])) : undefined;
      m.questionState = answers ? 'answered' : 'skipped';
    } catch (e) {
      m.questionState = 'expired';
      push({ role: 'error', text: String(e) });
    }
    persist();
  }

  async function answerApproval(m: Msg, decision: 'allow' | 'allow_session' | 'deny') {
    if (!m.approvalId) return;
    try {
      await invoke('answer_approval', { paneId, id: m.approvalId, decision });
      m.approvalState = decision === 'allow' ? 'allowed' : decision === 'allow_session' ? 'allowed_session' : 'denied';
    } catch (e) {
      m.approvalState = 'expired';
      push({ role: 'error', text: String(e) });
    }
    persist();
  }

  /** Antigravity: re-send the last message once with Auto, then go back. */
  async function allowAndRetry(m: Msg) {
    if (busy || !lastUserText) return;
    m.approvalState = 'retried';
    try {
      revertPermission = config.permission;
      await invoke('set_permission', { paneId, permission: 'auto' });
      push({ role: 'info', text: 'Retrying your last message with Auto for this one turn. The pane goes back to Manual afterwards.' });
      await sendText(lastUserText, lastUserText, lastUserFiles);
    } catch (e) {
      revertPermission = null;
      push({ role: 'error', text: String(e) });
    }
  }

  /** After a retried turn, the pane goes back to its own permission (same conversation). */
  function revertAfterRetry() {
    if (!revertPermission) return;
    const p = revertPermission;
    revertPermission = null;
    invoke('set_permission', { paneId, permission: p }).catch(() => {});
  }

  /** The permission was changed during a task: restart the CLI in the new mode when the task ends. */
  let permissionChangedLive = false;

  /** Changing the permission keeps the conversation; during a task it applies without stopping it. */
  async function changePermission() {
    const label = PERMISSIONS.find((p) => p.value === config.permission)?.label ?? config.permission;
    if (!opened) return;
    // Your own choice wins over "Allow & retry" going back afterwards.
    revertPermission = null;
    try {
      if (busy) {
        const allowed = await invoke<string[]>('set_permission', { paneId, permission: config.permission, live: true });
        for (const m of messages) {
          if (m.role === 'approval' && m.approvalState === 'waiting' && m.approvalId && allowed.includes(m.approvalId)) {
            m.approvalState = 'auto_allowed';
            m.autoBy = label;
          }
        }
        permissionChangedLive = true;
        const how =
          config.provider === 'claude'
            ? 'for the rest of this task'
            : config.provider === 'codex'
              ? `for Codex's remaining requests in this task; fully from your next message`
              : `from your next message (${providerLabel} can't change it during a task)`;
        push({ role: 'info', step: true, text: `Permission changed to ${label} ${how}.` });
      } else {
        await invoke('set_permission', { paneId, permission: config.permission });
        push({ role: 'info', text: `Permission: ${label}. The conversation continues.` });
      }
      persist();
    } catch (e) {
      push({ role: 'error', text: String(e) });
    }
  }

  /** After a task in which the permission changed, the next message starts the CLI in the new mode (same conversation). */
  function applyPermissionAfterTurn() {
    if (!permissionChangedLive) return;
    permissionChangedLive = false;
    invoke('set_permission', { paneId, permission: config.permission }).catch(() => {});
  }

  const elapsed = $derived.by(() => {
    // While paused: how long the pause has lasted (the work timer stands still).
    const s = Math.max(0, Math.floor((tickNow - (paused ? pausedAt : turnStartedAt)) / 1000));
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  });

  let logs: string[] = [];
  let streamingId = $state<number | null>(null);
  let nextId = 0;

  const providerLabel = $derived(PROVIDERS[config.provider].label);
  const missing = $derived(installed[config.provider] === null);
  const folderName = $derived(config.cwd ? config.cwd.split(/[\\/]/).filter(Boolean).pop() : '');

  // ---- the pane's width class: the header and message box shrink step by step ----
  let wcls = $state<'l' | 'm' | 's' | 'xs'>('l');
  /** A short pane (e.g. 4 panes): the empty pane drops its suggestions. */
  let short = $state(false);
  $effect(() => {
    const el = paneEl;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => {
      const x = e.contentRect.width;
      wcls = x >= 620 ? 'l' : x >= 440 ? 'm' : x >= 360 ? 's' : 'xs';
      short = e.contentRect.height < 560;
    });
    ro.observe(el);
    return () => ro.disconnect();
  });

  // A title changed in the sidebar is the one saved from now on.
  $effect(() => {
    const t = convId ? history.list.find((c) => c.id === convId)?.title : undefined;
    if (t && t !== untrack(() => convTitle)) convTitle = t;
  });
  const headerTitle = $derived(convId ? convTitle : '');

  async function renameChat(t: string) {
    if (!convId) return;
    convTitle = t;
    try {
      await renameConversation(convId, t);
    } catch (e) {
      push({ role: 'error', text: String(e) });
    }
  }

  async function revealFolder() {
    try {
      await invoke('reveal_folder', { path: config.cwd });
    } catch (e) {
      push({ role: 'error', text: String(e) });
    }
  }

  async function copyChat() {
    const parts = messages
      .filter((m) => (m.role === 'user' || m.role === 'assistant') && m.text.trim())
      .map((m) => `**${m.role === 'user' ? 'You' : providerLabel}:**\n\n${m.text.trim()}`);
    const ok = await copyText(`# ${headerTitle || 'Conversation'}\n\n${parts.join('\n\n---\n\n')}\n`);
    push({ role: 'info', text: ok ? 'Copied the conversation as Markdown.' : "Couldn't copy the conversation." });
  }

  // ---- the empty pane ----
  /** The first skill that is on (the empty pane's title and starters). */
  const currentSkill = $derived(skillById(liveSkills(config.skills)[0]));
  const PERM_LINE: Record<Permission, string> = {
    manual: 'Manual: it asks before it runs commands or changes files.',
    auto: 'Auto: safe actions run by themselves, risky ones are blocked.',
    plan: 'Plan: it reads and proposes a plan. Nothing changes.',
    full: 'Full access: it edits files and runs commands without asking.',
  };
  const STARTERS: Record<string, string[]> = {
    '': ['Explain how this project is organised', 'Find the slowest part of this code and suggest a fix', 'Write tests for the most important function'],
    study: ['Teach me how this project works, step by step', 'Explain recursion with a small example, then quiz me', 'Help me understand Git branches'],
    research: ['Compare the main ways to deploy a web app, with sources', 'What are the current best practices for passkeys?', 'Summarise recent research on remote work and productivity'],
    journal: ['Find papers related to the PDF in this folder', 'Suggest new ideas based on the papers in this folder, and check if they were already done', 'Continue my paper from journal/status.md'],
    design: ['A pricing page with monthly and yearly plans', 'A settings window with tabs, in light and dark', 'A dashboard for daily sales'],
    visualize: ['Show how a hash map stores and finds keys', 'Animate how binary search narrows the range', 'Show how HTTPS sets up a secure connection'],
    illustrate: ['A graphical abstract for the paper I attached', 'A workflow diagram of the method in the methods/ folder', 'A clean app icon of a wren on a branch'],
    ask: ['Add a login page to this app', 'Build a small CLI that renames my photos by date', 'Make the settings page faster'],
    plan: ['Add dark mode to the whole app', 'Move the data layer to a database', 'Split the biggest file into modules'],
    review: ['Review my uncommitted changes', 'Review the last commit for bugs and security', 'Review src/ for error handling'],
    tests: ['Write tests for the most important function', 'Add tests for the code I changed today', 'Cover the edge cases of the parser'],
    explain: ['Explain how this project is organised', 'Walk me through what happens when the app starts', 'Explain the most complex function, step by step'],
  };
  const starters = $derived(STARTERS[currentSkill?.id ?? ''] ?? STARTERS['']);
  const SKILL_VERB: Record<string, string> = {
    study: 'teach you',
    research: 'research',
    journal: 'research with you',
    design: 'design',
    illustrate: 'illustrate',
    visualize: 'explain visually',
    ask: 'build',
    plan: 'plan',
    review: 'review',
    tests: 'test',
    explain: 'explain',
  };
  function useStarter(t: string) {
    input = t;
    tick().then(() => {
      inputEl?.focus();
      inputEl?.setSelectionRange(t.length, t.length);
    });
  }
  const permHint = $derived(PERMISSIONS.find((p) => p.value === config.permission)?.hint ?? '');
  const account = $derived(findAccount(config.accountId));
  const accountOk = $derived(isUsable(account));
  const otherAccounts = $derived(accountsFor(config.provider).filter((a) => a.id !== config.accountId && isUsable(a)));

  // ---- plan limits of this pane's account ----
  const limits = $derived(planLimits.byAccount[config.accountId]);
  /** The 5-hour and weekly windows for the footer meter. */
  const mainWindows = $derived((limits?.windows ?? []).filter((w) => w.key === 'five_hour' || w.key === 'seven_day'));
  /** Windows at 80% or more that the user hasn't dismissed (task: warnings at 80 / 95%). */
  const warnings = $derived(
    (limits?.windows ?? [])
      .map((w) => ({ w, pct: usedNow(w, now) }))
      .map((x) => ({ ...x, level: levelOf(x.pct) }))
      .filter((x) => x.level !== 'ok' && !dismissedWarnings[warnKey(x.w.key, x.level, x.w.resets_at)]),
  );
  const warnKey = (key: string, level: string, resetsAt: number | null) => `${config.accountId}|${key}|${level}|${resetsAt ?? ''}`;

  // Read the account's limits when the pane opens or the account changes (numbers newer than 5 min are reused).
  $effect(() => {
    const id = config.accountId;
    const p = config.provider;
    // untrack: the read changes the limits store, which must not run this again.
    if (opened && installed[p] && accountOk) untrack(() => refreshLimits(id, p, 300_000));
  });

  const modelList = $derived(modelsFor(config.provider, config.accountId));
  // A version you replaced (or a model you removed): the chat goes on with the one in its place.
  $effect(() => {
    const id = config.model ?? '';
    const want = currentModel(config.provider, config.accountId, id);
    if (!opened || busy || want === id || !modelLists[modelsKey(config.provider, config.accountId)]) return;
    untrack(() => {
      setModel(want, config.effort ?? '');
      changeModel();
    });
  });
  /** Set the model; an effort it doesn't have goes back to Auto. */
  function setModel(model: string, effort: string) {
    config.model = model;
    const m = modelsFor(config.provider, config.accountId)?.find((x) => (model ? x.id === model || x.resolved === model : x.is_default));
    config.effort = !m || m.efforts.includes(effort) ? effort : '';
  }
  /** A new chat starts with the model you chose for new chats (if you did). */
  function useStartModel(): boolean {
    const s = startWith(config.provider, config.accountId);
    if (!s || (s.model === (config.model ?? '') && s.effort === (config.effort ?? ''))) return false;
    setModel(s.model, s.effort);
    return true;
  }
  const defaultModel = $derived(modelList?.find((m) => m.is_default) ?? modelList?.[0]);

  /** The model to price this pane's usage with. */
  const pricedModel = $derived(
    (config.model && (modelList?.find((m) => m.id === config.model)?.resolved ?? config.model)) ||
      reportedModel ||
      defaultModel?.resolved ||
      defaultModel?.id ||
      '',
  );

  function persist() {
    if (!convId) return;
    const conv: Conversation = {
      id: convId,
      title: convTitle,
      provider: config.provider,
      accountId: config.accountId,
      cwd: config.cwd,
      permission: config.permission,
      model: config.model ?? '',
      effort: config.effort ?? '',
      skills: liveSkills(config.skills),
      sessionId,
      createdAt: convCreated,
      updatedAt: Date.now(),
      messages: $state.snapshot(messages)
        .filter((m) => m.role !== 'details')
        .map(expireSaved),
      totals: $state.snapshot(totals),
      usage: usageLog,
    };
    saveConversation(conv);
  }

  function startConversation(firstText: string) {
    convId = crypto.randomUUID();
    convCreated = Date.now();
    convTitle = firstText.replace(/\s+/g, ' ').slice(0, 60);
    sessionId = null;
    onconv?.(convId);
  }

  function forgetConversation() {
    convId = null;
    usageLog = [];
    sessionId = null;
    onconv?.(null);
  }

  /** Show the manual account picker (used when automatic handling is off or impossible). */
  function showLimitBanner() {
    limitHit = true;
    switchTo = otherAccounts[0]?.id ?? '';
  }

  /** This pane's account ran out of usage. Decide what to do by itself (task 3). */
  async function handleLimit(text: string) {
    tell(
      'problems',
      'ran out of usage',
      settings.onLimit === 'off' ? 'Open Wren to choose what to do.' : settings.onLimit === 'wait' ? 'Wren continues by itself after the reset.' : 'Wren continues in another AI by itself.',
    );
    if (settings.onLimit === 'switch') {
      if (await switchToOtherAI()) return;
      if (settings.waitIfNoOther) return startWaiting(text);
      return showLimitBanner();
    }
    if (settings.onLimit === 'wait') return startWaiting(text);
    showLimitBanner();
  }

  /** Continue in the next AI that is installed and has a usable account (same conversation). */
  async function switchToOtherAI(): Promise<boolean> {
    const from = config.provider;
    for (const p of settings.fallbackOrder) {
      if (p === from || !installed[p]) continue;
      const list = accountsFor(p).filter((a) => isUsable(a));
      const acc = list.find((a) => a.is_default) ?? list[0];
      if (!acc) continue;
      config.provider = p;
      config.accountId = acc.id;
      config.model = '';
      config.effort = '';
      return continueWith('limit');
    }
    return false;
  }

  /** The chat as the recap sees it: question forms count as the user's answers. */
  function recapSource(): { role: string; text: string }[] {
    return messages.map((m) => {
      if (m.role !== 'question' || !m.answers) return m;
      const parts = (m.questions ?? [])
        .filter((q) => !q.secret && m.answers?.[q.id]?.length)
        .map((q) => `${q.header || q.question}: ${m.answers![q.id].join(', ')}`);
      return { role: 'user', text: `(Answered the AI's questions) ${parts.join('; ')}` };
    });
  }

  /** Codex keeps this chat in memory only (Settings → Privacy); Wren's copy is the only one. */
  const privateCodex = () => config.provider === 'codex' && settings.codexPrivate;

  /**
   * The chat so far as plain text, for a private Codex thread that has to
   * start again (Wren sends it with every message; Codex uses it only then).
   * `request` = the message being sent, left out if it's a retry of the last one.
   */
  function codexHistory(request: string) {
    const turns = recapSource()
      .filter((m) => m.role === 'user' || m.role === 'assistant')
      .map((m) => ({ role: m.role, text: m.text }));
    const last = turns.at(-1);
    if (last?.role === 'user' && last.text === request) turns.pop();
    return turns;
  }

  /** "Claude Code · Work" for the pane's current AI and account. */
  const targetLabel = () => `${PROVIDERS[config.provider].label}${account ? ` · ${account.name}` : ''}`;

  /**
   * The user picked another account or AI (or the limit handling did): keep
   * this conversation and go on with the new one.
   * - Same AI: the CLI's own saved conversation is copied to the new account
   *   and resumed, so nothing is lost.
   * - Another AI (or no saved copy): the new AI gets a recap of the chat.
   * `why` = 'limit': the last request didn't finish, so it's sent again.
   */
  async function continueWith(why: 'switch' | 'limit'): Promise<boolean> {
    const fromProvider = appliedProvider;
    const fromAccount = appliedAccount;
    const fromLabel = PROVIDERS[fromProvider].label;
    if (!opened || !convId || !messages.some((m) => m.role === 'user')) {
      // Nothing to carry over yet.
      await applyConfig(config.provider === fromProvider ? `Account: ${account?.name ?? 'none'}` : `Switched to ${PROVIDERS[config.provider].label}`);
      return true;
    }
    limitHit = false;
    pendingLimit = null;
    stopWaiting();
    expireApprovals();
    const sameAI = config.provider === fromProvider;
    if (sameAI && privateCodex()) {
      // Nothing saved by Codex to carry: the new account's thread gets Wren's copy with the next message.
      try {
        await invoke('update_pane', { paneId, config: cfgOut() });
        markApplied();
      } catch (e) {
        push({ role: 'error', text: String(e) });
        return false;
      }
      sessionId = null;
      recapFrom = null;
      push({ role: 'divider', text: `Continued with ${targetLabel()}` });
      persist();
      if (why === 'limit' && lastUserText) await sendText(lastUserText, lastUserText, lastUserFiles);
      return true;
    }
    if (sameAI && sessionId && fromAccount && config.accountId && config.provider !== 'antigravity') {
      try {
        const carried = await invoke<boolean>('carry_session', { fromAccount, toAccount: config.accountId, sessionId });
        if (carried) {
          await invoke('resume_conversation', { paneId, config: cfgOut(), sessionId });
          markApplied();
          recapFrom = null;
          push({ role: 'divider', text: `Continued with ${targetLabel()}` });
          persist();
          if (why === 'limit' && lastUserText) await sendText(lastUserText, lastUserText, lastUserFiles);
          return true;
        }
      } catch (e) {
        push({ role: 'notice', text: `Couldn't move the saved conversation (${e}). Sending a recap instead.` });
      }
    }
    try {
      await invoke('update_pane', { paneId, config: cfgOut() });
      markApplied();
    } catch (e) {
      push({ role: 'error', text: String(e) });
      return false;
    }
    sessionId = null;
    reportedModel = null;
    push({
      role: 'divider',
      text: why === 'limit' ? `${fromLabel} ran out of usage. Continued with ${targetLabel()}` : `Continued with ${targetLabel()}`,
    });
    // A recap still waiting from an earlier move covers this one too.
    recapFrom = why === 'limit' ? fromLabel : (recapFrom ?? fromLabel);
    persist();
    // Without a usable account the recap waits for the next message.
    if (!account || !isUsable(account) || !installed[config.provider]) {
      push({ role: 'info', text: `Your next message will include a recap of this conversation for ${PROVIDERS[config.provider].label}.` });
      return true;
    }
    const recap = buildRecap(recapSource(), why === 'limit' ? lastUserText : '', recapFrom, 8000, why);
    recapFrom = null;
    await sendText(
      recap,
      why === 'limit' ? `(Recap of the conversation with ${fromLabel})\n\n${lastUserText}` : `(Recap of the conversation so far, sent to ${targetLabel()})`,
      why === 'limit' ? lastUserFiles : [],
    );
    return true;
  }

  /** System notification (only while Wren is in the back); coming back makes this pane active. */
  function tell(kind: NotifyKind, what: string, body: string) {
    const title = `${providerLabel} ${what}${folderName ? ` · ${folderName}` : ''}`;
    notify(paneId, kind, title, body, onactivate);
    pushToPhones(kind, title, body, slot);
  }

  /** Wait until the reset time, then re-send the last message on the same account. */
  function startWaiting(text: string) {
    const reset = parseResetTime(text);
    const until = (reset ? reset.getTime() : Date.now() + 30 * 60_000) + 60_000;
    waiting = { until, known: !!reset };
    clearTimeout(waitTimer);
    waitTimer = setTimeout(continueNow, Math.max(5_000, until - Date.now()));
    clearInterval(clockTimer);
    clockTimer = setInterval(() => (clock = Date.now()), 20_000);
    clock = Date.now();
  }

  function stopWaiting() {
    clearTimeout(waitTimer);
    clearInterval(clockTimer);
    waiting = null;
  }

  async function continueNow() {
    stopWaiting();
    if (!lastUserText || busy) return;
    push({ role: 'info', text: 'Usage limit should have reset. Continuing automatically.' });
    await sendText(lastUserText, lastUserText, lastUserFiles);
  }

  function push(m: Omit<Msg, 'id'>): number {
    const id = nextId++;
    messages.push({ ...m, id });
    return id;
  }
  const byId = (id: number) => messages.find((m) => m.id === id);

  function scrollToEnd(force = false) {
    if (!listEl) return;
    if (jumping) {
      tick().then(() => listEl && listEl.scrollTo({ top: listEl.scrollHeight, behavior: reduceMotion() ? 'auto' : 'smooth' }));
    } else if (force || followTail || pinned) {
      tick().then(() => listEl && (listEl.scrollTop = listEl.scrollHeight));
    }
    tick().then(() => updateJump(true));
  }

  function handle(ev: UiEvent) {
    // Work arriving after the end of a task means the CLI went on by itself.
    if (ev.kind === 'turn_started' || ev.kind === 'text_delta' || ev.kind === 'tool_use' || ev.kind === 'thinking' || ev.kind === 'approval' || ev.kind === 'question') {
      resumeWorking();
    }
    switch (ev.kind) {
      case 'plan_limits':
        sawLimitEvent = true;
        applyLimitEvent(config.accountId, ev.limits);
        return;
      case 'thinking':
        thinking = true;
        return;
      case 'approval':
        thinking = false;
        streamingId = null;
        push({ role: 'approval', approvalId: ev.id, tool: ev.tool, text: ev.title, detail: ev.detail ?? undefined, approvalState: 'waiting', allowSession: ev.allow_session });
        scrollToEnd(true);
        if (ev.tool === 'ExitPlanMode') tell('approval', 'has a plan ready', 'Start it, or keep planning.');
        else tell('approval', 'needs your approval', ev.title);
        return;
      case 'question':
        thinking = false;
        streamingId = null;
        push({ role: 'question', approvalId: ev.id, text: '', tool: PROVIDERS[config.provider].label, questions: ev.questions, questionState: 'waiting' });
        scrollToEnd(true);
        tell(
          'question',
          ev.questions.length > 1 ? `asked you ${ev.questions.length} questions` : 'asked you a question',
          ev.questions[0]?.question ?? 'Open Wren to answer.',
        );
        return;
      case 'notice':
        push({ role: 'notice', text: ev.text });
        break;
      case 'checkpoint': {
        // Where this turn stands in the CLI's saved conversation (for Edit later).
        const u = [...messages].reverse().find((m) => m.role === 'user');
        if (u) {
          u.cp = ev.at;
          u.cpSid = sessionId ?? undefined;
          u.cpProvider = appliedProvider;
        }
        return;
      }
      case 'session_started':
        reportedModel = ev.model;
        sessionId = ev.session_id;
        persist();
        break;
      case 'text_delta': {
        thinking = false;
        if (streamingId === null) streamingId = push({ role: 'assistant', text: '' });
        const m = byId(streamingId);
        if (m) m.text += ev.text;
        break;
      }
      case 'text_end': {
        let m: Msg | undefined;
        if (streamingId !== null) {
          m = byId(streamingId);
          if (m && ev.full != null) m.text = ev.full;
          streamingId = null;
        } else if (ev.full) {
          m = byId(push({ role: 'assistant', text: ev.full }));
        }
        // "Ask me first" with Codex / Antigravity: the questions become a form at the end of the turn.
        const form = m && parseQuestionBlock(m.text);
        if (m && form) {
          m.text = form.text;
          formAtEnd = form.questions;
        }
        break;
      }
      case 'tool_use':
        thinking = false;
        streamingId = null;
        lastToolSummary = ev.summary ? `${ev.name}: ${ev.summary}` : ev.name;
        push({ role: 'tool', text: ev.name, detail: ev.summary });
        break;
      case 'tool_result': {
        const last = [...messages].reverse().find((m) => m.role === 'tool' && m.result === undefined);
        if (last) {
          last.result = ev.output;
          last.isError = ev.is_error;
        }
        if (ev.is_error) checkRefusal(ev.output);
        break;
      }
      case 'turn_done':
        // The CLI finished just before it was frozen: let it run again for the next message.
        if (paused) invoke('pause_pane', { paneId, paused: false }).catch(() => {});
        busy = false;
        streamingId = null;
        checkRefusal(ev.error);
        expireApprovals();
        endTurn();
        const recording = recordChanges();
        showFormAtEnd(!!ev.error);
        revertAfterRetry();
        applyPermissionAfterTurn();
        usageLog.push({
          t: Date.now(),
          provider: config.provider,
          accountId: config.accountId,
          model: pricedModel,
          input: ev.usage.input_tokens + ev.usage.cache_write_tokens,
          cached: ev.usage.cache_read_tokens,
          output: ev.usage.output_tokens,
          cost: ev.cost_usd ?? estimateCost(pricedModel, ev.usage),
        });
        totals.input += ev.usage.input_tokens + ev.usage.cache_read_tokens + ev.usage.cache_write_tokens;
        totals.output += ev.usage.output_tokens;
        {
          // Claude Code reports cost itself; others are estimated from API list prices.
          const cost = ev.cost_usd ?? estimateCost(pricedModel, ev.usage);
          if (cost != null) {
            totals.cost += cost;
            totals.hasCost = true;
          } else if (ev.usage.input_tokens + ev.usage.output_tokens > 0) {
            totals.unpriced = true;
          }
        }
        if (ev.error) {
          push({ role: 'error', text: ev.error });
          if (isLimitMessage(ev.error)) pendingLimit = ev.error;
        } else if (hasSkill('research')) {
          saveResearchReport();
        }
        if (!ev.error) showNewVisuals();
        const resumed = !!ev.error && !pendingLimit && continueAfterPause(ev.error);
        if (ev.error && !pendingLimit && !resumed) tell('problems', 'stopped with an error', firstLine(ev.error));
        else if (!ev.error && !refusedThisTurn) {
          const said = firstLine(lastAnswer()) || 'The task is done.';
          // How many files changed is known a moment later.
          Promise.race([recording, sleep(3000).then(() => 0)]).then((n) => tell('done', 'finished', n ? `${filesChanged(n)}. ${said}` : said));
        }
        // Codex doesn't report limits during a turn, so ask it (at most once a minute).
        // Claude normally sends them during the turn; ask only if it didn't.
        if (config.provider === 'codex') refreshLimits(config.accountId, 'codex', 60_000);
        else if (config.provider === 'claude' && !sawLimitEvent) refreshLimits(config.accountId, 'claude', 300_000);
        persist();
        if (pendingLimit) {
          const text = pendingLimit;
          pendingLimit = null;
          handleLimit(text);
        } else if (!resumed) {
          sendQueued();
        }
        break;
      case 'error':
        checkRefusal(ev.message);
        push({ role: 'error', text: ev.message });
        if (isLimitMessage(ev.message)) pendingLimit = ev.message;
        break;
      case 'log':
        if (busy) checkRefusal(ev.line);
        logs.push(ev.line);
        if (logs.length > 60) logs = logs.slice(-60);
        break;
      case 'exited':
        streamingId = null;
        // The next message starts a new process with the current permission anyway.
        permissionChangedLive = false;
        expireApprovals();
        if (busy) {
          endTurn();
          recordChanges();
        }
        if (pendingLimit) {
          const text = pendingLimit;
          pendingLimit = null;
          busy = false;
          handleLimit(text);
          break;
        }
        if (busy) {
          busy = false;
          if (ev.code !== 0 && ev.code !== null && continueAfterPause(null)) break;
          if (ev.code !== 0 && ev.code !== null) {
            const tail = logs.slice(-8).join('\n');
            push({ role: 'error', text: `${providerLabel} stopped (exit code ${ev.code}).${tail ? '\n\n' + tail : ''}` });
            tell('problems', 'stopped unexpectedly', `Exit code ${ev.code}.`);
          }
          if (queued) {
            unqueue();
            push({ role: 'info', text: 'Your queued message is back in the message box.' });
          }
        }
        break;
    }
    scrollToEnd();
  }

  /** Deep research: Wren saves the turn's final answer as a Markdown file in the project folder. */
  async function saveResearchReport() {
    const answers = messages.slice(turnStart).filter((m) => m.role === 'assistant' && m.text.trim());
    if (!answers.length) return;
    // The report is the last answer; if that is short, the AI split it into several parts.
    const last = answers[answers.length - 1].text.trim();
    const text = last.length >= 400 ? last : answers.map((m) => m.text.trim()).join('\n\n');
    if (text.length < 200) return;
    const d = new Date();
    const p2 = (n: number) => String(n).padStart(2, '0');
    const stamp = `${d.getFullYear()}-${p2(d.getMonth() + 1)}-${p2(d.getDate())}-${p2(d.getHours())}${p2(d.getMinutes())}`;
    try {
      const path = await invoke<string>('save_report', { cwd: config.cwd, stamp, text });
      const rel = config.cwd && path.startsWith(config.cwd) ? path.slice(config.cwd.length).replace(/^[\\/]/, '') : path;
      push({ role: 'info', text: `Report saved to ${rel} in ${folderName}.` });
    } catch (e) {
      push({ role: 'error', text: `Could not save the report: ${e}` });
    }
    persist();
  }

  // ---- lean project memory: the "Save tokens" bar (src-tauri memory.rs) ----
  let memStatus = $state<MemoryStatus | null>(null);
  let memStatusFor = $state('');
  /** Also split the large test files. */
  let memTests = $state(true);
  /** "Not now" for this folder (until Wren restarts). */
  let memLater = $state('');
  const memOffer = $derived(
    settings.leanMemory && memStatus && memStatusFor === config.cwd && memLater !== config.cwd && !memoryChoice(config.cwd) && offerSplit(memStatus) ? memStatus : null,
  );
  $effect(() => {
    const cwd = config.cwd;
    if (!opened || !settings.leanMemory || !cwd) return;
    untrack(() => checkMemory(cwd));
  });
  async function checkMemory(cwd: string) {
    if (memoryChoice(cwd)) return;
    try {
      const st = await invoke<MemoryStatus>('memory_status', { path: cwd });
      if (config.cwd === cwd) {
        memStatus = st;
        memStatusFor = cwd;
      }
    } catch {}
  }
  /** Wren backs up the memory files, then the AI does the split as a normal task. */
  async function splitMemory() {
    const st = memOffer;
    if (!st || busy) return;
    const cwd = config.cwd;
    let backups: string[] = [];
    if (!st.lean && st.files.length) {
      try {
        backups = await invoke<string[]>('memory_backup', { path: cwd, stamp: stamp() });
      } catch (e) {
        push({ role: 'error', text: `Couldn't back up the memory files, so nothing was changed: ${e}` });
        return;
      }
    }
    const msg = splitMessage(st, memTests, backups);
    setMemoryChoice(cwd, 'done');
    memStatus = null;
    await sendText(msg.cli, msg.shown, [], msg.cli, { task: true });
  }
  // The Settings switch reaches a pane's AI when it's idle (the conversation continues).
  let leanApplied: boolean | null = null;
  $effect(() => {
    const on = settings.leanMemory;
    const idle = opened && !busy;
    untrack(() => {
      if (leanApplied === null) leanApplied = on;
      else if (idle && leanApplied !== on) {
        leanApplied = on;
        invoke('set_skills', { paneId, skills: skillsPayload(config.skills, on) }).catch(() => {});
      }
    });
  });

  // ---- "Ask me first" forms written by Codex / Antigravity ----
  const FORM_ID = 'wren-form-';
  let formAtEnd: Question[] | null = null;
  function showFormAtEnd(failed: boolean) {
    const qs = formAtEnd;
    formAtEnd = null;
    if (!qs || failed) return;
    push({ role: 'question', approvalId: `${FORM_ID}${Date.now()}`, text: '', tool: providerLabel, questions: qs, questionState: 'waiting' });
    scrollToEnd(true);
    tell('question', qs.length > 1 ? `asked you ${qs.length} questions` : 'asked you a question', qs[0]?.question ?? 'Open Wren to answer.');
  }
  function queueOrSend(text: string) {
    queued = queued ? { text: queued.text ? `${queued.text}\n\n${text}` : text, files: queued.files } : { text, files: [] };
  }

  /** What a skill adds when it's turned on (the note in the chat). */
  const SKILL_NOTES: Partial<Record<Mode, string>> = {
    research: 'The final report is also saved in the project folder under research/.',
    journal: 'Describe your topic or attach a paper. It works in 9 stages, from topic to reviews, and waits for your OK after each one. Papers behind a paywall are listed with links: save them in journal/papers/ and tell it when they are there. Everything is kept in journal/.',
    visualize: 'Ask about an idea or algorithm: the animation is saved under visuals/ and opens in the browser panel.',
    design: 'Describe a screen, page or component: it is saved under designs/, opens in the browser panel, and Wren keeps every version (‹ › in the panel).',
    illustrate: 'Describe the image, attach the paper or files, or name a folder. Pick a size with the size button. It is saved under images/, opens in the browser panel, every version is kept, and Wren exports PNG, TIFF, PDF and SVG to images/export/.',
    ask: 'Before it starts, the AI asks you at least 5 questions as clickable forms.',
    plan: 'The AI writes a plan to .wren/memory/ and waits for your OK before changing code.',
  };

  /** Skills turned on or off (or a custom skill edited): the conversation continues. */
  async function changeSkills(before: string[] = []) {
    config.skills = liveSkills(config.skills);
    try {
      if (opened) await invoke('set_skills', { paneId, skills: skillsPayload(config.skills, settings.leanMemory) });
      const now = config.skills;
      const added = now.filter((id) => !before.includes(id));
      const removed = before.filter((id) => !now.includes(id) && skillById(id));
      if (!added.length && !removed.length) return;
      const name = (id: string) => skillById(id)?.name ?? (isMode(id) ? MODES[id].label : 'A skill');
      const parts: string[] = [];
      if (added.length) {
        parts.push(`${added.map(name).join(' + ')} ${added.length > 1 ? 'are' : 'is'} on.`);
        for (const id of added) if (isMode(id) && SKILL_NOTES[id]) parts.push(SKILL_NOTES[id]!);
      }
      if (removed.length) parts.push(`${removed.map(name).join(' + ')} ${removed.length > 1 ? 'are' : 'is'} off.`);
      if (!now.length) parts.push('Back to normal mode.');
      else if (now.length > 1) parts.push(`Skills on: ${now.map(name).join(', ')}.`);
      push({ role: 'info', text: parts.join(' ') });
      persist();
      scrollToEnd(true);
    } catch (e) {
      push({ role: 'error', text: String(e) });
    }
  }

  async function pickFolder() {
    const dir = await open({
      directory: true,
      multiple: false,
      title: 'Choose a project folder',
      defaultPath: config.cwd || defaultFolder || undefined,
    });
    if (typeof dir !== 'string' || dir === config.cwd) return;
    // An error is shown in the chat.
    await setFolder(dir).catch(() => {});
  }

  /** Another project folder (folder chip, or a paired phone). */
  async function setFolder(dir: string) {
    const from = config.cwd;
    config.cwd = dir;
    if (!opened || !convId || !messages.some((m) => m.role === 'user')) {
      await applyConfig(`Folder set to ${dir}`);
      return;
    }
    // A chat is going on: it continues in the new folder.
    try {
      await invoke('set_folder', { paneId, cwd: dir });
    } catch (e) {
      config.cwd = from;
      push({ role: 'error', text: String(e) });
      throw e;
    }
    folderMoved = { from: folderMoved?.from ?? from, to: dir };
    if (folderMoved.from === dir) folderMoved = null;
    push({ role: 'divider', text: `Folder changed to ${folderName}` });
    persist();
    scrollToEnd(true);
  }

  async function applyConfig(note: string) {
    if (!opened) return;
    try {
      await invoke('update_pane', { paneId, config: cfgOut() });
      markApplied();
      resetView();
      push({ role: 'info', text: `${note}. New conversation.` });
    } catch (e) {
      push({ role: 'error', text: String(e) });
    }
  }

  function resetView() {
    cancelEdit();
    forgetConversation();
    snap = null;
    snapFor = -1;
    preparing = false;
    freshChanges = [];
    workEnded(paneId);
    undoNotes.clear();
    refs = [];
    recapFrom = null;
    folderMoved = null;
    messages = [];
    busy = false;
    reportedModel = null;
    streamingId = null;
    limitHit = false;
    pendingLimit = null;
    stopWaiting();
    logs = [];
    thinking = false;
    clearPause();
    clearInterval(tickTimer);
    totals = emptyTotals();
  }

  async function newConversation() {
    try {
      await invoke('new_conversation', { paneId });
      resetView();
      if (useStartModel()) await changeModel();
      push({ role: 'info', text: 'New conversation started.' });
    } catch (e) {
      push({ role: 'error', text: String(e) });
    }
  }

  // ---- closing this pane (the × button) ----
  /** Works, or waits for a usage reset to go on: closing the pane keeps that running. */
  const working = $derived(busy || !!waiting);

  function requestClose() {
    if (working) {
      // The window keeps this task in the background (+page.svelte).
      persist();
      onclose?.(true);
    } else close();
  }

  /** Resolves when this pane can take a conversation. */
  export function whenOpened() {
    return openedReady;
  }
  /** The chat was deleted in the sidebar: stop, and save nothing more. */
  export async function discard() {
    await stopTask();
    convId = null;
  }

  /** Stop from the background list. */
  export async function stopTask() {
    stopWaiting();
    if (busy) await stop();
  }

  function close() {
    stopWaiting();
    // The conversation stays in the sidebar's local history so it can be reopened.
    persist();
    onclose?.(false);
  }

  async function stop() {
    try {
      await invoke('stop_pane', { paneId });
      stopped = true;
      permissionChangedLive = false;
      busy = false;
      clearPause();
      streamingId = null;
      expireApprovals();
      endTurn();
      revertAfterRetry();
      recordChanges();
      push({ role: 'info', text: 'Stopped. Your next message continues this conversation.' });
      if (queued) {
        unqueue();
        push({ role: 'info', text: 'Your queued message is back in the message box.' });
      }
      persist();
    } catch (e) {
      push({ role: 'error', text: String(e) });
    }
  }

  function changeProvider() {
    config.accountId = bestAccountId(config.provider);
    config.model = '';
    config.effort = '';
    ensureModels(config.provider, config.accountId);
    useStartModel();
    continueWith('switch');
  }

  /** Model/effort changed: the conversation continues with the new setting. */
  async function changeModel() {
    try {
      if (opened) await invoke('set_model', { paneId, model: config.model || null, effort: config.effort || null });
      persist();
    } catch (e) {
      push({ role: 'error', text: String(e) });
    }
  }

  /** Open a saved conversation here and continue it (sidebar). */
  export async function openConversation(id: string) {
    if (id === convId) return;
    if (working) {
      // The task keeps running; the chat opens in the pane that takes this place.
      return void (await onleave?.())?.openConversation(id);
    }
    try {
      if (busy) await invoke('stop_pane', { paneId });
      clearPause();
      queued = null;
      const conv = await getConversation(id);
      config.provider = conv.provider;
      config.accountId = conv.accountId;
      config.cwd = conv.cwd;
      config.permission = normalizePermission(conv.permission);
      config.model = currentModel(conv.provider, conv.accountId, conv.model ?? '');
      config.effort = conv.effort ?? '';
      config.skills = liveSkills(conv.skills ?? (conv.mode ? [conv.mode] : []));
      await invoke('resume_conversation', { paneId, config: cfgOut(), sessionId: conv.sessionId });
      markApplied();
      folderMoved = null;
      busy = false;
      streamingId = null;
      limitHit = false;
      logs = [];
      reportedModel = null;
      stopWaiting();
      pendingLimit = null;
      usageLog = conv.usage ?? [];
      const lastUser = [...(conv.messages ?? [])].reverse().find((m) => m.role === 'user');
      lastUserText = lastUser?.text ?? '';
      lastUserFiles = lastUser ? sentFiles(lastUser) : [];
      cancelEdit();
      snap = null;
      snapFor = -1;
      preparing = false;
      freshChanges = [];
      workEnded(paneId);
      undoNotes.clear();
      refs = [];
      messages = (conv.messages ?? []).map(expireSaved);
      nextId = messages.reduce((mx, m) => Math.max(mx, m.id + 1), 0);
      totals = { ...emptyTotals(), ...(conv.totals ?? {}) };
      convId = conv.id;
      convCreated = conv.createdAt;
      convTitle = conv.title;
      sessionId = conv.sessionId;
      onconv?.(conv.id);
      scrollToEnd(true);
    } catch (e) {
      push({ role: 'error', text: String(e) });
    }
  }

  /** Start a fresh conversation here (sidebar "New"). */
  export async function startNew() {
    if (working) {
      return void (await onleave?.())?.startNew();
    }
    await newConversation();
  }

  /** A fresh conversation in another project folder (the sidebar's "+" on a folder). */
  export async function startNewIn(cwd: string) {
    if (working) {
      return void (await onleave?.())?.startNewIn(cwd);
    }
    if (cwd === config.cwd) return newConversation();
    config.cwd = cwd;
    useStartModel();
    if (opened) await applyConfig(`Folder set to ${cwd}`);
    else resetView();
  }

  function changeAccount() {
    continueWith('switch');
  }

  /** Another GitHub account (or None): the CLI restarts with it, the conversation continues. */
  async function changeGithub() {
    try {
      if (opened) await invoke('set_github', { paneId, config: cfgOut() });
    } catch (e) {
      push({ role: 'error', text: String(e) });
    }
  }

  // A GitHub account removed in Accounts: this pane goes back to None.
  $effect(() => {
    if (github.loaded && config.githubAccountId && !findGithub(config.githubAccountId)) {
      untrack(() => {
        config.githubAccountId = '';
        changeGithub();
      });
    }
  });

  /** The user picked another account after hitting a limit. Never automatic. */
  function switchAccount() {
    if (!switchTo) return;
    config.accountId = switchTo;
    continueWith('limit');
  }

  async function send() {
    let text = input.trim();
    if ((!text && !attachments.length) || (busy && !paused)) return;
    if (text === '\\new') {
      input = '';
      await newConversation();
      return;
    }
    if (!config.cwd) {
      push({ role: 'error', text: 'Choose a project folder for this pane first.' });
      return;
    }
    if (refs.length && text) {
      text = withRefs($state.snapshot(refs), text);
      refs = [];
    }
    input = '';
    const files: SentFile[] = attachments.map(({ preview: _p, ...f }) => f);
    attachments = [];
    if (busy) return queueMessage(text, files);
    await submit(text, files);
  }

  /** A message from the message box or from a paired phone. */
  async function submit(text: string, files: SentFile[]) {
    autoContinued = false;
    // The pane got an account since its CLI started (e.g. the first one was just added).
    if (opened && config.accountId !== appliedAccount) {
      try {
        await invoke('update_pane', { paneId, config: cfgOut() });
        // The CLI starts fresh: the conversation so far goes along as a recap
        // (a private Codex thread gets it with the message anyway).
        const keeps = privateCodex() && appliedProvider === 'codex';
        if (messages.some((m) => m.role === 'user') && !recapFrom && !keeps) recapFrom = PROVIDERS[appliedProvider].label;
        markApplied();
      } catch {}
    }
    stopWaiting();
    limitHit = false;
    if (recapFrom) {
      const recap = buildRecap(recapSource(), text, recapFrom, 8000, 'switch');
      recapFrom = null;
      await sendText(recap, text, files, text);
      return;
    }
    await sendText(text, text, files);
  }

  /**
   * Send `cliText` to the CLI; show `shownText` in the chat. `request` = what the user asked (re-sent by Continue / Allow & retry).
   * `opts.edited`: an edited message; `opts.note`: a notice shown under it; `opts.history`: send Wren's copy of the chat (Codex after an edit).
   */
  async function sendText(cliText: string, shownText: string, files: SentFile[] = [], request = cliText, opts: { edited?: boolean; note?: string; history?: boolean; task?: boolean } = {}) {
    if (!convId) startConversation(shownText || files[0]?.name || 'Attachment');
    // A recap (cliText differs from what's shown) already carries the chat; a task from Wren (`opts.task`) doesn't.
    const history = (privateCodex() || opts.history) && (cliText === shownText || opts.task) ? codexHistory(request) : undefined;
    if (!isRecapBubble(shownText)) {
      lastUserText = request;
      lastUserFiles = files;
    }
    pendingLimit = null;
    sawLimitEvent = false;
    longPause = false;
    const turnId = push({ role: 'user', text: shownText, files: files.length ? files : undefined, edited: opts.edited || undefined });
    if (opts.note) push({ role: 'notice', text: opts.note });
    turnStart = messages.length;
    turnSentAt = Date.now();
    persist();
    busy = true;
    stopped = false;
    thinking = false;
    refusedThisTurn = false;
    lastToolSummary = '';
    turnStartedAt = tickNow = Date.now();
    clearInterval(tickTimer);
    tickTimer = setInterval(() => (tickNow = Date.now()), 1000);
    scrollToTurn();
    // The folder changed since the last message: the AI learns it with this one.
    const moved = folderMoved;
    folderMoved = null;
    if (moved) {
      cliText = `(Note from Wren: the project folder for this conversation is now ${moved.to}. Earlier messages and file paths refer to ${moved.from}. Work in the new folder from now on.)\n\n${cliText}`;
    }
    const restored = designNote;
    designNote = null;
    if (restored) cliText = `(Note from Wren: ${restored})\n\n${cliText}`;
    const undid = undoNotes;
    undoNotes = new Map();
    if (undid.size) cliText = `(Note from Wren: since your last answer the user ${[...undid.values()].slice(0, 30).join('; ')}. Read those files again before you change them.)\n\n${cliText}`;
    // Illustrate: the size and picture rule go with every message.
    if (hasSkill('illustrate')) cliText = `${imageNote(config)}\n\n${cliText}`;
    // A form the user didn't answer (they wrote instead) stops waiting.
    for (const m of messages) if (m.role === 'question' && m.questionState === 'waiting' && m.approvalId?.startsWith(FORM_ID)) m.questionState = 'expired';
    // Lean memory: a project with no memory yet gets the starter files first.
    if (settings.leanMemory && config.cwd && !memoryStarted.has(config.cwd)) {
      memoryStarted.add(config.cwd);
      await invoke('memory_start', { path: config.cwd }).catch(() => {});
    }
    await beginChanges(turnId);
    // Stop was pressed (or the chat changed) while the snapshot was taken.
    if (stopped || snapFor !== turnId) return;
    try {
      await invoke('send_message', {
        paneId,
        text: cliText,
        files: files.map((f) => f.path),
        history,
        codexPrivate: settings.codexPrivate,
      });
    } catch (e) {
      folderMoved = moved;
      designNote ??= restored;
      if (!undoNotes.size) undoNotes = undid;
      workEnded(paneId);
      busy = false;
      endTurn();
      push({ role: 'error', text: String(e) });
    }
  }

  // ---- "/" at the start of the message box: the skills, typed ----
  let slashIdx = $state(0);
  /** Esc closed the list: hidden until the text changes. */
  let slashOff = $state(false);
  const slashList = $derived.by(() => {
    if (slashOff || busy || missing) return [];
    const q = slashQuery(input);
    return q === null ? [] : matchSkills(q);
  });

  /** A skill from the "/" list or the empty pane's links turns on (next to any already on). */
  function useSkill(id: string) {
    if (slashQuery(input) !== null) input = '';
    const before = liveSkills(config.skills);
    if (!before.includes(id)) {
      config.skills = [...before, id];
      changeSkills(before);
    }
    inputEl?.focus();
  }

  function onKey(e: KeyboardEvent) {
    if (slashList.length) {
      const n = slashList.length;
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        slashIdx = (slashIdx + (e.key === 'ArrowDown' ? 1 : -1) + n) % n;
        return;
      }
      if ((e.key === 'Enter' && !e.shiftKey && !e.isComposing) || e.key === 'Tab') {
        e.preventDefault();
        useSkill(slashList[Math.min(slashIdx, n - 1)].id);
        return;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        slashOff = true;
        return;
      }
    }
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      send();
    }
  }

  // Links inside answers never navigate the app window: web links and the
  // project's pages open in the browser panel.
  function blockLinks(e: MouseEvent) {
    const t = e.target as HTMLElement;
    const copy = t.closest<HTMLButtonElement>('button.copybtn');
    if (copy) return void copyCode(copy);
    const mcopy = t.closest<HTMLButtonElement>('button.mathcopy');
    if (mcopy) return void copyMath(mcopy);
    const a = t.closest('a');
    if (!a) return;
    e.preventDefault();
    const href = a.getAttribute('href') ?? '';
    if (/^https?:\/\//i.test(href)) openInBrowser(href);
    else if (/\.(html?|svg)([?#].*)?$/i.test(href) && !/^[a-z][a-z0-9+.-]*:/i.test(href)) openVisual(decodeURIComponent(href.replace(/^file:\/\//, '').replace(/[?#].*$/, '')));
  }


  // ---- paired phones (src/lib/remote.svelte.ts) ----

  /** Wren's slot for this pane (pane-1 = 0). */
  const slot = untrack(() => Number(paneId.replace(/\D/g, '')) - 1);
  let markOpened: () => void = () => {};
  const openedReady = new Promise<void>((r) => (markOpened = r));

  function phoneMeta(): Omit<PhonePaneMeta, 'pos'> {
    const modelLabel = config.model ? modelName(modelList, config.model) : reportedModel ? modelName(modelList, reportedModel) : (defaultModel?.label ?? '');
    const problem = missing
      ? `The ${PROVIDERS[config.provider].bin} CLI isn't installed on the computer.`
      : !account
        ? `There's no ${providerLabel} account in Wren yet. Add one on the computer.`
        : !accountOk
          ? config.provider === 'antigravity'
            ? `"${account.name}" isn't the active Antigravity account.`
            : `"${account.name}" isn't signed in. Sign in on the computer.`
          : null;
    return {
      slot,
      provider: config.provider,
      accountId: config.accountId,
      accountName: account?.name ?? '',
      permission: config.permission,
      mode: firstMode(),
      skillNames: liveSkills(config.skills).map((id) => skillById(id)?.name ?? id),
      model: config.model ?? '',
      effort: config.effort ?? '',
      modelLabel,
      cwd: config.cwd,
      title: convId ? convTitle : '',
      convId,
      busy,
      startedAt: turnStartedAt,
      thinking,
      paused,
      pausedAt,
      queued: queued ? queued.text || `${queued.files.length} file(s)` : null,
      waitingFor: waitingQuestion ? 'question' : waitingApproval ? 'approval' : null,
      waitingLimit: waiting ? { ...waiting } : null,
      limitHit,
      problem,
      totals: { input: totals.input, output: totals.output, cost: totals.cost, hasCost: totals.hasCost },
    };
  }

  const cardById = (id: number) => {
    const m = messages.find((x) => x.id === id);
    if (!m) throw new Error('That card is gone (the chat changed).');
    return m;
  };

  const phoneApi: PaneRemote = {
    slot,
    meta: phoneMeta,
    messages: () => messages,
    isEmpty: () => !busy && !waiting && !messages.some((m) => m.role === 'user'),
    opened: () => openedReady,
    async send(text, files) {
      if (busy && !paused) throw new Error('This pane is still working. Pause it to queue a message, wait, or press Stop.');
      if (busy) {
        if (!text && !files.length) throw new Error('Type a message first.');
        return queueMessage(text, files);
      }
      if (missing) throw new Error(`The ${PROVIDERS[config.provider].bin} CLI isn't installed on the computer.`);
      if (text === '\\new') return newConversation();
      if (!text && !files.length) throw new Error('Type a message first.');
      if (!config.cwd) throw new Error('Choose a project folder for this pane first.');
      await submit(text, files);
    },
    stop: () => stop(),
    async edit(id, text, keepFiles) {
      const m = cardById(id);
      if (!editable(m)) throw new Error("That message can't be edited.");
      const files = keepFiles ? sentFiles(m) : [];
      if (!text.trim() && !files.length) throw new Error('Type a message first.');
      if (editingId === id) cancelEdit();
      await resendEdited(m, text.trim(), files);
    },
    editable,
    async pause(want) {
      if (want && !busy) throw new Error('This pane is not working.');
      await setPaused(want);
    },
    async approve(id, decision) {
      const m = cardById(id);
      if (decision === 'retry') {
        if (m.approvalState !== 'refused') throw new Error('Nothing to retry.');
        return allowAndRetry(m);
      }
      if (decision === 'keep') {
        if (m.approvalState === 'refused') {
          m.approvalState = 'kept';
          persist();
        }
        return;
      }
      if (m.approvalState !== 'waiting') throw new Error('That request was already answered.');
      await answerApproval(m, decision);
    },
    async answer(id, answers) {
      const m = cardById(id);
      if (m.questionState !== 'waiting') throw new Error('Those questions were already answered.');
      await answerQuestion(m, answers);
    },
    newChat: () => newConversation(),
    async config(patch) {
      const changesAI = (patch.provider !== undefined && patch.provider !== config.provider) || (patch.accountId !== undefined && patch.accountId !== config.accountId);
      const changesSkill = patch.mode !== undefined && patch.mode !== firstMode();
      if ((changesAI || changesSkill || (patch.cwd !== undefined && patch.cwd !== config.cwd)) && busy) {
        throw new Error('Wait until the pane finishes (or press Stop) to change this.');
      }
      if (changesAI) {
        if (patch.provider !== undefined && patch.provider !== config.provider) {
          config.provider = patch.provider;
          config.accountId = patch.accountId ?? bestAccountId(patch.provider);
          config.model = '';
          config.effort = '';
        } else if (patch.accountId !== undefined) {
          config.accountId = patch.accountId;
        }
        await continueWith('switch');
      }
      if (patch.permission !== undefined && normalizePermission(patch.permission) !== config.permission) {
        config.permission = normalizePermission(patch.permission);
        await changePermission();
      }
      if ((patch.model !== undefined && patch.model !== (config.model ?? '')) || (patch.effort !== undefined && patch.effort !== (config.effort ?? ''))) {
        if (patch.model !== undefined) config.model = patch.model;
        if (patch.effort !== undefined) config.effort = patch.effort;
        await changeModel();
      }
      if (changesSkill) {
        // The phone picks one built-in skill; the pane's own skills stay on.
        const before = liveSkills(config.skills);
        config.skills = [...(patch.mode ? [patch.mode] : []), ...before.filter((id) => !isMode(id))];
        await changeSkills(before);
      }
      if (patch.cwd !== undefined && patch.cwd.trim() && patch.cwd !== config.cwd) await setFolder(patch.cwd.trim());
    },
    async limit(action, accountId) {
      if (action === 'continue') return continueNow();
      if (action === 'cancel') return stopWaiting();
      if (action === 'dismiss') {
        limitHit = false;
        return;
      }
      if (!accountId || !otherAccounts.some((a) => a.id === accountId)) throw new Error('Pick another signed-in account.');
      switchTo = accountId;
      switchAccount();
    },
    openConversation: (id) => openConversation(id),
    async prepare(cfg) {
      if (busy) throw new Error('This pane is busy.');
      config.provider = cfg.provider;
      config.accountId = cfg.accountId || bestAccountId(cfg.provider);
      config.permission = normalizePermission(cfg.permission);
      config.model = cfg.model ?? '';
      config.effort = cfg.effort ?? '';
      config.skills = cfg.mode ? [cfg.mode] : [];
      if (cfg.cwd?.trim()) config.cwd = cfg.cwd.trim();
      if (!opened) throw new Error('The pane could not start.');
      await invoke('update_pane', { paneId, config: cfgOut() });
      markApplied();
      resetView();
      push({ role: 'info', text: 'New task from your phone.' });
    },
    async close() {
      if (busy) await stop();
      close();
    },
  };

  // While a phone is connected, tell it when this pane changes (cheap otherwise: nothing is read).
  $effect(() => {
    if (!remote.phones) return;
    void JSON.stringify(phoneMeta());
    void JSON.stringify(messages);
    untrack(() => paneChanged(slot));
  });

  const MOD = navigator.userAgent.includes('Mac') ? '⌘' : 'Ctrl+';
  const fmt = (n: number) => (n >= 1_000_000 ? (n / 1_000_000).toFixed(1) + 'M' : n >= 1000 ? (n / 1000).toFixed(1) + 'k' : String(n));

  onMount(async () => {
    registerPane(phoneApi);
    // An empty pane is a new chat.
    ensureModels(config.provider, config.accountId);
    if (!convId) useStartModel();
    const channel = new Channel<UiEvent>();
    channel.onmessage = handle;
    try {
      await invoke('open_pane', { paneId, config: cfgOut(), onEvent: channel });
      markApplied();
      opened = true;
      markOpened();
      nowTimer = setInterval(() => (now = Date.now()), 60_000);
    } catch (e) {
      markOpened();
      push({ role: 'error', text: String(e) });
    }
  });

  let nowTimer: ReturnType<typeof setInterval> | undefined;

  onDestroy(() => {
    workEnded(paneId);
    unregisterPane(slot);
    clearInterval(nowTimer);
    clearInterval(tickTimer);
    clearTimeout(pauseReminder);
    clearTimeout(jumpTimer);
    stopWaiting();
    invoke('close_pane', { paneId }).catch(() => {});
  });
</script>

<section class="pane" bind:this={paneEl} class:background inert={background} class:active class:busy class:short data-w={wcls} onpointerdown={onactivate} aria-label={`Conversation ${index + 1}`}>
  <PaneHeader
    bind:config
    {installed}
    w={wcls}
    {busy}
    {paused}
    title={headerTitle}
    canRename={!!convId}
    hasChat={messages.some((m) => m.role === 'user' || m.role === 'assistant')}
    {browserOpen}
    {closable}
    onprovider={changeProvider}
    onaccount={changeAccount}
    ongithub={changeGithub}
    onpermission={changePermission}
    onbrowser={() => {
      if (!browserOpen) panelTab = 'preview';
      browserOpen = !browserOpen;
    }}
    onaibrowser={changeAiBrowser}
    onnew={startNew}
    changeCount={answersWithChanges.length}
    {untracked}
    {freshCount}
    onfresh={goToFresh}
    onchanges={showChanges}
    onclose={requestClose}
    onrename={renameChat}
    onrefreshlimits={() => refreshLimits(config.accountId, config.provider)}
    onreveal={revealFolder}
    oncopychat={copyChat}
    {onopenaccounts}
  />

  {#if missing}
    <p class="banner">
      The <code>{PROVIDERS[config.provider].bin}</code> CLI wasn't found. Install it, then restart Wren.
    </p>
  {:else if !account}
    <p class="banner">
      There's no {providerLabel} account in Wren yet.
      <button class="linklike" onclick={() => onopenaccounts(config.provider)}>Open Accounts to add one</button>
    </p>
  {:else if account && !accountOk}
    <p class="banner">
      {#if config.provider === 'antigravity'}
        "{account.name}" isn't the active Antigravity account.
      {:else}
        "{account.name}" isn't signed in.
      {/if}
      <button class="linklike" onclick={() => onopenaccounts(config.provider)}>Open Accounts to sign in</button>
    </p>
  {/if}
  {#if waiting}
    <div class="banner limit" role="status">
      <span>
        Usage limit reached. Wren will continue automatically
        {waiting.known ? `at ${new Date(waiting.until).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })}` : 'after trying again'}
        (in {formatWait(waiting.until - clock)}). Keep Wren open.
      </span>
      <button class="ghost" onclick={continueNow}>Continue now</button>
      <button class="ghost" onclick={stopWaiting}>Cancel</button>
    </div>
  {/if}
  {#if limitHit}
    <div class="banner limit" role="alert">
      <span>This account hit its usage limit.</span>
      {#if otherAccounts.length}
        <label class="sr" for={`${paneId}-switch`}>Switch to account</label>
        <select id={`${paneId}-switch`} bind:value={switchTo}>
          {#each otherAccounts as a (a.id)}<option value={a.id}>{accountLabel(a)}</option>{/each}
        </select>
        <button class="ghost" onclick={switchAccount}>Switch and continue</button>
      {:else}
        <button class="linklike" onclick={() => onopenaccounts(config.provider)}>Add another account</button>
      {/if}
      <button class="ghost" onclick={() => (limitHit = false)} aria-label="Dismiss">Dismiss</button>
    </div>
  {/if}

  {#each warnings as x (x.w.key)}
    <div class="banner limit" class:critical={x.level === 'critical'} role="status">
      <span>
        <b>{x.level === 'critical' ? '⛔ Almost out:' : '⚠ Near the limit:'}</b>
        the {x.w.label} limit of "{account?.name ?? 'this account'}" is {Math.round(x.pct)}% used{x.w.resets_at ? ` (${resetText(x.w.resets_at, now)})` : ''}.
      </span>
      {#if x.level === 'critical'}<button class="linklike" onclick={() => onopenaccounts(config.provider)}>Accounts</button>{/if}
      <button class="ghost" onclick={() => (dismissedWarnings[warnKey(x.w.key, x.level, x.w.resets_at)] = true)}>Dismiss</button>
    </div>
  {/each}

  <div class="body" bind:this={bodyEl}>
  <div class="chat">
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="scrollwrap">
  <div class="messages" bind:this={listEl} onclick={blockLinks} onscroll={onListScroll} onwheel={userScrolls} ontouchmove={userScrolls} onkeydown={userScrolls}>
    {#if messages.length === 0}
      <div class="empty">
        <Logo size={40} color="var(--accent-fill)" hole="var(--surface)" />
        {#if !config.cwd}
          <h2>Choose a project folder to start</h2>
          <p>{providerLabel} works inside the folder you choose.</p>
          <button class="ghost" onclick={pickFolder}>Choose folder…</button>
        {:else}
          <h2>
            {#if currentSkill}What should {providerLabel} <em>{SKILL_VERB[currentSkill.id] ?? `do (${currentSkill.name})`}</em>?
            {:else}What should {providerLabel} do in <em>{folderName}</em>?{/if}
          </h2>
          <p>{currentSkill ? currentSkill.desc + '.' : PERM_LINE[config.permission]}</p>
          <div class="starters">
            {#each starters as st (st)}
              <button class="starter" onclick={() => useStarter(st)}>
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12h14M13 6l6 6-6 6" /></svg>
                <span>{st}</span>
              </button>
            {/each}
          </div>
          {#if !currentSkill}
            <p class="tryskills">
              Skills:
              {#each SKILLS.filter((sk) => ['ask', 'plan', 'review', 'design', 'research'].includes(sk.id)) as sk (sk.id)}<button class="linkish" disabled={busy || missing} onclick={() => useSkill(sk.id)}>{sk.name}</button>{/each}
              <span>or type <span class="kbd">/</span></span>
            </p>
          {/if}
          <p class="keys">Enter to send · Shift+Enter for a new line · <code>\new</code> starts over</p>
        {/if}
      </div>
    {/if}
    <div class="col">
    {#each older as it (itemKey(it))}{@render row(it)}{/each}
    {#if latest.length}
      <div class="turn" bind:this={turnEl} style:min-height={`${viewH}px`}>
        {#each latest as it (itemKey(it))}{@render row(it)}{/each}
      </div>
    {/if}
    </div>
  </div>
  {#if awayFromEnd}
    <button
      class="jumpend"
      transition:fade={{ duration: 120 }}
      onclick={jumpToEnd}
      title={busy ? 'Scroll to the latest output' : unseen ? 'New below · scroll to the end' : 'Scroll to the end'}
      aria-label={busy || unseen ? 'Scroll to the end, new output below' : 'Scroll to the end'}
    >
      <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M19 12l-7 7-7-7" /></svg>
      {#if busy || unseen}<span class="jumpdot" class:live={busy}></span>{/if}
    </button>
  {/if}
  </div>

  {#snippet editBox(m: Msg)}
  {@const later = laterTurns(m.id)}
  <div class="editbox" role="group" aria-label="Edit your message">
    {#if editFiles.length}
      <div class="atts" aria-label="Attached files">
        {#each editFiles as f, i (f.path)}
          <div class="att">
            {#if f.kind === 'image' && previews[f.path] && previews[f.path] !== 'missing'}
              <span class="attimg"><img src={previews[f.path]} alt={f.name} /></span>
            {:else}
              <span class="fchip" title={f.name}>
                <span class="ftag">{fileTag(f.name)}</span>
                <span class="fmeta"><span class="fname">{f.name}</span><span class="fsize">{fmtSize(f.size)}</span></span>
              </span>
            {/if}
            <button class="attx" onclick={() => editFiles.splice(i, 1)} aria-label={`Remove ${f.name}`} title="Remove">
              <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
            </button>
          </div>
        {/each}
      </div>
    {/if}
    <label class="sr" for={`${paneId}-edit`}>Edit your message</label>
    <textarea id={`${paneId}-edit`} bind:this={editEl} bind:value={editText} rows="2" oninput={sizeEdit} onkeydown={onEditKey}></textarea>
    {#if editConfirm}
      <div class="editwarn" role="alert">
        This removes {later === 1 ? 'your later message' : `your ${later} later messages`} and {later === 1 ? 'its answer' : 'their answers'}. Files the AI changed stay as they are.
      </div>
    {/if}
    <div class="editbar">
      <span class="edithint">{busy ? 'Sending stops the current task. ' : ''}Enter sends · Esc cancels</span>
      <button class="ghost" onclick={cancelEdit}>Cancel</button>
      {#if editConfirm}
        <button class="primary" onclick={() => submitEdit(true)}>Remove and send</button>
      {:else}
        <button class="primary" disabled={!editText.trim() && !editFiles.length} onclick={() => submitEdit()}>Send</button>
      {/if}
    </div>
  </div>
{/snippet}

{#snippet row(it: Item)}
      {#if it.kind === 'group'}
        {@const open = openTurns[it.key] ?? it.live}
        <div class="steps" class:live={it.live}>
          <button class="shead" aria-expanded={open} onclick={() => (openTurns[it.key] = !open)}>
            {#if it.live}
              <PeckingWren size={18} still={paused} />
              <span class="verb" class:pausedverb={paused}>{verb}</span>
              <span class="stime">{elapsed}</span>
            {:else}
              <span class="verb done">{it.durationMs !== undefined ? `Worked for ${fmtDuration(it.durationMs)}` : `${it.steps.length} step${it.steps.length === 1 ? '' : 's'}`}</span>
            {/if}
            <svg class="chev" class:open width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
          </button>
          {#if open && it.steps.length}
            <div class="slist">
              {#each it.steps as m (m.id)}
                {#if m.role === 'tool'}
                  {@const sl = stepLabel(m)}
                  <details class="srow" class:err={m.isError}>
                    <summary>
                      <span class="slabel">{sl.label}</span>
                      {#if sl.subject}<span class="ssubject">{sl.subject}</span>{/if}
                      {#if m.result === undefined && it.live}<span class="sstate">{paused ? 'paused' : 'running'}</span>{:else if m.isError}<span class="sstate bad">failed</span>{/if}
                      <svg class="schev" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
                    </summary>
                    <div class="sbody">
                      {#if m.detail}<pre class="scmd">{m.detail}</pre>{/if}
                      {#if m.result !== undefined}<pre class="sout">{m.result || '(no output)'}</pre>{:else}<p class="snone">{it.live ? 'Still running…' : 'No result.'}</p>{/if}
                    </div>
                  </details>
                {:else if m.role === 'approval' || m.role === 'question'}
                  {@const cl = cardLabel(m)}
                  <details class="srow card" class:err={cl.bad}>
                    <summary>
                      <span class="slabel">{cl.label}</span>
                      {#if cl.subject}<span class="ssubject">{cl.subject}</span>{/if}
                      <svg class="schev" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
                    </summary>
                    <div class="sbody">
                      {#if m.role === 'approval'}{@render approvalCard(m)}{:else}{@render questionCard(m)}{/if}
                    </div>
                  </details>
                {:else if m.role === 'info'}
                  <div class="snote">{m.text}</div>
                {:else}
                  <div class="snote md">{@html renderMarkdown(m.text)}</div>
                {/if}
              {/each}
            </div>
          {/if}
        </div>
      {:else}
        {@const m = it.m}
        {#if m.role === 'user' && editingId === m.id}
          {@render editBox(m)}
        {:else if m.role === 'user'}
          {#if sentFiles(m).length}
            <div class="uimgs">
              {#each sentFiles(m) as f (f.path)}
                {#if f.kind === 'image'}
                  {#if previews[f.path] && previews[f.path] !== 'missing'}
                    <button class="uthumb" onclick={() => (viewing = previews[f.path])} aria-label={`View ${f.name}`}><img src={previews[f.path]} alt={f.name} /></button>
                  {:else}
                    <span class="uthumb missing" title="This image is no longer on this computer">{previews[f.path] === 'missing' ? 'Image removed' : '…'}</span>
                  {/if}
                {:else}
                  <span class="fchip sent" title={f.name}>
                    <span class="ftag">{fileTag(f.name)}</span>
                    <span class="fmeta"><span class="fname">{f.name}</span><span class="fsize">{fmtSize(f.size)}</span></span>
                  </span>
                {/if}
              {/each}
            </div>
          {/if}
          {#if m.text}
            <div class="msg user" class:clamped={!expanded[m.id]} class:fade={tall[m.id] && !expanded[m.id]} use:measureTall={m.id}>{m.text}</div>
            {#if tall[m.id] || expanded[m.id]}
              <button class="more" aria-expanded={!!expanded[m.id]} onclick={() => (expanded[m.id] = !expanded[m.id])}>{expanded[m.id] ? 'Show less' : 'Show more'}</button>
            {/if}
          {/if}
          <div class="useractions">
            {#if m.edited}<span class="edited">Edited</span>{/if}
            {#if m.text}
              <button class="anscopy" class:copied={copiedAnswer === m.id} onclick={() => copyMine(m)} aria-label="Copy message" title="Copy message">
                {@html copiedAnswer === m.id ? CHECK_ICON : COPY_ICON}
                {#if copiedAnswer === m.id}<span>Copied</span>{/if}
              </button>
            {/if}
            {#if editable(m)}
              <button class="anscopy" onclick={() => startEdit(m)} aria-label="Edit message" title={busy ? 'Edit (sending stops the current task)' : 'Edit message'}>
                {@html EDIT_ICON}
              </button>
            {/if}
          </div>
        {:else if m.role === 'assistant'}
          <div class="msg assistant md">{@html renderMarkdown(m.text)}</div>
          {#if m.text.trim() && !(busy && m.id === streamingId)}
            <div class="answeractions">
              <button class="anscopy" class:copied={copiedAnswer === m.id} onclick={() => copyAnswer(m)} aria-label="Copy response" title="Copy response (Markdown)">
                {@html copiedAnswer === m.id ? CHECK_ICON : COPY_ICON}
                {#if copiedAnswer === m.id}<span>Copied</span>{/if}
              </button>
            </div>
          {/if}
        {:else if m.role === 'error'}
          <div class="msg error" role="alert">{m.text}</div>
        {:else if m.role === 'approval'}
          {@render approvalCard(m)}
        {:else if m.role === 'question'}
          {@render questionCard(m)}
        {:else if m.role === 'visual'}
          <div class="visual">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="14" rx="2" /><path d="m10 8.5 4.5 2.5-4.5 2.5z" /><path d="M8 21h8" /></svg>
            <span class="vtext"><b>{m.text}</b><small title={m.detail}>{m.detail && config.cwd && m.detail.startsWith(config.cwd) ? m.detail.slice(config.cwd.length).replace(/^[\\/]/, '') : m.detail}</small></span>
            <button class="primary" onclick={() => m.detail && openVisual(m.detail)}>Open</button>
          </div>
        {:else if m.role === 'changes' && m.changes}
          <div class="chgwrap" data-chg={m.id} use:watchBlock={m.id}>
            <ChangeBlock changes={m.changes} locked={busy} onundo={(p, u) => undoChanges(m, p, u)} onask={(r) => askAbout(m, r)} onpanel={showChanges} />
          </div>
        {:else if m.role === 'changes'}
          <div class="track" class:off={m.track === 'off'} role="status" title={m.track === 'none' ? "Files in .gitignore, secrets like .env and files above 5 MB aren't checked." : undefined}>
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={m.track === 'off' ? 'M12 9v4M12 17h.01M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z' : 'm5 12 5 5L20 7'} /></svg>
            <span>{m.text}</span>
          </div>
        {:else if m.role === 'divider'}
          <div class="divider" role="separator" aria-label={m.text}><span>{m.text}</span></div>
        {:else if m.role === 'notice'}
          <div class="msg notice" role="status">{m.text}</div>
        {:else if m.role !== 'tool'}
          <div class="msg info">{m.text}</div>
        {/if}
      {/if}
  {/snippet}

  {#snippet approvalCard(m: Msg)}
    <div class="msg approval" class:waiting={m.approvalState === 'waiting' || m.approvalState === 'refused'} role={m.approvalState === 'waiting' ? 'alertdialog' : 'group'} aria-label={`${m.tool} approval`}>
      <div class="ahead">
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="11" width="16" height="10" rx="2" /><path d="M8 11V7a4 4 0 0 1 8 0v4" /></svg>
        {#if m.approvalState === 'refused' || m.approvalState === 'retried' || m.approvalState === 'kept'}
          <span><b>{m.tool}</b> refused an action that needs your permission (it can't ask in this mode)</span>
        {:else if m.tool === 'ExitPlanMode'}
          <span><b>Plan ready</b>: {m.text}</span>
        {:else}
          <span><b>{m.tool}</b> wants to:</span>
        {/if}
      </div>
      {#if m.tool !== 'ExitPlanMode'}<pre class="acmd">{m.text}</pre>{/if}
      {#if m.detail}
        {#if m.tool === 'ExitPlanMode'}
          <div class="aplan md">{@html renderMarkdown(m.detail)}</div>
        {:else}
          <p class="adetail">{m.detail}</p>
        {/if}
      {/if}
      {#if m.approvalState === 'waiting'}
        <div class="abtns">
          <button class="primary" onclick={() => answerApproval(m, 'allow')}>{m.tool === 'ExitPlanMode' ? 'Start' : 'Allow'}</button>
          {#if m.allowSession && m.tool !== 'ExitPlanMode'}
            <button class="ghost" onclick={() => answerApproval(m, 'allow_session')} title="Allow this kind of action for the rest of this conversation">Allow for this chat</button>
          {/if}
          <button class="ghost" onclick={() => answerApproval(m, 'deny')}>{m.tool === 'ExitPlanMode' ? 'Keep planning' : 'Deny'}</button>
        </div>
      {:else if m.approvalState === 'refused'}
        <div class="abtns">
          <button class="primary" disabled={busy} onclick={() => allowAndRetry(m)} title="Send your last message again with Auto for one turn">Allow &amp; retry</button>
          <button class="ghost" onclick={() => { m.approvalState = 'kept'; persist(); }}>Keep refused</button>
        </div>
      {:else}
        <p class={`astate ${m.approvalState}`}>
          {#if m.approvalState === 'allowed'}✓ Allowed
          {:else if m.approvalState === 'allowed_session'}✓ Allowed for this chat
          {:else if m.approvalState === 'auto_allowed'}✓ Allowed when you switched to {m.autoBy ?? 'another permission'}
          {:else if m.approvalState === 'denied'}✗ Denied
          {:else if m.approvalState === 'retried'}↻ Retried with Auto for one turn
          {:else if m.approvalState === 'kept'}✗ Kept refused
          {:else}No longer waiting (the task ended or was stopped){/if}
        </p>
      {/if}
    </div>
  {/snippet}

  {#snippet questionCard(m: Msg)}
    <QuestionCard
      who={m.tool ?? PROVIDERS[config.provider].label}
      questions={m.questions ?? []}
      status={m.questionState ?? 'expired'}
      answers={m.answers}
      onsubmit={(a) => answerQuestion(m, a)}
    />
  {/snippet}

  <footer class="composer">
    {#if slashList.length}
      <div class="slash" id={`${paneId}-slash`} data-overlay role="listbox" aria-label="Skills">
        <div class="slash-h">Skills · ↑↓ to choose · Enter to use · Esc to close</div>
        {#each slashList as sk, i (sk.id)}
          <button class="pm-item" class:hl={i === slashIdx} role="option" aria-selected={i === slashIdx} onmousedown={(e) => e.preventDefault()} onclick={() => useSkill(sk.id)}>
            <span class="pm-tile accent"><SkillIcon mode={sk.id} /></span>
            <span class="pm-t"><span>{sk.name}</span><small>{sk.desc}</small></span>
            <span class="pm-kbd">/{sk.cmd}</span>
          </button>
        {/each}
      </div>
    {/if}
    {#if memOffer}
      <div class="membar" role="region" aria-label="Save tokens in this project">
        <svg class="mi" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4z" /><path d="M17 14v6M14 17h6" /></svg>
        <div class="mt">
          <b>Save tokens in this project</b>
          <span>
            {#if !memOffer.lean && memOffer.files.length}Split {memOffer.files.map((f) => `${f.path} (${f.lines} lines)`).join(', ')} into small files in .wren/memory/, so the AI reads only what a task needs.{:else}Split the large test files so the AI runs only the tests a task touches.{/if}
            Wren keeps a backup; the AI does it in this chat.
          </span>
          {#if memOffer.bigTests.length && !memOffer.lean && memOffer.files.length}
            <label class="mtick"><input type="checkbox" bind:checked={memTests} /> Also split {memOffer.bigTests.length} large test file{memOffer.bigTests.length === 1 ? '' : 's'} <small title={memOffer.bigTests.map((f) => `${f.path} (${f.lines} lines)`).join('\n')}>({memOffer.bigTests.slice(0, 2).map((f) => f.path.split('/').pop()).join(', ')}{memOffer.bigTests.length > 2 ? ', …' : ''})</small></label>
          {/if}
        </div>
        <div class="mb">
          <button class="primary" disabled={busy || missing || !accountOk} onclick={splitMemory}>Split</button>
          <button class="ghost" onclick={() => (memLater = config.cwd)}>Not now</button>
          <button class="ghost" title="Don't ask again for this folder" onclick={() => { setMemoryChoice(config.cwd, 'never'); memStatus = null; }}>Never</button>
        </div>
      </div>
    {/if}
    {#if queued}
      <div class="queued" role="status">
        <span class="qtag">Queued</span>
        <span class="qtext" title={queued.text}>{queued.text || `${queued.files.length} file${queued.files.length === 1 ? '' : 's'}`}{queued.text && queued.files.length ? ` · ${queued.files.length} file${queued.files.length === 1 ? '' : 's'}` : ''}</span>
        <span class="qhint">{paused ? 'sent when the task finishes after Resume' : 'sent when the task finishes'}</span>
        <button class="ghost" onclick={unqueue} title="Put it back into the message box">Edit</button>
      </div>
    {/if}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="inputbox"
      class:dragover={dragOver}
      ondragover={(e) => { if (e.dataTransfer?.types.includes('Files')) { e.preventDefault(); dragOver = true; } }}
      ondragleave={() => (dragOver = false)}
      ondrop={onDrop}
    >
      {#if attachments.length}
        <div class="atts" aria-label="Attached files">
          {#each attachments as a, i (a.path)}
            <div class="att">
              {#if a.kind === 'image' && a.preview}
                <button class="attimg" onclick={() => (viewing = a.preview)} aria-label={`View ${a.name}`}><img src={a.preview} alt={a.name} /></button>
              {:else}
                <span class="fchip" title={a.name}>
                  <span class="ftag">{fileTag(a.name)}</span>
                  <span class="fmeta"><span class="fname">{a.name}</span><span class="fsize">{fmtSize(a.size)}</span></span>
                </span>
              {/if}
              <button class="attx" onclick={() => attachments.splice(i, 1)} aria-label={`Remove ${a.name}`} title="Remove">
                <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
              </button>
            </div>
          {/each}
        </div>
      {/if}
      {#if refs.length}
        <div class="refs" aria-label="Lines you ask about">
          {#each refs as r, i (r.path + r.lines)}
            <span class="ref" title={`${r.path}, lines ${r.lines}`}>
              <span>{r.path.split('/').pop()} {r.lines}</span>
              <button onclick={() => refs.splice(i, 1)} aria-label={`Remove ${r.path} ${r.lines}`} title="Remove">
                <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
              </button>
            </span>
          {/each}
        </div>
      {/if}
      <label class="sr" for={`${paneId}-input`}>Message</label>
      <textarea
        id={`${paneId}-input`}
        bind:this={inputEl}
        rows="2"
        bind:value={input}
        onkeydown={onKey}
        oninput={() => { slashOff = false; slashIdx = 0; }}
        aria-controls={slashList.length ? `${paneId}-slash` : undefined}
        onpaste={onPaste}
        placeholder={paused ? 'Paused. Messages you send now are queued until the task finishes.' : busy ? 'Working…' : refs.length ? 'What should change in these lines?' : hasSkill('research') ? `Research question for ${providerLabel}` : hasSkill('journal') ? `Your research topic, or a paper to start from (${providerLabel})` : hasSkill('study') ? `What do you want to learn? (${providerLabel})` : hasSkill('design') ? `What should ${providerLabel} design?` : hasSkill('illustrate') ? `What should ${providerLabel} illustrate? Attach a paper, data or a style image` : `Message ${providerLabel}`}
        disabled={missing}
      ></textarea>
      <div class="tools">
        <button class="ib" onclick={pickFiles} disabled={missing} aria-label="Attach files" title="Attach files: images, PDFs, spreadsheets, zips, code… up to 100 MB each. You can also paste or drop them here.">
          <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m21.4 11.1-9.2 9.2a6 6 0 0 1-8.5-8.5l9.2-9.2a4 4 0 0 1 5.7 5.7l-9.2 9.2a2 2 0 0 1-2.8-2.8l8.5-8.5" /></svg>
        </button>
        <SkillsMenu bind:skills={config.skills} provider={config.provider} disabled={busy || missing} onchange={changeSkills} />
        {#if hasSkill('illustrate')}<ImageSizeMenu bind:config provider={config.provider} disabled={missing} />{/if}
        <button class="chip fold" onclick={pickFolder} disabled={busy} title={config.cwd ? `Project folder: ${config.cwd}` : 'Choose a project folder'}>
          <FolderIcon cwd={config.cwd} />
          <span class="fold-n">{folderName || 'Choose folder'}</span>
          <svg class="cv" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
        </button>
        <span class="spacer"></span>
        <ModelPicker
          provider={config.provider}
          accountId={config.accountId}
          bind:model={config.model}
          bind:effort={config.effort}
          disabled={busy || missing}
          onchange={changeModel}
          onmanage={onmodels}
        />
        {#if busy}
          <button
            class="chip pausebtn"
            class:on={paused}
            onclick={togglePause}
            aria-pressed={paused}
            title={paused ? `Resume the task (${MOD}P)` : `Pause the task: ${providerLabel} and its commands freeze where they are (${MOD}P; ${MOD}⇧P for all panes)`}
          >
            {#if paused}
              <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 4.5v15l12.5-7.5z" /></svg>
              <span class="pz-l">Resume</span>
            {:else}
              <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="6" y="4.5" width="4" height="15" rx="1" /><rect x="14" y="4.5" width="4" height="15" rx="1" /></svg>
              <span class="pz-l">Pause</span>
            {/if}
          </button>
          {#if paused && (input.trim() || attachments.length)}
            <button class="send" onclick={send} aria-label="Queue message" title="Queue: sent when the task finishes">
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 19V5M6 11l6-6 6 6" /></svg>
            </button>
          {/if}
          <button class="send stop" onclick={stop} aria-label="Stop" title="Stop the current task">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="6" y="6" width="12" height="12" rx="2" /></svg>
          </button>
        {:else}
          <button class="send" onclick={send} disabled={(!input.trim() && !attachments.length) || missing} aria-label="Send">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 19V5M6 11l6-6 6 6" /></svg>
          </button>
        {/if}
      </div>
    </div>
  </footer>
  <div class="usage">
    {#if reportedModel}<span class="rmodel" title={`Model reported by the CLI: ${reportedModel}`}>{modelName(modelList, reportedModel)}</span> ·{/if}
    {fmt(totals.input)} in · {fmt(totals.output)} out
    {#if totals.hasCost}· ≈ ${totals.cost < 0.01 && totals.cost > 0 ? totals.cost.toFixed(4) : totals.cost.toFixed(2)}
      <span class="muted">(API-price estimate{totals.unpriced ? '; some turns had no known price' : ''})</span>
    {:else if totals.unpriced}· <span class="muted">cost unknown for {pricedModel || 'this model'}</span>{/if}
    {#if config.provider !== 'antigravity' && mainWindows.length}
      <button
        class="limmeter"
        onclick={() => refreshLimits(config.accountId, config.provider)}
        title={`Plan limits of "${account?.name ?? ''}" from ${providerLabel}. Click to refresh.\n` + mainWindows.map((w) => `${w.label}: ${Math.round(usedNow(w, now))}% used${w.resets_at ? ', ' + resetText(w.resets_at, now) : ''}`).join('\n')}
      >
        {#each mainWindows as w (w.key)}
          {@const pct = usedNow(w, now)}
          {@const lv = levelOf(pct)}
          <span class="lm">
            {w.key === 'five_hour' ? 'Session' : 'Week'}
            <span class={`mini ${lv}`} style={`--fill: var(--series-${config.provider})`}><span style={`width: ${Math.min(100, pct)}%`}></span></span>
            {Math.round(pct)}%{lv === 'critical' ? ' ⛔' : lv === 'warn' ? ' ⚠' : ''}
          </span>
        {/each}
      </button>
    {/if}
  </div>
  </div>
  {#if browserOpen}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="vsplit"
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize the browser"
      aria-valuenow={Math.round(browserShare * 100)}
      tabindex="0"
      onpointerdown={dragDivider}
      onkeydown={nudgeDivider}
    ></div>
    <div class="bpane" class:cover={panelTab === 'changes' && wcls !== 'l'} style:flex-basis={`${browserShare * 100}%`}>
      <BrowserPanel bind:this={browser} bind:tab={panelTab} changeCount={answersWithChanges.length} {paneId} onclose={() => (browserOpen = false)} onrestore={(note) => (designNote = designNote ? `${designNote} Then: ${note}` : note)}>
        {#snippet changes()}
          <ChangesPanel answers={answersWithChanges} {untracked} locked={busy} onundo={undoChanges} onask={askAbout} />
        {/snippet}
      </BrowserPanel>
    </div>
  {/if}
  </div>
  {#if viewing}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="lightbox" onclick={() => (viewing = null)}>
      <img src={viewing} alt="Attached" />
      <button class="ghost" onclick={() => (viewing = null)}>Close</button>
    </div>
  {/if}
</section>

<svelte:window onfocus={checkSeen} onkeydown={(e) => { if (e.key === 'Escape' && viewing) viewing = null; }} />

<style>
  .pane {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    overflow: hidden;
  }
  .pane.background { display: none; }
  .pane { transition: border-color 0.15s, box-shadow 0.15s; }
  .pane.active {
    border-color: color-mix(in srgb, var(--accent-fill) 60%, var(--border));
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent-fill) 35%, transparent);
  }
  .spacer { flex: 1; min-width: 4px; }
  .banner { margin: 0; padding: 8px 12px; background: var(--warn-bg); color: var(--text); font-size: 13px; }
  /* The chat, and the browser panel next to it when open. */
  .body { position: relative; flex: 1; min-height: 0; display: flex; }
  .chat { flex: 1 1 0; min-width: 240px; display: flex; flex-direction: column; min-height: 0; }
  .bpane { flex: 0 0 50%; min-width: 240px; display: flex; min-height: 0; border-left: 1px solid var(--border); }
  /* The code changes need the room: in a narrow pane they cover the chat. */
  .bpane.cover { position: absolute; inset: 0; z-index: 4; border-left: 0; background: var(--surface); }
  .refs { display: flex; flex-wrap: wrap; gap: 6px; padding: 0 4px 4px; }
  .ref { display: inline-flex; align-items: center; gap: 5px; max-width: 100%; height: 25px; padding: 0 4px 0 9px; border-radius: 7px; background: var(--accent-soft); color: var(--accent); font-family: var(--mono); font-size: 11.5px; }
  .ref span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ref button { display: grid; place-items: center; width: 18px; height: 18px; padding: 0; border: 0; border-radius: 5px; background: transparent; color: inherit; cursor: pointer; flex: none; }
  .ref button:hover { background: color-mix(in srgb, var(--accent-fill) 30%, transparent); }
  .vsplit { flex: 0 0 6px; margin: 0 -3px; cursor: col-resize; z-index: 1; position: relative; }
  .vsplit:hover, .vsplit:focus-visible { background: color-mix(in oklab, var(--accent-fill) 40%, transparent); outline: none; }
  .pausebtn { color: var(--text); flex: none; }
  .pausebtn.on { background: var(--accent-soft); color: var(--accent); font-weight: 600; }
  .shead .verb.pausedverb { color: var(--accent); }
  .queued { max-width: 64rem; margin: 0 auto 6px; display: flex; align-items: center; gap: 8px; padding: 5px 6px 5px 10px; border: 1px dashed var(--border); border-radius: 8px; font-size: 12px; color: var(--muted); }
  .queued .qtag { flex-shrink: 0; font-weight: 600; color: var(--accent); }
  .queued .qtext { min-width: 0; flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); }
  .queued .qhint { flex-shrink: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .queued button { padding: 2px 8px; font-size: 12px; }
  .visual { display: flex; align-items: center; gap: 10px; border: 1px solid var(--border); border-radius: 10px; padding: 8px 10px 8px 12px; background: var(--surface-2); font-size: 13px; }
  .visual svg { color: var(--accent); flex-shrink: 0; }
  .vtext { display: flex; flex-direction: column; min-width: 0; flex: 1; }
  .vtext b { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .vtext small { color: var(--muted); font-size: 11.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .scrollwrap { position: relative; flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .jumpend {
    position: absolute; left: 50%; bottom: 12px; transform: translateX(-50%); z-index: 3;
    width: 34px; height: 34px; border-radius: 50%; padding: 0;
    display: grid; place-items: center;
    border: 1px solid var(--border); background: var(--surface); color: var(--text);
    box-shadow: 0 2px 8px rgb(0 0 0 / 0.14); cursor: pointer;
  }
  .jumpend:hover { background: var(--surface-2); }
  .jumpend:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .jumpdot {
    position: absolute; top: 1px; right: 1px; width: 9px; height: 9px; border-radius: 50%;
    background: var(--accent); border: 2px solid var(--surface);
  }
  .jumpdot.live { animation: jumppulse 1.4s ease-in-out infinite; }
  @keyframes jumppulse { 50% { opacity: 0.35; } }
  @media (prefers-reduced-motion: reduce) { .jumpdot.live { animation: none; } }
  .messages {
    position: relative;
    flex: 1;
    overflow-y: auto;
    padding: 16px;
    display: flex;
    flex-direction: column;
  }
  /* The conversation stays in a centered column (max 5xl = 64rem), like Claude Desktop. */
  .col { width: 100%; max-width: 64rem; margin: 0 auto; display: flex; flex-direction: column; gap: 10px; }
  .turn { display: flex; flex-direction: column; gap: 10px; }
  .user.clamped { max-height: calc(1.5em * 8 + 16px); overflow: hidden; }
  .user.fade { mask-image: linear-gradient(to bottom, #000 calc(100% - 2.5em), transparent); -webkit-mask-image: linear-gradient(to bottom, #000 calc(100% - 2.5em), transparent); }
  .more { align-self: flex-end; margin-top: -4px; border: 0; background: none; color: var(--muted); font: inherit; font-size: 12px; padding: 2px 4px; cursor: pointer; text-decoration: underline; text-underline-offset: 2px; }
  .more:hover { color: var(--text); }
  .answeractions { display: flex; margin-top: -6px; }
  .useractions { align-self: flex-end; display: flex; align-items: center; gap: 2px; margin-top: -6px; }
  .edited { font-size: 11.5px; color: var(--muted); margin-right: 4px; }
  .editbox { align-self: flex-end; width: min(100%, 44rem); border: 1px solid var(--accent); border-radius: 14px; background: var(--bg); padding: 8px 8px 6px 10px; display: flex; flex-direction: column; gap: 6px; }
  .editbox textarea { min-height: 48px; }
  .editbar { display: flex; align-items: center; gap: 6px; }
  .edithint { flex: 1; min-width: 0; font-size: 11.5px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .editwarn { font-size: 12.5px; color: var(--text); background: var(--surface-2); border-radius: 8px; padding: 6px 8px; }
  .anscopy {
    display: inline-flex; align-items: center; gap: 4px;
    min-width: 28px; min-height: 28px; padding: 0 6px; justify-content: center;
    border: 0; border-radius: 6px; background: none; color: var(--muted); font: inherit; font-size: 12px; cursor: pointer;
  }
  .anscopy:hover, .anscopy:focus-visible { color: var(--text); background: var(--surface); }
  .anscopy.copied { color: var(--ok); }
  .md :global(.codeblock) { position: relative; }
  .md :global(.codeblock pre) { padding-right: 44px; }
  .md :global(.copybtn) {
    position: absolute; top: 6px; right: 6px;
    display: inline-flex; align-items: center; gap: 4px;
    min-width: 28px; min-height: 28px; padding: 0 7px; justify-content: center;
    border: 1px solid var(--border); border-radius: 6px;
    background: var(--bg); color: var(--muted); font: inherit; font-size: 12px; cursor: pointer;
    opacity: 0.85;
  }
  .md :global(.copybtn:hover), .md :global(.copybtn:focus-visible) { color: var(--text); opacity: 1; }
  .md :global(.copybtn.copied) { color: var(--ok); opacity: 1; }

  /* Cowork-style step group: one per turn. */
  .steps { align-self: stretch; display: flex; flex-direction: column; gap: 6px; }
  .shead {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    align-self: flex-start;
    background: none;
    border: 0;
    padding: 2px 0;
    color: var(--muted);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
  }
  .shead:hover { color: var(--text); }
  .shead .verb { color: var(--text); font-weight: 500; }
  .shead .verb.done { color: var(--muted); font-weight: 400; }
  .shead:hover .verb.done { color: var(--text); }
  .stime { font-variant-numeric: tabular-nums; font-size: 12.5px; }
  .chev { transition: transform 0.15s ease; }
  .chev.open { transform: rotate(90deg); }
  .slist { border: 1px solid var(--border); border-radius: 10px; overflow: hidden; margin-left: 2px; }
  .srow + .srow, .srow + .snote, .snote + .srow, .snote + .snote { border-top: 1px solid var(--border); }
  .srow summary {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 9px 12px;
    cursor: pointer;
    list-style: none;
    font-size: 13px;
    color: var(--muted);
    min-width: 0;
  }
  .srow summary::-webkit-details-marker { display: none; }
  .srow summary:hover { background: var(--surface-2); }
  .slabel { color: var(--muted); white-space: nowrap; }
  .ssubject { color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .sstate { font-size: 11.5px; color: var(--muted); white-space: nowrap; }
  .sstate.bad { color: var(--danger); }
  .srow.err .slabel { color: var(--danger); }
  .schev { flex-shrink: 0; transition: transform 0.15s ease; }
  .srow[open] .schev { transform: rotate(90deg); }
  .sbody { padding: 0 12px 10px; display: flex; flex-direction: column; gap: 6px; }
  .scmd, .sout { margin: 0; font-family: var(--mono); font-size: 12px; background: var(--bg); border: 1px solid var(--border); border-radius: 8px; padding: 8px 10px; white-space: pre-wrap; word-break: break-word; max-height: 240px; overflow: auto; }
  .scmd { color: var(--text); }
  .sout { color: var(--muted); }
  .snone { margin: 0; color: var(--muted); font-size: 12px; }
  .snote { padding: 9px 12px; font-size: 13px; color: var(--muted); }
  /* An answered card inside the steps: the full card when opened. */
  .srow.card .sbody { padding-top: 2px; }
  .empty {
    margin: auto;
    width: 100%;
    max-width: 30rem;
    padding: 24px 8px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
  }
  .empty h2 { margin: 12px 0 6px; font-size: 20px; line-height: 1.25; letter-spacing: -0.01em; font-weight: 650; color: var(--text); }
  .empty h2 em { font-style: normal; color: var(--accent); }
  .empty p { margin: 0 0 16px; color: var(--muted); font-size: 13px; line-height: 1.5; }
  .membar {
    display: flex; align-items: flex-start; gap: 10px; margin: 0 0 8px; padding: 10px 12px; border-radius: 12px;
    border: 1px solid color-mix(in srgb, var(--accent) 30%, var(--border)); background: var(--accent-soft); font-size: 12.5px;
  }
  .membar .mi { flex: none; color: var(--accent); margin-top: 1px; }
  .membar .mt { flex: 1; min-width: 0; display: grid; gap: 3px; }
  .membar .mt b { font-weight: 600; font-size: 13px; }
  .membar .mt span { color: var(--muted); line-height: 1.45; }
  .membar .mtick { display: flex; align-items: center; gap: 6px; margin-top: 3px; cursor: pointer; }
  .membar .mtick small { color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .membar .mb { display: flex; gap: 6px; flex: none; align-items: center; }
  :global(.pane[data-w='s']) .membar, :global(.pane[data-w='xs']) .membar { flex-wrap: wrap; }
  :global(.pane[data-w='s']) .membar .mb, :global(.pane[data-w='xs']) .membar .mb { width: 100%; justify-content: flex-end; }
  .starters { width: 100%; display: flex; flex-direction: column; border: 1px solid var(--border); border-radius: 12px; overflow: hidden; text-align: left; }
  .starter { display: flex; align-items: center; gap: 10px; padding: 10px 12px; border: 0; background: transparent; color: var(--text); font: inherit; font-size: 13px; text-align: left; cursor: pointer; }
  .starter + .starter { border-top: 1px solid var(--border); }
  .starter:hover { background: var(--surface-2); }
  .starter svg { color: var(--muted); flex: none; }
  .starter span { flex: 1; min-width: 0; }
  .empty .tryskills { margin: 14px 0 0; display: flex; flex-wrap: wrap; justify-content: center; align-items: center; gap: 4px 6px; font-size: 12.5px; }
  .linkish { border: 0; background: transparent; padding: 2px 4px; border-radius: 5px; color: var(--accent); font: inherit; font-size: 12.5px; font-weight: 550; cursor: pointer; }
  .linkish:hover:not(:disabled) { background: var(--accent-soft); }
  .linkish:disabled { opacity: 0.5; cursor: default; }
  .kbd { font-family: var(--mono); font-size: 11px; padding: 1px 5px; border-radius: 5px; border: 1px solid var(--border); background: var(--surface-2); }
  .empty .keys { margin: 12px 0 0; font-size: 11.5px; opacity: 0.85; }
  .hint { font-size: 12px; }
  .msg { max-width: 100%; overflow-wrap: anywhere; line-height: 1.5; }
  .user {
    align-self: flex-end;
    max-width: 85%;
    background: var(--user-bg);
    color: var(--user-text);
    padding: 8px 12px;
    border-radius: 14px 14px 4px 14px;
    white-space: pre-wrap;
  }
  .assistant { align-self: stretch; }
  .error { color: var(--danger); background: var(--danger-bg); padding: 8px 12px; border-radius: 8px; white-space: pre-wrap; font-size: 13px; }
  .info { color: var(--muted); font-size: 12px; text-align: center; }
  .approval { border: 1px solid var(--border); border-radius: 10px; padding: 10px 12px; background: var(--surface-2); display: flex; flex-direction: column; gap: 8px; font-size: 13px; }
  .approval.waiting { border-color: var(--accent-fill); box-shadow: 0 0 0 1px var(--accent-fill); }
  .ahead { display: flex; align-items: center; gap: 8px; color: var(--text); }
  .ahead svg { color: var(--accent); flex-shrink: 0; }
  .acmd { margin: 0; font-family: var(--mono); font-size: 12px; background: var(--bg); border: 1px solid var(--border); border-radius: 8px; padding: 8px 10px; white-space: pre-wrap; word-break: break-word; max-height: 180px; overflow: auto; }
  .adetail { margin: 0; color: var(--muted); font-size: 12.5px; white-space: pre-wrap; }
  .aplan { max-height: 280px; overflow: auto; background: var(--bg); border: 1px solid var(--border); border-radius: 8px; padding: 8px 12px; }
  .abtns { display: flex; gap: 8px; flex-wrap: wrap; }
  .abtns button { min-height: 32px; }
  .astate { margin: 0; font-size: 12.5px; font-weight: 600; color: var(--muted); }
  .astate.allowed, .astate.allowed_session, .astate.auto_allowed { color: var(--ok); }
  .astate.denied, .astate.kept { color: var(--danger); }
  .divider { display: flex; align-items: center; gap: 10px; color: var(--muted); font-size: 12px; margin: 4px 0; }
  .divider::before, .divider::after { content: ''; flex: 1; border-top: 1px solid var(--border); }
  .divider span { max-width: 80%; text-align: center; overflow-wrap: anywhere; }
  .notice { background: var(--warn-bg); color: var(--text); padding: 8px 12px; border-radius: 8px; font-size: 13px; }
  .chgwrap { min-width: 0; scroll-margin-top: 12px; }
  .track { display: flex; align-items: flex-start; gap: 7px; min-width: 0; color: var(--muted); font-size: 12.5px; line-height: 1.45; }
  .track svg { flex: none; margin-top: 2px; }
  .track span { min-width: 0; overflow-wrap: anywhere; }
  .track.off { padding: 8px 12px; border-radius: 8px; background: var(--warn-bg); color: var(--text); font-size: 13px; }
  .composer { position: relative; padding: 4px 12px 0; }
  .slash {
    position: absolute; left: 12px; bottom: calc(100% - 2px); z-index: 20; width: min(380px, calc(100% - 24px)); padding: 6px;
    border: 1px solid var(--border); border-radius: 12px; background: var(--surface); box-shadow: 0 18px 44px rgb(0 0 0 / 0.18), 0 2px 6px rgb(0 0 0 / 0.08);
  }
  .slash-h { padding: 4px 8px 6px; font-size: 11.5px; color: var(--muted); }
  .composer .inputbox { max-width: 64rem; margin: 0 auto; }
  .inputbox.dragover { border-color: var(--accent); background: color-mix(in oklab, var(--accent-fill) 8%, var(--bg)); }
  .atts { display: flex; flex-wrap: wrap; gap: 8px; padding: 2px 0 4px; }
  .att { position: relative; }
  .attimg, .uthumb { padding: 0; border: 1px solid var(--border); border-radius: 8px; overflow: hidden; background: var(--surface-2); cursor: zoom-in; display: block; }
  .attimg img { width: 56px; height: 56px; object-fit: cover; display: block; }
  .attx {
    position: absolute;
    top: -6px;
    right: -6px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--text);
    display: grid;
    place-items: center;
    padding: 0;
    cursor: pointer;
  }
  .uimgs { align-self: flex-end; display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 6px; max-width: 85%; }
  .uthumb img { width: 120px; height: 120px; object-fit: cover; display: block; }
  .fchip { display: inline-flex; align-items: center; gap: 8px; height: 56px; max-width: 220px; padding: 0 10px 0 6px; border: 1px solid var(--border); border-radius: 8px; background: var(--surface-2); }
  .fchip.sent { height: 48px; background: var(--surface); }
  .ftag { flex-shrink: 0; min-width: 38px; height: 38px; padding: 0 4px; border-radius: 6px; background: var(--accent-fill); color: #17181c; font-size: 10px; font-weight: 700; display: grid; place-items: center; letter-spacing: 0.02em; }
  .fmeta { display: flex; flex-direction: column; min-width: 0; }
  .fname { font-size: 12.5px; color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .fsize { font-size: 11px; color: var(--muted); }
  .uthumb.missing { width: 120px; height: 40px; display: grid; place-items: center; font-size: 11px; color: var(--muted); cursor: default; }
  .lightbox { position: fixed; inset: 0; z-index: 50; background: rgb(0 0 0 / 0.75); display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; padding: 24px; }
  .lightbox img { max-width: 100%; max-height: calc(100% - 60px); border-radius: 8px; box-shadow: 0 10px 40px rgb(0 0 0 / 0.5); }
  .inputbox {
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface);
    padding: 8px 6px 6px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.04);
    transition: border-color 0.15s, box-shadow 0.15s;
  }
  .inputbox:focus-within { border-color: color-mix(in srgb, var(--accent-fill) 70%, var(--border)); box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent-fill) 18%, transparent); }
  .inputbox .atts { padding: 2px 4px 4px; }
  textarea {
    resize: none;
    font: inherit;
    font-size: 14px;
    line-height: 1.5;
    color: var(--text);
    background: transparent;
    border: 0;
    outline: none;
    padding: 2px 7px;
    min-height: 44px;
  }
  textarea::placeholder { color: var(--muted); opacity: 0.85; }
  .tools { display: flex; align-items: center; gap: 2px; min-width: 0; }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    height: 30px;
    padding: 0 9px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;
    transition: background 0.15s, color 0.15s;
  }
  .chip span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chip:hover:not(:disabled) { background: var(--surface-2); color: var(--text); }
  .chip:disabled { opacity: 0.55; cursor: default; }
  .chip svg { flex: none; }
  .chip .cv { opacity: 0.6; }
  .fold { flex: 0 0 auto; }
  .pane.short .starters, .pane.short .empty .keys { display: none; }
  .pane.short .empty h2 { font-size: 17px; }
  .fold-n { max-width: 16ch; }
  .send {
    width: 32px;
    height: 32px;
    flex: none;
    margin-left: 4px;
    border: 0;
    border-radius: 50%;
    background: var(--accent-fill);
    color: #17181c;
    display: grid;
    place-items: center;
    cursor: pointer;
    transition: opacity 0.15s;
  }
  .send:disabled { opacity: 0.35; cursor: default; }
  .send.stop { background: var(--text); color: var(--surface); }
  .pane[data-w='s'] .fold-n { max-width: 10ch; }
  .pane.busy[data-w='s'] .fold-n { max-width: 6ch; }
  .pane[data-w='xs'] .fold-n { max-width: 7ch; }
  .pane[data-w='s'] .pz-l, .pane[data-w='xs'] .pz-l { display: none; }
  @media (prefers-reduced-motion: reduce) { .pane, .inputbox, .chip, .send { transition: none; } }
  .linklike { background: none; border: 0; color: var(--accent); text-decoration: underline; cursor: pointer; padding: 0 4px; font: inherit; }
  .banner.limit { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .usage { width: 100%; max-width: calc(64rem + 24px); margin: 0 auto; padding: 5px 16px 8px; min-height: 30px; font-size: 11.5px; color: var(--muted); font-variant-numeric: tabular-nums; display: flex; flex-wrap: wrap; align-items: center; gap: 0 4px; }
  .limmeter { margin-left: auto; display: inline-flex; gap: 10px; background: none; border: 0; padding: 0; color: var(--muted); font: inherit; font-size: 11px; cursor: pointer; }
  .limmeter:hover { color: var(--text); }
  .lm { display: inline-flex; align-items: center; gap: 5px; white-space: nowrap; }
  .rmodel { font-family: var(--mono); font-size: 11px; }
  .pane[data-w='xs'] .rmodel { display: none; }
  .mini { --c: var(--fill); width: 34px; height: 4px; border-radius: 99px; background: color-mix(in oklab, var(--c) 22%, var(--surface)); overflow: hidden; display: inline-block; }
  .mini.warn { --c: var(--status-warning); }
  .mini.critical { --c: var(--status-critical); }
  .mini > span { display: block; height: 100%; border-radius: 3px; background: var(--c); }
  .banner.critical { background: var(--danger-bg); }
  .muted { color: var(--muted); }
  .md :global(pre) { background: var(--surface-2); border: 1px solid var(--border); border-radius: 8px; padding: 10px; overflow-x: auto; }
  .md :global(code) { font-family: var(--mono); font-size: 0.9em; }
  .md :global(:not(pre) > code) { background: var(--surface-2); padding: 1px 4px; border-radius: 4px; }
  .md :global(p) { margin: 0 0 0.6em; }
  .md :global(p:last-child) { margin-bottom: 0; }
  .md :global(a) { color: var(--accent); cursor: default; }
  .md :global(table) { border-collapse: collapse; display: block; overflow-x: auto; }
  .md :global(th), .md :global(td) { border: 1px solid var(--border); padding: 4px 8px; }
</style>
