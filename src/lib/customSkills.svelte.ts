/** Skills the user wrote (Skills menu → New skill), saved on this computer only. */
export interface CustomSkill {
  id: string;
  name: string;
  /** One line shown in the menu. */
  desc: string;
  /** The instructions the AI gets while the skill is on. */
  prompt: string;
}

const KEY = 'wren.skills.v1';
export const NAME_MAX = 40;
export const PROMPT_MAX = 8000;

function load(): CustomSkill[] {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    if (Array.isArray(v)) return v.filter((s) => s && typeof s.id === 'string' && typeof s.name === 'string' && typeof s.prompt === 'string');
  } catch {}
  return [];
}

export const customSkills = $state<{ list: CustomSkill[] }>({ list: load() });

function save() {
  try {
    localStorage.setItem(KEY, JSON.stringify($state.snapshot(customSkills.list)));
  } catch {}
}

/** Adds or updates a skill; returns its id. */
export function saveCustomSkill(s: Omit<CustomSkill, 'id'> & { id?: string }): string {
  const clean: CustomSkill = {
    id: s.id || Math.random().toString(36).slice(2, 10),
    name: s.name.trim().slice(0, NAME_MAX),
    desc: s.desc.trim().slice(0, 120),
    prompt: s.prompt.trim().slice(0, PROMPT_MAX),
  };
  const i = customSkills.list.findIndex((x) => x.id === clean.id);
  if (i >= 0) customSkills.list[i] = clean;
  else customSkills.list.push(clean);
  save();
  return clean.id;
}

export function deleteCustomSkill(id: string) {
  customSkills.list = customSkills.list.filter((x) => x.id !== id);
  save();
}
