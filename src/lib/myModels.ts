import type { ModelInfo, Provider } from './types';

/**
 * The rules for models you add yourself (no state here, see myModels.svelte.ts):
 * a model you add takes the place of the older versions of its family. When the
 * CLI's own list catches up (or gets a newer version), the CLI's entry wins.
 */
export interface MyModel {
  id: string;
  label: string;
  efforts: string[];
  description: string | null;
  /** The version it took the place of when it was added (null = shown next to the others). */
  replaces: { id: string; label: string } | null;
}

export interface ParsedId {
  /** Same family = the same model in another version. */
  family: string;
  version: [number, number];
  label: string;
}

const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
const EFFORT_AT_END = /-(low|medium|high|xhigh|max|minimal|thinking)$/;

/** "pro-high" -> "Pro (High)" */
function words(s: string): string {
  const end = EFFORT_AT_END.exec(`-${s}`)?.[1];
  const rest = (end ? s.slice(0, -end.length) : s).split('-').filter(Boolean).map(cap).join(' ');
  return [rest, end && `(${cap(end)})`].filter(Boolean).join(' ');
}

/** "claude-opus-5-6" -> family claude-opus, version 5.6, "Opus 5.6". Null when the id has no known pattern. */
export function parseModelId(provider: Provider, id: string): ParsedId | null {
  let m = /^claude-([a-z]+)-(\d+)(?:-(\d{1,2}))?(?:-\d{8})?(?:-([a-z][a-z-]*)|(\[[a-z0-9]+\]))?$/.exec(id);
  if (m) {
    const more = m[4] ? ` ${words(m[4])}` : m[5] ? ` (${m[5].slice(1, -1).toUpperCase()})` : '';
    const name = `${cap(m[1])} ${m[2]}${m[3] ? `.${m[3]}` : ''}${more}`;
    return { family: `claude-${m[1]}${m[4] ?? ''}${m[5] ?? ''}`, version: [+m[2], +(m[3] ?? 0)], label: provider === 'claude' ? name : `Claude ${name}` };
  }
  m = /^(gpt|gemini)-(\d+)(?:\.(\d+))?(?:-([a-z][a-z0-9-]*))?$/.exec(id);
  if (!m) return null;
  const v = `${m[2]}${m[3] ? `.${m[3]}` : ''}`;
  const label = m[1] === 'gpt' ? ['GPT', v, ...(m[4] ?? '').split('-').filter(Boolean).map(cap)].join('-') : `Gemini ${v}${m[4] ? ` ${words(m[4])}` : ''}`;
  return { family: `${m[1]}-${m[4] ?? ''}`, version: [+m[2], +(m[3] ?? 0)], label };
}

export const newerThan = (a: ParsedId, b: ParsedId) => (a.version[0] - b.version[0] || a.version[1] - b.version[1]) > 0;
const parsed = (p: Provider, m: { id: string; resolved?: string | null }) => parseModelId(p, m.resolved ?? m.id);

/** `m` gives way to a model you added that is newer and took its family's place. */
const replacedBy = (p: Provider, m: { id: string; resolved?: string | null }, added: MyModel[]) => {
  const v = parsed(p, m);
  return v
    ? added.find((a) => {
        const q = a.replaces && a.id !== m.id && parseModelId(p, a.id);
        return q && q.family === v.family && newerThan(q, v);
      })
    : undefined;
};

/** One of the CLI's own models already is this one, or a newer version of what it replaced. */
const caughtUp = (p: Provider, a: MyModel, list: ModelInfo[]) => {
  const v = parseModelId(p, a.id);
  return list.some((m) => {
    if (m.id === a.id || m.resolved === a.id) return true;
    const q = a.replaces && v && parsed(p, m);
    return q && q.family === v!.family && newerThan(q, v!);
  });
};

/** The CLI's list with your models in it. */
export function compose(p: Provider, list: ModelInfo[], added: MyModel[], order: string[]): ModelInfo[] {
  const mine = added.filter((a) => !caughtUp(p, a, list) && !replacedBy(p, a, added));
  const info = (a: MyModel, isDefault: boolean): ModelInfo => ({
    id: a.id,
    label: a.label,
    efforts: a.efforts,
    default_effort: null,
    description: a.description,
    resolved: null,
    is_default: isDefault,
    mine: true,
    replaces: a.replaces?.label ?? null,
  });
  const out: ModelInfo[] = [];
  const placed = new Set<string>();
  for (const m of list) {
    let by = replacedBy(p, m, mine);
    if (!by) {
      out.push(m);
      continue;
    }
    if (!placed.has(by.id)) out.push(info(by, false));
    placed.add(by.id);
    if (m.is_default) out.find((x) => x.id === by!.id)!.is_default = true;
  }
  for (const a of mine) if (!placed.has(a.id)) out.push(info(a, false));
  if (!order.length) return out;
  const rank = (m: ModelInfo) => {
    const i = order.indexOf(m.id);
    return i < 0 ? order.length : i;
  };
  return out.sort((a, b) => rank(a) - rank(b));
}

/** The id to send for a chat that was set to `id` ('' = the CLI's default). */
export function resolveModel(p: Provider, list: ModelInfo[], added: MyModel[], gone: string[], id: string): string {
  const shown = compose(p, list, added, []);
  if (!id) {
    // The CLI's default is a version you replaced: send yours.
    const d = shown.find((m) => m.is_default);
    return d?.mine ? d.id : '';
  }
  if (shown.some((m) => m.id === id || m.resolved === id)) return id;
  const own = list.find((m) => m.id === id) ?? { id };
  const by = replacedBy(p, own, added);
  const known = gone.includes(id) || added.some((a) => a.id === id);
  if (!by && !known) return id; // typed before Wren kept models: leave it
  const family = parsed(p, own)?.family;
  return shown.find((m) => family && parsed(p, m)?.family === family)?.id ?? '';
}
