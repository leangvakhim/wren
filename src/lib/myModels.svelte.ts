import { modelLists, modelsKey } from './models.svelte';
import { compose, parseModelId, resolveModel, type MyModel } from './myModels';
import type { ModelInfo, Provider } from './types';

/**
 * Models you added by their id, their order in the menu, and what new chats
 * start with. Saved on this computer only; the rules are in myModels.ts.
 */
interface Store {
  added: Record<Provider, MyModel[]>;
  /** Your order of the menu (empty = the CLI's own order). */
  order: Record<Provider, string[]>;
  /** What a new chat starts with (unset = what the pane used last). */
  start: Partial<Record<Provider, { model: string; effort: string }>>;
  /** Ids you removed: chats that used them go back to the CLI's own model. */
  gone: string[];
}

const KEY = 'wren.mymodels.v1';
const none = <T>(): Record<Provider, T[]> => ({ claude: [], codex: [], antigravity: [] });

function load(): Store {
  try {
    const s = JSON.parse(localStorage.getItem(KEY) ?? 'null');
    if (s && typeof s === 'object') return { added: { ...none<MyModel>(), ...s.added }, order: { ...none<string>(), ...s.order }, start: s.start ?? {}, gone: s.gone ?? [] };
  } catch {}
  return { added: none(), order: none(), start: {}, gone: [] };
}

export const myModels = $state<Store>(load());

function save() {
  try {
    localStorage.setItem(KEY, JSON.stringify($state.snapshot(myModels)));
  } catch {}
}

/** The models of an AI as every menu shows them: the CLI's list with yours (undefined while loading). */
export function modelsFor(provider: Provider, accountId: string): ModelInfo[] | undefined {
  const list = modelLists[modelsKey(provider, accountId)];
  return list && compose(provider, list, myModels.added[provider], myModels.order[provider]);
}

/** The model a chat really uses: its own, or the one that took its place. */
export function currentModel(provider: Provider, accountId: string, id: string): string {
  const list = modelLists[modelsKey(provider, accountId)];
  return list ? resolveModel(provider, list, myModels.added[provider], myModels.gone, id) : id;
}

/** What a new chat starts with, or null (keep what the pane used last). */
export function startWith(provider: Provider, accountId: string): { model: string; effort: string } | null {
  const s = myModels.start[provider];
  if (!s) return null;
  const model = currentModel(provider, accountId, s.model);
  const list = modelsFor(provider, accountId);
  const m = list?.find((x) => (model ? x.id === model : x.is_default));
  return { model, effort: !list || m?.efforts.includes(s.effort) ? s.effort : '' };
}

export function setStart(provider: Provider, s: { model: string; effort: string } | null) {
  if (s) myModels.start[provider] = s;
  else delete myModels.start[provider];
  save();
}

export function addModel(provider: Provider, m: MyModel) {
  myModels.gone = myModels.gone.filter((id) => id !== m.id);
  myModels.added[provider] = [...myModels.added[provider].filter((x) => x.id !== m.id), m];
  const order = myModels.order[provider];
  const at = m.replaces ? order.indexOf(m.replaces.id) : -1;
  if (at >= 0) myModels.order[provider] = [...order.slice(0, at), m.id, ...order.slice(at)];
  save();
}

export function editModel(provider: Provider, id: string, patch: Pick<MyModel, 'label' | 'efforts'>) {
  const m = myModels.added[provider].find((x) => x.id === id);
  if (m) Object.assign(m, patch);
  save();
}

/** The version it replaced comes back. */
export function removeModel(provider: Provider, id: string) {
  myModels.added[provider] = myModels.added[provider].filter((x) => x.id !== id);
  myModels.order[provider] = myModels.order[provider].filter((x) => x !== id);
  if (!myModels.gone.includes(id)) myModels.gone = [...myModels.gone, id].slice(-100);
  save();
}

/** Move a model in the menu; `shown` = the ids as they are shown now. */
export function moveModel(provider: Provider, shown: string[], id: string, by: 1 | -1) {
  const other = shown[shown.indexOf(id) + by];
  if (!other) return;
  // Ids that aren't shown now (replaced versions) keep their place next to the one before them.
  const order = [...myModels.order[provider]];
  shown.forEach((x, i) => {
    if (!order.includes(x)) order.splice(i ? order.indexOf(shown[i - 1]) + 1 : 0, 0, x);
  });
  const [a, b] = [order.indexOf(id), order.indexOf(other)];
  [order[a], order[b]] = [order[b], order[a]];
  myModels.order[provider] = order;
  save();
}

export { parseModelId };
