import { customSkills, type CustomSkill } from './customSkills.svelte';
import { MODES, type Mode } from './types';

/**
 * Skills in the message box (the Skills menu, and "/" typed at the start of the
 * message). Built-in ones are Wren modes; the user's own are 'c:<id>'. Any mix
 * can be on at once.
 */
export type SkillGroup = 'Work' | 'Code' | 'Learn' | 'Research' | 'Build' | 'Your skills';

export interface Skill {
  /** A Mode, or 'c:<id>' for the user's own skill. */
  id: string;
  group: SkillGroup;
  name: string;
  desc: string;
  /** What to type after "/". */
  cmd: string;
  custom?: CustomSkill;
}

export const SKILLS: Skill[] = [
  { id: 'ask', group: 'Work', name: 'Ask me first', cmd: 'ask', desc: 'Asks you at least 5 questions in clickable forms before it starts' },
  { id: 'plan', group: 'Work', name: 'Plan first', cmd: 'plan', desc: 'Writes a step-by-step plan and waits for your OK before changing code' },
  { id: 'review', group: 'Code', name: 'Code review', cmd: 'review', desc: 'Reviews your changes for bugs, security and clean-ups; edits nothing unless asked' },
  { id: 'tests', group: 'Code', name: 'Write tests', cmd: 'tests', desc: 'Small, focused tests; runs only those and updates the test map' },
  { id: 'explain', group: 'Learn', name: 'Explain code', cmd: 'explain', desc: 'Walks through code in plain words with a map of the parts; no edits' },
  { id: 'study', group: 'Learn', name: 'Study', cmd: 'study', desc: 'A patient tutor: explains step by step and checks you understood' },
  { id: 'research', group: 'Research', name: 'Deep research', cmd: 'research', desc: 'Searches the web widely, then saves a cited report in research/' },
  { id: 'journal', group: 'Research', name: 'Journal', cmd: 'journal', desc: 'From idea to published paper: related work, novelty check, small experiments, drafts and reviews, in journal/' },
  { id: 'design', group: 'Build', name: 'Design', cmd: 'design', desc: 'A polished UI or web page in designs/, live in the browser panel' },
  { id: 'visualize', group: 'Build', name: 'Visualize', cmd: 'visualize', desc: 'An animated explainer page in visuals/, opened in the browser panel' },
  { id: 'illustrate', group: 'Build', name: 'Illustrate', cmd: 'illustrate', desc: 'Graphical abstracts, figures, posters, illustrations and icons in images/, exported as PNG, TIFF, PDF, SVG' },
];

const slug = (name: string) => name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'skill';

/** Built-in skills, then the user's own. */
export function allSkills(): Skill[] {
  const taken = new Set(SKILLS.map((s) => s.cmd));
  const mine = customSkills.list.map((c): Skill => {
    let cmd = slug(c.name);
    while (taken.has(cmd)) cmd += '-';
    taken.add(cmd);
    return { id: `c:${c.id}`, group: 'Your skills', name: c.name, desc: c.desc || 'Your own skill', cmd, custom: c };
  });
  return [...SKILLS, ...mine];
}

export const skillById = (id: string | null | undefined) => allSkills().find((s) => s.id === id);

export const isMode = (id: string): id is Mode => id in MODES;

/** Skills whose name or command matches what was typed (descriptions too in the menu's search). */
export function matchSkills(q: string, descriptions = false): Skill[] {
  const t = q.trim().toLowerCase();
  const all = allSkills();
  if (!t) return all;
  return all.filter((s) => s.cmd.includes(t) || s.name.toLowerCase().includes(t) || (descriptions && s.desc.toLowerCase().includes(t)));
}

/** "/des" at the very start of the message box (nothing else typed): the part after the slash. */
export function slashQuery(text: string): string | null {
  const m = /^\/([a-z0-9-]*)$/i.exec(text);
  return m ? m[1] : null;
}

/** Ids that still exist (a deleted custom skill drops out). */
export function liveSkills(ids: string[] | undefined): string[] {
  const all = new Set(allSkills().map((s) => s.id));
  return (ids ?? []).filter((id, i, a) => all.has(id) && a.indexOf(id) === i);
}

/** What the backend gets (src-tauri providers.rs `Skills`). */
export function skillsPayload(ids: string[] | undefined, leanMemory: boolean) {
  const live = liveSkills(ids);
  return {
    modes: live.filter(isMode),
    custom: live
      .map((id) => customSkills.list.find((c) => `c:${c.id}` === id))
      .filter((c): c is CustomSkill => !!c)
      .map((c) => ({ name: c.name, prompt: c.prompt })),
    leanMemory,
  };
}

/** "Design", "Design + Ask me first", "Design +2" (short) */
export function skillsLabel(ids: string[], short = false): string {
  const names = liveSkills(ids).map((id) => skillById(id)?.name ?? id);
  if (names.length <= 1 || !short) return names.join(' + ');
  return `${names[0]} +${names.length - 1}`;
}
