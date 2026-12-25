// @ts-nocheck -- plain Node test, run with: node --experimental-strip-types --no-warnings src/lib/myModels.test.ts
import assert from 'node:assert/strict';
import { compose, parseModelId, resolveModel, type MyModel } from './myModels.ts';
import type { ModelInfo } from './types.ts';

const m = (id: string, resolved: string | null, is_default = false): ModelInfo => ({ id, label: id, efforts: ['low', 'high'], default_effort: null, description: null, resolved, is_default });
const mine = (id: string, replaces: string | null): MyModel => ({ id, label: id, efforts: ['low'], description: null, replaces: replaces ? { id: replaces, label: replaces } : null });
const CLAUDE = [m('fable', 'claude-fable-5-2'), m('opus', 'claude-opus-5-5', true), m('sonnet', 'claude-sonnet-5-5'), m('haiku', 'claude-haiku-5-5')];
const ids = (l: ModelInfo[]) => l.map((x) => x.id).join(' ');

// names
assert.equal(parseModelId('claude', 'claude-opus-5-6')?.label, 'Opus 5.6');
assert.equal(parseModelId('claude', 'claude-opus-6')?.label, 'Opus 6');
assert.equal(parseModelId('claude', 'claude-sonnet-5-6-20261224')?.label, 'Sonnet 5.6');
assert.equal(parseModelId('antigravity', 'claude-opus-5-5-thinking')?.label, 'Claude Opus 5.5 (Thinking)');
assert.equal(parseModelId('codex', 'gpt-6.3-sol')?.label, 'GPT-6.3-Sol');
assert.equal(parseModelId('codex', 'gpt-5.5')?.label, 'GPT-5.5');
assert.equal(parseModelId('antigravity', 'gemini-3.1-pro-high')?.label, 'Gemini 3.1 Pro (High)');
assert.equal(parseModelId('claude', 'my-proxy/model'), null);
assert.notEqual(parseModelId('claude', 'claude-opus-5-5[1m]')?.family, parseModelId('claude', 'claude-opus-5-5')?.family);

// a newer version takes the place of the older one, at the same spot
const opus = mine('claude-opus-5-6', 'opus');
const both = [opus, mine('claude-sonnet-5-6', 'sonnet')];
assert.equal(ids(compose('claude', CLAUDE, both, [])), 'fable claude-opus-5-6 claude-sonnet-5-6 haiku');
assert.equal(compose('claude', CLAUDE, both, []).find((x) => x.is_default)?.id, 'claude-opus-5-6');
assert.equal(CLAUDE[1].is_default, true, 'the CLI list itself is not changed');
// chats move along: alias, exact id and the CLI's default
for (const id of ['opus', 'claude-opus-5-5', 'claude-opus-5-6', '']) assert.equal(resolveModel('claude', CLAUDE, both, [], id), 'claude-opus-5-6', id);
assert.equal(resolveModel('claude', CLAUDE, both, [], 'haiku'), 'haiku');
assert.equal(resolveModel('claude', CLAUDE, [], [], ''), '');
assert.equal(resolveModel('claude', CLAUDE, [], [], 'claude-opus-5-5'), 'claude-opus-5-5');
assert.equal(resolveModel('claude', CLAUDE, [], [], 'my-model'), 'my-model');

// an even newer one replaces yours too; removing it brings yours back
const three = [opus, mine('claude-opus-5-7', 'claude-opus-5-6')];
assert.equal(ids(compose('claude', CLAUDE, three, [])), 'fable claude-opus-5-7 sonnet haiku');
assert.equal(resolveModel('claude', CLAUDE, three, [], 'claude-opus-5-6'), 'claude-opus-5-7');
assert.equal(resolveModel('claude', CLAUDE, [opus], ['claude-opus-5-7'], 'claude-opus-5-7'), 'claude-opus-5-6');
// removed: back to the CLI's own
assert.equal(resolveModel('claude', CLAUDE, [], ['claude-opus-5-6'], 'claude-opus-5-6'), 'opus');
assert.equal(resolveModel('claude', CLAUDE, [], ['my-model'], 'my-model'), '');

// an older one is only added next to it
assert.equal(ids(compose('claude', CLAUDE, [mine('claude-opus-5-4', null)], [])), 'fable opus sonnet haiku claude-opus-5-4');

// Claude Code catches up: its own entry is used, chats follow
const later = [m('opus', 'claude-opus-5-6', true), ...CLAUDE.slice(2)];
assert.equal(ids(compose('claude', later, [opus], [])), 'opus sonnet haiku');
assert.equal(resolveModel('claude', later, [opus], [], 'claude-opus-5-6'), 'claude-opus-5-6');
const newer = [m('opus', 'claude-opus-5-7', true), ...CLAUDE.slice(2)];
assert.equal(ids(compose('claude', newer, [opus], [])), 'opus sonnet haiku');
assert.equal(resolveModel('claude', newer, [opus], [], 'claude-opus-5-6'), 'opus');

// your order
assert.equal(ids(compose('claude', CLAUDE, both, ['haiku', 'claude-opus-5-6', 'opus'])), 'haiku claude-opus-5-6 fable claude-sonnet-5-6');
console.log('myModels: ok');
