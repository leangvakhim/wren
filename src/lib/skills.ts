import type { Mode } from './types';

/**
 * Skills in the message box (the Skills menu, and "/" typed at the start of the
 * message). Each one is a Wren mode; new ones go in a group so the list stays tidy.
 */
export interface Skill {
  id: Mode;
  group: 'Learn' | 'Research' | 'Build';
  name: string;
  desc: string;
}

export const SKILLS: Skill[] = [
  { id: 'study', group: 'Learn', name: 'Study', desc: 'A patient tutor: explains step by step and checks you understood' },
  { id: 'research', group: 'Research', name: 'Deep research', desc: 'Searches the web widely, then saves a cited report in research/' },
  { id: 'design', group: 'Build', name: 'Design', desc: 'A polished UI or web page in designs/, live in the browser panel' },
  { id: 'visualize', group: 'Build', name: 'Visualize', desc: 'An animated explainer page in visuals/, opened in the browser panel' },
  { id: 'illustrate', group: 'Build', name: 'Illustrate', desc: 'Graphical abstracts, figures, posters, illustrations and icons in images/, exported as PNG, TIFF, PDF, SVG' },
];

export const skillById = (id: Mode | null | undefined) => SKILLS.find((s) => s.id === id);

/** Skills whose name or command matches what was typed (descriptions too in the menu's search). */
export function matchSkills(q: string, descriptions = false): Skill[] {
  const t = q.trim().toLowerCase();
  if (!t) return SKILLS;
  return SKILLS.filter((s) => s.id.includes(t) || s.name.toLowerCase().includes(t) || (descriptions && s.desc.toLowerCase().includes(t)));
}

/** "/des" at the very start of the message box (nothing else typed): the part after the slash. */
export function slashQuery(text: string): string | null {
  const m = /^\/([a-z]*)$/i.exec(text);
  return m ? m[1] : null;
}
