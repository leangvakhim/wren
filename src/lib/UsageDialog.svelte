<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import Logo from './Logo.svelte';
  import TabWindow, { type WinTab } from './TabWindow.svelte';
  import { ICON } from './winIcons';
  import { accounts, findAccount } from './accounts.svelte';
  import LimitBars from './LimitBars.svelte';
  import { levelOf, planLimits, refreshLimits, sourceText, usedNow, type Level } from './planLimits.svelte';
  import { PROVIDERS, type Provider, type UsageRecord } from './types';

  let {
    open = $bindable(false),
    onopenaccounts,
    onopenagyusage,
  }: { open: boolean; onopenaccounts?: () => void; onopenagyusage?: () => void } = $props();

  let tab = $state('overview');
  /** Breakdown: which grouping is shown. */
  let by = $state(0);

  type Rec = UsageRecord & { conversation: string; title: string; cwd: string };

  let records = $state<Rec[]>([]);
  let loading = $state(false);
  let range = $state<7 | 30 | 90 | 0>(30);
  let metric = $state<'cost' | 'tokens'>('cost');
  let showTable = $state(false);
  let hover = $state<number | null>(null);

  function onOpen() {
    now = Date.now();
    load();
    refreshAll(120_000);
  }

  async function load() {
    loading = true;
    try {
      records = await invoke<Rec[]>('usage_records');
    } catch {
      records = [];
    }
    loading = false;
  }

  const AIS: Provider[] = ['claude', 'codex', 'antigravity'];
  let now = $state(Date.now());

  // ---- plan limits (from each AI's own CLI) ----
  /** Accounts that can have plan limits (Antigravity can't be read; see the note). */
  const limitAccounts = $derived(
    accounts.list.filter((a) => a.provider !== 'antigravity' && (a.status === 'signed_in' || (a.is_default && a.status === 'unknown'))),
  );
  function refreshAll(minAge = 0) {
    for (const a of limitAccounts) refreshLimits(a.id, a.provider, minAge);
  }
  const anyBusy = $derived(limitAccounts.some((a) => planLimits.busy[a.id]));

  // ---- daily usage per account (last 7 days) ----
  const last7 = $derived.by(() => {
    const out: { key: string; date: Date }[] = [];
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    for (let i = 6; i >= 0; i--) {
      const d = new Date(today);
      d.setDate(d.getDate() - i);
      out.push({ key: dayKey(d.getTime()), date: d });
    }
    return out;
  });
  const dailyRows = $derived.by(() => {
    const keys = new Set(last7.map((d) => d.key));
    const map = new Map<string, Record<string, number>>();
    for (const r of records) {
      const k = dayKey(r.t);
      if (!keys.has(k)) continue;
      const row = map.get(r.accountId) ?? {};
      row[k] = (row[k] ?? 0) + r.input + r.cached + r.output;
      map.set(r.accountId, row);
    }
    // Codex accounts that OpenAI reported daily numbers for also get a row.
    for (const a of accounts.list) {
      if (planLimits.byAccount[a.id]?.daily?.length && !map.has(a.id)) map.set(a.id, {});
    }
    return [...map.entries()].map(([id, by]) => {
      const a = findAccount(id);
      const server: Record<string, number> = {};
      for (const d of planLimits.byAccount[id]?.daily ?? []) server[d.date] = d.tokens;
      const hasServer = Object.keys(server).length > 0;
      return {
        id,
        provider: a?.provider,
        label: a ? `${PROVIDERS[a.provider].label} · ${a.name}` : id,
        by,
        total: last7.reduce((s, d) => s + (by[d.key] ?? 0), 0),
        server: hasServer ? server : null,
        serverTotal: last7.reduce((s, d) => s + (server[d.key] ?? 0), 0),
      };
    });
  });
  const dayKey = (t: number) => {
    const d = new Date(t);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  };

  const inRange = $derived.by(() => {
    if (!range) return records;
    const start = new Date();
    start.setHours(0, 0, 0, 0);
    start.setDate(start.getDate() - (range - 1));
    return records.filter((r) => r.t >= start.getTime());
  });

  const value = (r: Rec) => (metric === 'cost' ? (r.cost ?? 0) : r.input + r.cached + r.output);

  const kpi = $derived.by(() => {
    let cost = 0,
      input = 0,
      cached = 0,
      output = 0,
      unpriced = 0;
    const convs = new Set<string>();
    for (const r of inRange) {
      if (r.cost == null) unpriced++;
      else cost += r.cost;
      input += r.input;
      cached += r.cached;
      output += r.output;
      convs.add(r.conversation);
    }
    return { cost, input, cached, output, unpriced, turns: inRange.length, convs: convs.size };
  });

  /** One column per day, stacked by AI. */
  const days = $derived.by(() => {
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    let n: number = range;
    if (!n) {
      const first = inRange.reduce((m, r) => Math.min(m, r.t), Date.now());
      n = Math.min(365, Math.max(1, Math.ceil((today.getTime() - first) / 86_400_000) + 1));
    }
    const list: { key: string; date: Date; by: Record<Provider, number>; total: number }[] = [];
    for (let i = n - 1; i >= 0; i--) {
      const d = new Date(today);
      d.setDate(d.getDate() - i);
      list.push({ key: dayKey(d.getTime()), date: d, by: { claude: 0, codex: 0, antigravity: 0 }, total: 0 });
    }
    const idx = new Map(list.map((d, i) => [d.key, i]));
    for (const r of inRange) {
      const i = idx.get(dayKey(r.t));
      if (i === undefined) continue;
      const v = value(r);
      list[i].by[r.provider] = (list[i].by[r.provider] ?? 0) + v;
      list[i].total += v;
    }
    return list;
  });

  // ---- chart geometry ----
  const W = 680,
    H = 200,
    PAD_L = 52,
    PAD_B = 22,
    PAD_T = 8;
  const max = $derived(niceMax(Math.max(0, ...days.map((d) => d.total))));
  const plotW = W - PAD_L - 8;
  const plotH = H - PAD_B - PAD_T;
  const slot = $derived(plotW / Math.max(1, days.length));
  const barW = $derived(Math.max(2, Math.min(28, slot * 0.7)));
  const y = (v: number) => PAD_T + plotH - (max ? (v / max) * plotH : 0);

  function niceMax(v: number) {
    if (v <= 0) return metric === 'cost' ? 1 : 1000;
    const p = Math.pow(10, Math.floor(Math.log10(v)));
    for (const m of [1, 2, 2.5, 5, 10]) if (m * p >= v) return m * p;
    return 10 * p;
  }

  const fmtTok = (n: number) =>
    n >= 1e9 ? (n / 1e9).toFixed(1) + 'B' : n >= 1e6 ? (n / 1e6).toFixed(1) + 'M' : n >= 1e3 ? (n / 1e3).toFixed(1) + 'k' : String(Math.round(n));
  const fmtUsd = (n: number) => (n > 0 && n < 0.01 ? '<$0.01' : '$' + n.toFixed(2));
  const fmt = (v: number) => (metric === 'cost' ? fmtUsd(v) : fmtTok(v));
  const fmtDay = (d: Date) => d.toLocaleDateString([], { month: 'short', day: 'numeric' });

  /** Stacked segments for one day: bottom to top, with a 2px gap between segments. */
  function segments(d: (typeof days)[number]) {
    let base = 0;
    const out: { p: Provider; y: number; h: number; top: boolean }[] = [];
    const present = AIS.filter((p) => d.by[p] > 0);
    present.forEach((p, i) => {
      const y0 = y(base);
      const y1 = y(base + d.by[p]);
      base += d.by[p];
      const gap = i > 0 ? 2 : 0;
      out.push({ p, y: y1, h: Math.max(1, y0 - y1 - gap), top: i === present.length - 1 });
    });
    return out;
  }

  /** Breakdown rows: name, cost, tokens, share of the chosen metric. */
  function breakdown(keyOf: (r: Rec) => string, labelOf: (k: string) => string) {
    const map = new Map<string, { cost: number; tokens: number; v: number }>();
    for (const r of inRange) {
      const k = keyOf(r);
      const e = map.get(k) ?? { cost: 0, tokens: 0, v: 0 };
      e.cost += r.cost ?? 0;
      e.tokens += r.input + r.cached + r.output;
      e.v += value(r);
      map.set(k, e);
    }
    const total = [...map.values()].reduce((s, e) => s + e.v, 0) || 1;
    return [...map.entries()]
      .map(([k, e]) => ({ key: k, label: labelOf(k), ...e, share: e.v / total }))
      .sort((a, b) => b.v - a.v)
      .slice(0, 8);
  }

  const byAI = $derived(breakdown((r) => r.provider, (k) => PROVIDERS[k as Provider]?.label ?? k));
  const byAccount = $derived(
    breakdown(
      (r) => r.accountId,
      (k) => {
        const a = findAccount(k);
        return a ? `${PROVIDERS[a.provider].label} · ${a.name}` : k;
      },
    ),
  );
  const byModel = $derived(breakdown((r) => r.model || '(default)', (k) => k));
  const byFolder = $derived(breakdown((r) => r.cwd || '(no folder)', (k) => k.split(/[\\/]/).filter(Boolean).pop() || k));
  const ticks = $derived([0, 0.25, 0.5, 0.75, 1].map((f) => f * max));
  // date labels counted back from today, evenly spaced (no collisions)
  const labelStep = $derived(Math.max(1, Math.ceil(days.length / 7)));
  type Row = ReturnType<typeof breakdown>[number];
  const sections = $derived<{ title: string; rows: Row[]; colored: boolean }[]>([
    { title: 'By AI', rows: byAI, colored: true },
    { title: 'By account', rows: byAccount, colored: false },
    { title: 'By model', rows: byModel, colored: false },
    { title: 'By project folder', rows: byFolder, colored: false },
  ]);

  // ---- tabs ----
  const RANK: Record<Level, number> = { ok: 0, warn: 1, critical: 2 };
  const limitLevel = $derived.by<Level>(() => {
    let worst: Level = 'ok';
    for (const a of limitAccounts)
      for (const w of planLimits.byAccount[a.id]?.windows ?? []) {
        const l = levelOf(usedNow(w, now));
        if (RANK[l] > RANK[worst]) worst = l;
      }
    return worst;
  });
  const TABS = $derived<WinTab[]>([
    { key: 'overview', label: 'Overview', icon: ICON.chart },
    {
      key: 'limits',
      label: 'Plan limits',
      icon: ICON.gauge,
      att: limitLevel === 'ok' ? '' : limitLevel,
      attLabel: limitLevel === 'critical' ? 'An account is almost out of its limit' : 'An account is near its limit',
    },
    { key: 'breakdown', label: 'Breakdown', icon: ICON.list },
    { key: 'daily', label: 'Daily', icon: ICON.calendar },
  ]);
  const HEAD: Record<string, { heading: string; line: string }> = {
    overview: { heading: 'Overview', line: 'From your conversations in Wren.' },
    limits: { heading: 'Plan limits', line: "Read from each AI's own CLI with its own sign-in." },
    breakdown: { heading: 'Breakdown', line: 'Where the usage went.' },
    daily: { heading: 'Daily', line: 'Tokens per account, last 7 days.' },
  };
  const RANGES: [7 | 30 | 90 | 0, string][] = [[7, '7 days'], [30, '30 days'], [90, '90 days'], [0, 'All']];
  const initials = (name: string) => name.split(/\s+/).filter(Boolean).map((w) => [...w][0]).join('').slice(0, 2).toUpperCase() || '?';

</script>

{#snippet explain()}
  <ul>
    <li><b>Tokens read</b>: everything the AI reads: your message, the files it opens, and the conversation so far. Long conversations re-read their history every turn, so this grows fast.</li>
    <li><b>From cache</b>: parts the AI already read recently. They're much cheaper (often 90% less).</li>
    <li><b>Tokens written</b>: the AI's answers, plans and code edits. Writing costs more per token than reading.</li>
    <li><b>Estimated cost</b>: what this usage would cost at each company's public API prices. Claude Code reports its own number; Codex and Antigravity are estimated by Wren. On a monthly subscription you aren't billed this.</li>
    <li><b>Tips</b>: start a new conversation (<code>\new</code>) when you change topic, use a smaller model or lower effort for simple tasks, and point the AI at specific files instead of the whole project.</li>
  </ul>
{/snippet}

{#snippet limitsInfo()}
  <ul>
    <li>Subscriptions limit how much you can use in a rolling <b>5-hour</b> window and per <b>week</b>.</li>
    <li>The bars come from the AI itself and change colour at 80% (⚠) and 95% (⛔).</li>
    <li>Wren never sees your tokens; the numbers are kept only on this computer.</li>
  </ul>
{/snippet}

{#snippet rangeSeg()}
  <div class="w-seg" role="group" aria-label="Time range">
    {#each RANGES as [v, l]}
      <button aria-pressed={range === v} onclick={() => (range = v)}>{l}</button>
    {/each}
  </div>
{/snippet}

{#snippet headRight()}
  {#if tab === 'overview' || tab === 'breakdown'}
    {@render rangeSeg()}
  {:else if tab === 'limits'}
    <button class="w-btn" disabled={anyBusy || !limitAccounts.length} onclick={() => { now = Date.now(); refreshAll(); }}>
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html ICON.refresh}</svg>
      {anyBusy ? 'Reading…' : 'Refresh'}
    </button>
  {/if}
{/snippet}

{#snippet noUsage()}
  <div class="w-empty">
    <Logo size={52} color="var(--accent-fill)" hole="var(--surface)" />
    {#if loading}
      <h4>Loading…</h4>
    {:else}
      <h4>No usage yet</h4>
      <p>Send a message in any pane and it shows up here.</p>
    {/if}
  </div>
{/snippet}

<TabWindow
  bind:open
  bind:tab
  id="usage"
  title="Usage"
  tabs={TABS}
  foot="Counted from your conversations in Wren. Saved only on this computer."
  heading={HEAD[tab].heading}
  line={HEAD[tab].line}
  infoBody={tab === 'overview' ? explain : tab === 'limits' ? limitsInfo : undefined}
  right={headRight}
  wide
  onopen={onOpen}
>
  {#if tab === 'overview'}
    {#if loading || records.length === 0}
      {@render noUsage()}
    {:else}
      <div class="tiles">
        <div class="tile">
          <span class="k">Estimated cost</span>
          <span class="v">{fmtUsd(kpi.cost)}</span>
          <span class="s">at API prices{kpi.unpriced ? ` · ${kpi.unpriced} without a known price` : ''}</span>
        </div>
        <div class="tile">
          <span class="k">Tokens read</span>
          <span class="v">{fmtTok(kpi.input + kpi.cached)}</span>
          <span class="s">{fmtTok(kpi.cached)} from cache</span>
        </div>
        <div class="tile">
          <span class="k">Tokens written</span>
          <span class="v">{fmtTok(kpi.output)}</span>
          <span class="s">answers and edits</span>
        </div>
        <div class="tile">
          <span class="k">Answers</span>
          <span class="v">{kpi.turns}</span>
          <span class="s">in {kpi.convs} conversation{kpi.convs === 1 ? '' : 's'}</span>
        </div>
      </div>

      <div class="charthead">
        <h4>{metric === 'cost' ? 'Estimated cost per day' : 'Tokens per day'}</h4>
        <div class="w-seg" role="group" aria-label="Measure">
          <button aria-pressed={metric === 'cost'} onclick={() => (metric = 'cost')}>Cost</button>
          <button aria-pressed={metric === 'tokens'} onclick={() => (metric = 'tokens')}>Tokens</button>
        </div>
        <span class="spacer"></span>
        <ul class="legend" aria-label="Legend">
          {#each AIS as p}<li><span class="sw" style={`background: var(--series-${p})`}></span>{PROVIDERS[p].label}</li>{/each}
        </ul>
        <button class="w-icon" onclick={() => (showTable = !showTable)} aria-pressed={showTable} aria-label={showTable ? 'Show chart' : 'Show as a table'} title={showTable ? 'Show chart' : 'Show as a table'}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html showTable ? ICON.chart : ICON.table}</svg>
        </button>
      </div>

    {#if showTable}
      <div class="tablewrap cardish">
        <table>
          <thead><tr><th>Day</th>{#each AIS as p}<th class="num">{PROVIDERS[p].label}</th>{/each}<th class="num">Total</th></tr></thead>
          <tbody>
            {#each [...days].reverse().filter((d) => d.total > 0) as d}
              <tr><td>{fmtDay(d.date)}</td>{#each AIS as p}<td class="num">{fmt(d.by[p])}</td>{/each}<td class="num"><b>{fmt(d.total)}</b></td></tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else}
      <div class="chart cardish">
        <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={`${metric === 'cost' ? 'Estimated cost' : 'Tokens'} per day, stacked by AI`}>
          {#each ticks as t}
            <line x1={PAD_L} x2={W - 8} y1={y(t)} y2={y(t)} class="grid" />
            <text x={PAD_L - 6} y={y(t) + 4} class="axis" text-anchor="end">{fmt(t)}</text>
          {/each}
          {#each days as d, i}
            {@const cx = PAD_L + slot * i + slot / 2}
            {#each segments(d) as sgm}
              <path
                d={sgm.top
                  ? `M${cx - barW / 2},${sgm.y + sgm.h} V${sgm.y + Math.min(4, sgm.h)} Q${cx - barW / 2},${sgm.y} ${cx - barW / 2 + Math.min(4, barW / 2)},${sgm.y} H${cx + barW / 2 - Math.min(4, barW / 2)} Q${cx + barW / 2},${sgm.y} ${cx + barW / 2},${sgm.y + Math.min(4, sgm.h)} V${sgm.y + sgm.h} Z`
                  : `M${cx - barW / 2},${sgm.y} H${cx + barW / 2} V${sgm.y + sgm.h} H${cx - barW / 2} Z`}
                fill={`var(--series-${sgm.p})`}
                opacity={hover === null || hover === i ? 1 : 0.45}
              />
            {/each}
            {#if (days.length - 1 - i) % labelStep === 0}
              <text x={cx} y={H - 6} class="axis" text-anchor="middle">{fmtDay(d.date)}</text>
            {/if}
            <!-- hover target wider than the bar -->
            <rect
              x={PAD_L + slot * i}
              y={PAD_T}
              width={slot}
              height={plotH}
              fill="transparent"
              role="presentation"
              onpointerenter={() => (hover = i)}
              onpointerleave={() => (hover = null)}
            />
          {/each}
          <line x1={PAD_L} x2={W - 8} y1={y(0)} y2={y(0)} class="base" />
        </svg>
        {#if hover !== null && days[hover]}
          {@const d = days[hover]}
          <div class="tip" style={`left: ${((PAD_L + slot * hover + slot / 2) / W) * 100}%`}>
            <b>{fmtDay(d.date)}</b>
            {#each AIS as p}
              {#if d.by[p] > 0}<div><span class="sw" style={`background: var(--series-${p})`}></span>{PROVIDERS[p].label}: {fmt(d.by[p])}</div>{/if}
            {/each}
            <div class="tot">Total: {fmt(d.total)}</div>
          </div>
        {/if}
      </div>
    {/if}

    {/if}
  {:else if tab === 'limits'}
    {#if limitAccounts.length}
      <ul class="w-list">
        {#each limitAccounts as a (a.id)}
          {@const lim = planLimits.byAccount[a.id]}
          <li class="w-row">
            <span class="w-avatar" style={`--c: var(--series-${a.provider})`} aria-hidden="true">{initials(a.name)}<span class="w-badge ok"></span></span>
            <div style="min-width: 0">
              <div class="w-l1"><span class="w-name">{a.name}</span><span class="w-chip">{PROVIDERS[a.provider].label}</span></div>
              <div class="w-l2">
                {#if lim?.plan}{`${lim.plan[0].toUpperCase()}${lim.plan.slice(1)} · `}{/if}{#if lim?.windows.length}{sourceText(lim, now)}{#if planLimits.busy[a.id]} · reading…{:else if lim.error} · <span class="warnmark" title={lim.error}>⚠ latest read failed</span>{/if}{:else if planLimits.busy[a.id]}Reading…{:else if !lim}Not read yet{/if}
              </div>
            </div>
            <div></div>
            <div class="w-full">
              {#if lim?.error && !lim.windows.length}
                <p class="limerr">{lim.error}</p>
              {:else}
                <LimitBars windows={lim?.windows ?? []} provider={a.provider} {now} />
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {:else}
      <div class="w-empty">
        <Logo size={52} color="var(--accent-fill)" hole="var(--surface)" />
        <h4>No signed-in accounts yet</h4>
        <p>Claude Code and Codex accounts show their 5-hour and weekly limits here.</p>
        {#if onopenaccounts}
          <div class="acts"><button class="w-btn primary" onclick={() => { open = false; onopenaccounts?.(); }}>Open Accounts</button></div>
        {/if}
      </div>
    {/if}
    <div class="w-aside">
      <span>Antigravity's quota is only shown in agy's own <code>/usage</code> screen. Wren's own count is in Daily.</span>
      {#if onopenagyusage}
        <button class="w-btn" onclick={() => { open = false; onopenagyusage?.(); }}>
          Open /usage
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html ICON.ext}</svg>
        </button>
      {/if}
    </div>
  {:else if tab === 'breakdown'}
    {#if loading || records.length === 0}
      {@render noUsage()}
    {:else}
      {@const sec = sections[by]}
      <div class="w-pills" role="group" aria-label="Group by">
        {#each sections as s, i}
          <button class="w-pill" aria-pressed={by === i} onclick={() => (by = i)}>{s.title}</button>
        {/each}
        <span class="spacer"></span>
        <div class="w-seg" role="group" aria-label="Share of">
          <button aria-pressed={metric === 'cost'} onclick={() => (metric = 'cost')}>Cost</button>
          <button aria-pressed={metric === 'tokens'} onclick={() => (metric = 'tokens')}>Tokens</button>
        </div>
      </div>
      <div class="cardish">
        <table>
          <thead><tr><th>Name</th><th class="num">Cost</th><th class="num">Tokens</th><th class="sharecol">Share of {metric}</th></tr></thead>
          <tbody>
            {#each sec.rows as r (r.key)}
              <tr>
                <td class="name" title={r.key}>{#if sec.colored}<span class="sw" style={`background: var(--series-${r.key})`}></span>{/if}{r.label}</td>
                <td class="num">{fmtUsd(r.cost)}</td>
                <td class="num">{fmtTok(r.tokens)}</td>
                <td class="sharecol">
                  <div class="share">
                    <span class="bar"><span style={`width: ${Math.max(2, r.share * 100)}%; background: ${sec.colored ? `var(--series-${r.key})` : 'var(--muted)'}`}></span></span>
                    <span class="pct">{Math.round(r.share * 100)}%</span>
                  </div>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <p class="w-note">Top 8 of the {range ? `last ${range} days` : 'whole history'}.</p>
    {/if}
  {:else}
    {#if !dailyRows.length}
      {#if loading || records.length === 0}{@render noUsage()}{:else}<p class="w-note">Nothing in the last 7 days.</p>{/if}
    {:else}
      <div class="cardish scrollx">
        <table>
          <thead>
            <tr><th>Account</th>{#each last7 as d}<th class="num">{d.date.toLocaleDateString([], { weekday: 'short', day: 'numeric' })}</th>{/each}<th class="num">7 days</th></tr>
          </thead>
          <tbody>
            {#each dailyRows as r (r.id)}
              <tr>
                <td class="name wide" title={r.label}>{#if r.provider}<span class="sw" style={`background: var(--series-${r.provider})`}></span>{/if}{r.label}</td>
                {#each last7 as d}<td class="num">{r.by[d.key] ? fmtTok(r.by[d.key]) : '–'}</td>{/each}
                <td class="num"><b>{fmtTok(r.total)}</b></td>
              </tr>
              {#if r.server}
                <tr class="server">
                  <td class="name wide">↳ counted by OpenAI (all devices)</td>
                  {#each last7 as d}<td class="num">{r.server[d.key] ? fmtTok(r.server[d.key]) : '–'}</td>{/each}
                  <td class="num">{fmtTok(r.serverTotal)}</td>
                </tr>
              {/if}
            {/each}
          </tbody>
        </table>
      </div>
      <p class="w-note">Wren's own count from its conversations. For Codex, OpenAI's count (including other devices and apps) is shown under it.</p>
    {/if}
  {/if}
</TabWindow>

<style>
  .tiles { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; }
  .tile { border: 1px solid var(--border); border-radius: 12px; padding: 12px 14px; display: flex; flex-direction: column; gap: 1px; min-width: 0; }
  .tile .k { font-size: 12px; color: var(--muted); }
  .tile .v { font-size: 22px; font-weight: 650; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; margin: 2px 0 1px; }
  .tile .s { font-size: 11.5px; color: var(--muted); }
  .charthead { display: flex; align-items: center; gap: 10px; margin: 18px 0 8px; flex-wrap: wrap; }
  .charthead h4 { margin: 0; font-size: 13.5px; font-weight: 600; }
  .spacer { flex: 1; }
  .legend { list-style: none; display: flex; gap: 12px; margin: 0; padding: 0; font-size: 12px; color: var(--muted); }
  .legend li { display: flex; align-items: center; gap: 5px; }
  .sw { display: inline-block; width: 9px; height: 9px; border-radius: 2px; margin-right: 6px; vertical-align: 0; flex: none; }
  .cardish { border: 1px solid var(--border); border-radius: 12px; overflow: hidden; }
  .chart { position: relative; padding: 12px 12px 6px 6px; overflow: visible; }
  .chart :global(svg) { width: 100%; height: auto; display: block; }
  .chart :global(.grid) { stroke: var(--grid); stroke-width: 1; }
  .chart :global(.base) { stroke: var(--muted); stroke-width: 1; }
  .chart :global(.axis) { fill: var(--muted); font-size: 10.5px; font-variant-numeric: tabular-nums; }
  .tip {
    position: absolute; top: 6px; transform: translateX(-50%); background: var(--surface); border: 1px solid var(--border);
    border-radius: 8px; padding: 7px 10px; font-size: 12px; pointer-events: none; box-shadow: 0 6px 18px rgb(0 0 0 / 0.18);
    white-space: nowrap; font-variant-numeric: tabular-nums;
  }
  .tip .tot { border-top: 1px solid var(--border); margin-top: 4px; padding-top: 4px; font-weight: 600; }
  .tablewrap { max-height: 320px; overflow: auto; }
  table { width: 100%; border-collapse: collapse; font-size: 12.5px; }
  th { text-align: left; font-weight: 500; color: var(--muted); padding: 8px 12px; border-bottom: 1px solid var(--border); font-size: 12px; }
  td { padding: 9px 12px; border-bottom: 1px solid var(--border); }
  tbody tr:last-child td { border-bottom: 0; }
  .num { text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .name { max-width: 260px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .name.wide { max-width: 240px; }
  .sharecol { width: 38%; }
  .share { display: flex; align-items: center; gap: 8px; }
  .bar { flex: 1; height: 6px; background: var(--grid); border-radius: 999px; overflow: hidden; min-width: 60px; }
  .bar span { display: block; height: 100%; border-radius: 999px; }
  .pct { font-size: 12px; color: var(--muted); width: 34px; text-align: right; font-variant-numeric: tabular-nums; }
  .scrollx { overflow-x: auto; }
  tr.server td { color: var(--muted); font-size: 12px; padding-top: 0; }
  .warnmark { cursor: help; text-decoration: underline dotted; }
  .limerr { margin: 0; font-size: 12.5px; color: var(--muted); }
  .w-pills { align-items: center; }
  @media (max-width: 760px) {
    .tiles { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
</style>
