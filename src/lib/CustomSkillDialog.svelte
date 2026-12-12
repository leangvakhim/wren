<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { outsideClose } from './outsideClose';
  import { NAME_MAX, PROMPT_MAX, deleteCustomSkill, saveCustomSkill, type CustomSkill } from './customSkills.svelte';

  /** Write or edit one of your own skills (Skills menu → New skill / ✎). */
  let {
    skill = null,
    onclose,
  }: {
    /** null = a new skill. */
    skill?: CustomSkill | null;
    /** `saved` = the new skill's id ('' when deleted or cancelled). */
    onclose: (saved: string) => void;
  } = $props();

  let dlg = $state<HTMLDialogElement>();
  // The dialog is made fresh for each skill, so the starting values are enough.
  let name = $state(untrack(() => skill?.name ?? ''));
  let desc = $state(untrack(() => skill?.desc ?? ''));
  let prompt = $state(untrack(() => skill?.prompt ?? ''));
  let confirmDelete = $state(false);
  let result = '';
  const ok = $derived(name.trim().length > 0 && prompt.trim().length > 0);

  $effect(() => {
    if (dlg && !dlg.open) {
      dlg.showModal();
      tick().then(() => dlg?.querySelector<HTMLInputElement>('input')?.focus());
    }
  });

  function save(e: SubmitEvent) {
    e.preventDefault();
    if (!ok) return;
    result = saveCustomSkill({ id: skill?.id, name, desc, prompt });
    dlg?.close();
  }

  function remove() {
    if (!skill) return;
    if (!confirmDelete) {
      confirmDelete = true;
      return;
    }
    deleteCustomSkill(skill.id);
    dlg?.close();
  }
</script>

<dialog bind:this={dlg} use:outsideClose onclose={() => onclose(result)} aria-labelledby="cs-title">
  <form onsubmit={save}>
    <h2 id="cs-title">{skill ? 'Edit skill' : 'New skill'}</h2>
    <p class="lead">Your own instructions, turned on from the Skills menu or with <span class="pm-kbd">/</span>. They can be combined with any other skill and work with every AI.</p>
    <label>
      <span>Name</span>
      <input bind:value={name} maxlength={NAME_MAX} placeholder="e.g. Short answers" autocomplete="off" required />
    </label>
    <label>
      <span>One-line description <small>(optional)</small></span>
      <input bind:value={desc} maxlength={120} placeholder="Shown in the Skills menu" autocomplete="off" />
    </label>
    <label>
      <span>Instructions for the AI</span>
      <textarea
        bind:value={prompt}
        maxlength={PROMPT_MAX}
        rows="8"
        placeholder="e.g. Answer in at most five lines. Use British spelling. Before changing a file, say which files you will touch."
        required
      ></textarea>
      <small class="count">{prompt.length} / {PROMPT_MAX}</small>
    </label>
    <div class="row">
      {#if skill}
        <button type="button" class="w-btn" class:danger={confirmDelete} class:dangerline={!confirmDelete} onclick={remove}>{confirmDelete ? 'Delete for good' : 'Delete'}</button>
      {/if}
      <span class="sp"></span>
      <button type="button" class="w-btn" onclick={() => dlg?.close()}>Cancel</button>
      <button type="submit" class="w-btn primary" disabled={!ok}>{skill ? 'Save' : 'Add skill'}</button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(500px, calc(100vw - 40px));
    max-height: calc(100vh - 60px);
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface);
    color: var(--text);
    box-shadow: 0 20px 60px rgb(0 0 0 / 0.3);
  }
  dialog::backdrop { background: rgb(0 0 0 / 0.45); }
  form { display: grid; gap: 12px; padding: 20px 22px; }
  h2 { margin: 0; font-size: 17px; font-weight: 650; }
  .lead { margin: -4px 0 2px; color: var(--muted); font-size: 12.5px; line-height: 1.5; }
  label { display: grid; gap: 5px; font-size: 12.5px; font-weight: 600; }
  label small { font-weight: 400; color: var(--muted); }
  input, textarea {
    font: inherit; font-size: 13px; font-weight: 400; color: var(--text); background: var(--surface);
    border: 1px solid var(--border); border-radius: 8px; padding: 7px 10px;
  }
  textarea { resize: vertical; min-height: 120px; line-height: 1.45; }
  .count { justify-self: end; font-size: 11px; }
  .row { display: flex; gap: 8px; align-items: center; margin-top: 4px; }
  .sp { flex: 1; }
</style>
