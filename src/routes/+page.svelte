<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api, type Cdr, type DbStatus, type Settings, type NavStatus, type PreviewReport, type ImportedSummary, type QueryResult } from "$lib/api";

  let settings = $state<Settings | null>(null);
  let db = $state<DbStatus | null>(null);
  let nav = $state<NavStatus | null>(null);
  let detected = $state<string[]>([]);
  let manualPath = $state("");

  let filter = $state({ rcode: "", orig: "", dest: "", depFix: "", route: "", navEqp: "", coordReq: "" });
  let results = $state<QueryResult | null>(null);

  let selected = $state<Cdr | null>(null);
  let preview = $state<PreviewReport | null>(null);
  let chosenProfiles = $state<Record<string, boolean>>({});

  let importedRcodes = $state<string[]>([]);
  let summary = $state<ImportedSummary | null>(null);
  let importedSet = $derived(new Set(importedRcodes));
  let importedCount = $derived(summary?.total ?? 0);

  let busy = $state({ db: false, nav: false, query: false, preview: false, import: false, bulk: false });
  let toast = $state<{ kind: string; text: string } | null>(null);
  let showSettings = $state(true);
  let bulkSel = $state<Record<string, boolean>>({});
  let progress = $state<{ done: number; total: number } | null>(null);
  let pending = $state<{ kind: "importAll" | "deleteAll"; count: number } | null>(null);

  function flash(kind: string, text: string) {
    toast = { kind, text };
    setTimeout(() => (toast = null), 4500);
  }

  function navEqpLabel(v: string): string {
    return v === "3" ? "Q-route" : v === "2" ? "RNAV" : v === "1" ? "Basic" : v;
  }

  async function refreshImported() {
    importedRcodes = await api.importedRcodes();
    summary = await api.importedSummary();
  }

  function initBulkSel() {
    for (const p of settings?.profiles ?? []) bulkSel[p.id] = p.enabled;
  }
  function selectedBulkIds(): string[] {
    return Object.entries(bulkSel).filter(([, v]) => v).map(([k]) => k);
  }

  onMount(async () => {
    listen<{ done: number; total: number }>("bulk-progress", (e) => {
      if (busy.bulk) progress = e.payload;
    });
    settings = await api.getSettings();
    db = await api.dbStatus();
    await refreshImported();
    if (!settings.xplanePath) {
      detected = await api.autodetectXplane();
      if (detected.length >= 1) await chooseXplane(detected[0]); // auto-set the detected install
    } else {
      refreshNav();
    }
    initBulkSel();
    if (db.state !== "missing") runQuery();
  });

  async function refreshNav() {
    busy.nav = true;
    try {
      nav = await api.navdataStatus();
    } finally {
      busy.nav = false;
    }
  }

  async function updateDb() {
    busy.db = true;
    try {
      db = await api.dbUpdate();
      flash("ok", `Database updated — ${db.routeCount.toLocaleString()} routes, effective ${db.effective}.`);
      runQuery();
    } catch (e) {
      flash("err", `Update failed: ${e}`);
    } finally {
      busy.db = false;
    }
  }

  async function chooseXplane(path: string) {
    try {
      settings = await api.setXplanePath(path);
      initBulkSel();
      flash("ok", "X-Plane location set.");
      refreshNav();
    } catch (e) {
      flash("err", `${e}`);
    }
  }

  async function refreshAddons() {
    try {
      settings = await api.refreshProfiles();
      initBulkSel();
      flash("ok", "Re-scanned installed add-ons.");
    } catch (e) {
      flash("err", `${e}`);
    }
  }

  function buildFilter(): Record<string, string> {
    const f: Record<string, string> = {};
    for (const [k, v] of Object.entries(filter)) if (v.trim()) f[k] = v.trim();
    return f;
  }

  async function runQuery() {
    busy.query = true;
    try {
      results = await api.queryCdrs({ ...buildFilter(), limit: 500 });
    } finally {
      busy.query = false;
    }
  }

  // Bulk actions use an in-app confirm modal (webview window.confirm is unreliable).
  function askImportAll() {
    const ids = selectedBulkIds();
    if (!ids.length) return flash("err", "Select at least one add-on for bulk actions.");
    if (!nav?.loaded) return flash("err", "Navdata not loaded.");
    const n = results?.total ?? 0;
    if (!n) return flash("err", "No routes match the current filter.");
    pending = { kind: "importAll", count: n };
  }
  function askDeleteAll() {
    if (!importedCount) return;
    pending = { kind: "deleteAll", count: importedCount };
  }
  async function confirmPending() {
    const p = pending;
    pending = null;
    if (!p) return;
    if (p.kind === "importAll") await runImportAll();
    else await runDeleteAll();
  }

  async function runImportAll() {
    const ids = selectedBulkIds();
    const n = results?.total ?? 0;
    busy.bulk = true;
    progress = { done: 0, total: n };
    try {
      const r = await api.importAll(buildFilter(), ids);
      await refreshImported();
      const extra = r.routesWithUnresolved ? `, ${r.routesWithUnresolved} with unresolved fixes` : "";
      const fail = r.failed ? `, ${r.failed} failed` : "";
      flash(r.routesWithUnresolved ? "warn" : "ok", `Imported ${r.imported.toLocaleString()} route(s)${fail}${extra}.`);
    } catch (e) {
      flash("err", `${e}`);
    } finally {
      busy.bulk = false;
      progress = null;
    }
  }

  async function updateAllImported() {
    if (!importedCount) return flash("err", "Nothing imported yet.");
    if (!nav?.loaded) return flash("err", "Navdata not loaded.");
    busy.bulk = true;
    progress = { done: 0, total: importedCount };
    try {
      const r = await api.updateAll([]);
      await refreshImported();
      flash("ok", `Updated ${r.imported.toLocaleString()} imported route(s) to AIRAC ${nav.cycle}.`);
    } catch (e) {
      flash("err", `${e}`);
    } finally {
      busy.bulk = false;
      progress = null;
    }
  }

  async function runDeleteAll() {
    busy.bulk = true;
    try {
      const n = await api.removeAll([]);
      await refreshImported();
      flash("ok", `Deleted ${n} file(s).`);
    } catch (e) {
      flash("err", `${e}`);
    } finally {
      busy.bulk = false;
    }
  }

  function resetFilter() {
    filter = { rcode: "", orig: "", dest: "", depFix: "", route: "", navEqp: "", coordReq: "" };
    runQuery();
  }

  async function select(c: Cdr) {
    selected = c;
    preview = null;
    if (settings?.profiles) for (const p of settings.profiles) chosenProfiles[p.id] = p.enabled;
    if (nav?.loaded) {
      busy.preview = true;
      try {
        preview = await api.previewRoute(c.rcode);
      } catch (e) {
        flash("err", `${e}`);
      } finally {
        busy.preview = false;
      }
    }
  }

  async function doImport() {
    if (!selected) return;
    const ids = Object.entries(chosenProfiles).filter(([, v]) => v).map(([k]) => k);
    if (ids.length === 0) return flash("err", "Select at least one add-on.");
    busy.import = true;
    try {
      const r = await api.importRoute(selected.rcode, ids);
      await refreshImported();
      const w = r.warnings.length ? ` (${r.warnings.length} warning${r.warnings.length > 1 ? "s" : ""})` : "";
      const u = r.unresolved ? `, ${r.unresolved} unresolved fix(es)` : "";
      flash(r.unresolved ? "warn" : "ok", `Imported ${r.rcode}${u}${w}. Type "${r.rcode}" into CO ROUTE/CO RTE.`);
    } catch (e) {
      flash("err", `${e}`);
    } finally {
      busy.import = false;
    }
  }

  async function doRemove(rcode: string) {
    try {
      await api.removeRoute(rcode, []);
      await refreshImported();
      flash("ok", `Removed ${rcode}.`);
    } catch (e) {
      flash("err", `${e}`);
    }
  }

  async function toggleProcedures(e: Event) {
    const v = (e.target as HTMLInputElement).checked;
    settings = await api.setIncludeProcedures(v);
  }

  const stateLabel: Record<string, string> = {
    valid: "Current", expiring: "Expiring soon", expired: "Expired", missing: "Not downloaded", unknown: "Unknown",
  };
</script>

<header>
  <div class="brand">
    <span class="logo">CDR</span>
    <div>
      <div class="title">CDR Loader</div>
      <div class="sub">FAA Coded Departure Routes → X-Plane 12</div>
    </div>
  </div>

  <div class="db-status">
    {#if db}
      <span class="pill {db.state}">{stateLabel[db.state] ?? db.state}</span>
      {#if db.effective}
        <span class="db-dates">eff {db.effective} → {db.expiry}{#if db.daysLeft !== null} · {db.daysLeft}d left{/if}</span>
      {/if}
      {#if db.routeCount}<span class="db-count">{db.routeCount.toLocaleString()} routes</span>{/if}
      <button class:primary={db.state === "missing" || db.state === "expired"} disabled={busy.db} onclick={updateDb}>
        {busy.db ? "Working…" : db.state === "missing" ? "Download database" : "Update"}
      </button>
    {/if}
    <button onclick={() => (showSettings = !showSettings)}>⚙ Setup</button>
  </div>
</header>

{#if toast}
  <div class="toast {toast.kind}">{toast.text}</div>
{/if}

{#if !settings?.xplanePath}
  <section class="setup-banner">
    <h2>Connect your X-Plane 12 install</h2>
    <p>CDR Loader resolves routes against your sim's navdata and writes <code>.fms</code> files into <code>Output/FMS plans</code>.</p>
    {#if detected.length}
      <div class="detected">
        <span>Detected:</span>
        {#each detected as p}
          <button class="primary" onclick={() => chooseXplane(p)}>{p}</button>
        {/each}
      </div>
    {/if}
    <div class="manual">
      <input placeholder="…or paste the path to your X-Plane 12 folder" bind:value={manualPath} />
      <button onclick={() => manualPath && chooseXplane(manualPath)}>Set</button>
    </div>
  </section>
{/if}

{#if showSettings && settings}
  <section class="settings-panel">
    <div class="row">
      <strong>X-Plane:</strong>
      <span class="mono">{settings.xplanePath ?? "—"}</span>
      <input placeholder="change path…" bind:value={manualPath} style="max-width:320px" />
      <button onclick={() => manualPath && chooseXplane(manualPath)}>Set</button>
    </div>
    <div class="row">
      <strong>Navdata:</strong>
      {#if nav?.loaded}
        <span class="ok-text">AIRAC {nav.cycle}</span>
        <span class="dim">· {nav.fixes.toLocaleString()} fixes · {nav.vors.toLocaleString()} VOR · {nav.ndbs.toLocaleString()} NDB · {nav.airways.toLocaleString()} airways</span>
        <span class="dim mono small">{nav.source}</span>
      {:else if busy.nav}
        <span class="dim">loading…</span>
      {:else}
        <span class="err-text">{nav?.error ?? "not loaded"}</span>
      {/if}
      <button onclick={refreshNav} disabled={busy.nav}>Reload</button>
    </div>
    <div class="row">
      <label><input type="checkbox" checked={settings.includeProcedures} onchange={toggleProcedures} style="width:auto" /> Embed SID/STAR names in <code>.fms</code> headers (best-effort; confirm runway in the FMC)</label>
    </div>
    <div class="row">
      <strong>Add-ons:</strong>
      <button onclick={refreshAddons}>Re-scan</button>
      <span class="dim small">all write to the shared <code>Output/FMS plans</code> folder</span>
    </div>
    <div class="addon-list">
      {#each settings.profiles as p}
        <div class="addon-row">
          <span class="addon-name">{p.name}</span>
          {#if p.installed}
            <span class="badge ok">✓ installed</span>
          {:else}
            <span class="badge off">not found</span>
          {/if}
          {#if p.aircraftPath}<span class="mono small dim path">{p.aircraftPath}</span>{/if}
        </div>
      {/each}
    </div>
  </section>
{/if}

<main>
  <section class="query">
    <div class="filters">
      <label>Route code<input bind:value={filter.rcode} placeholder="ABECLTGV" onkeydown={(e) => e.key === "Enter" && runQuery()} /></label>
      <label>Origin<input bind:value={filter.orig} placeholder="KABE" onkeydown={(e) => e.key === "Enter" && runQuery()} /></label>
      <label>Destination<input bind:value={filter.dest} placeholder="KCLT" onkeydown={(e) => e.key === "Enter" && runQuery()} /></label>
      <label>Dep fix<input bind:value={filter.depFix} placeholder="LRP" onkeydown={(e) => e.key === "Enter" && runQuery()} /></label>
      <label>Route contains<input bind:value={filter.route} placeholder="J64 / GVE…" onkeydown={(e) => e.key === "Enter" && runQuery()} /></label>
      <label>Nav eqp<select bind:value={filter.navEqp}><option value="">any</option><option value="1">Basic</option><option value="2">RNAV</option><option value="3">Q-route</option></select></label>
      <label>Coord req<select bind:value={filter.coordReq}><option value="">any</option><option value="Y">Yes</option><option value="N">No</option></select></label>
      <div class="filter-actions">
        <button class="primary" onclick={runQuery} disabled={busy.query}>Search</button>
        <button onclick={resetFilter}>Reset</button>
      </div>
    </div>

    {#if results}
      <div class="result-meta">
        Showing {results.returned.toLocaleString()} of {results.total.toLocaleString()} matching routes
        {#if results.total > results.returned}<span class="dim">— refine your filter to narrow down</span>{/if}
      </div>

      <div class="bulk-bar">
        <span class="bulk-label">Bulk into:</span>
        <div class="bulk-profiles">
          {#each settings?.profiles ?? [] as p}
            <label class:dim={!p.installed}>
              <input type="checkbox" bind:checked={bulkSel[p.id]} style="width:auto" />
              {p.name}{#if !p.installed}<span class="small"> (not installed)</span>{/if}
            </label>
          {/each}
        </div>
        <div class="bulk-actions">
          <button class="primary" disabled={busy.bulk || !nav?.loaded} onclick={askImportAll}>
            Import all {results.total.toLocaleString()} matching
          </button>
          <button disabled={busy.bulk || !nav?.loaded || !importedCount} onclick={updateAllImported}>
            Update all imported ({importedCount})
          </button>
          <button class="danger" disabled={busy.bulk || !importedCount} onclick={askDeleteAll}>
            Delete all ({importedCount})
          </button>
        </div>
      </div>
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              <th title="8-character route code — type this into the FMC CO ROUTE / CO RTE field">Code</th>
              <th title="Departure airport">Orig</th>
              <th title="Arrival airport">Dest</th>
              <th title="Departure fix">Dep fix</th>
              <th title="Nav equipment: Basic / RNAV / Q-route">Eqp</th>
              <th title="Coordination required when filing (Y/N)">Coord</th>
              <th title="Full route string">Route</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {#each results.rows as c (c.rcode)}
              <tr class:sel={selected?.rcode === c.rcode} onclick={() => select(c)}>
                <td class="mono code">{c.rcode}{#if importedSet.has(c.rcode)}<span class="dot" title="imported"></span>{/if}</td>
                <td class="mono">{c.orig}</td>
                <td class="mono">{c.dest}</td>
                <td class="mono">{c.depFix}</td>
                <td><span class="eqp e{c.navEqp}">{navEqpLabel(c.navEqp)}</span></td>
                <td>{c.coordReq}</td>
                <td class="mono route">{c.route}</td>
                <td><button onclick={(e) => { e.stopPropagation(); select(c); }}>Import →</button></td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if results.rows.length === 0}<div class="empty">No routes match.</div>{/if}
      </div>
    {:else if db?.state === "missing"}
      <div class="empty">Download the CDR database to get started.</div>
    {/if}
  </section>
</main>

{#if summary && summary.total}
  <section class="imported-bar">
    <strong>Imported: {summary.total.toLocaleString()}</strong>
    <span class="badge ok">{summary.current.toLocaleString()} current</span>
    {#if summary.outdated}<span class="badge warn">{summary.outdated.toLocaleString()} outdated</span>{/if}
    <span class="dim small">live: DB {summary.dbEffective ?? "?"}{#if summary.airac} · AIRAC {summary.airac}{/if}</span>
    <div class="ver-groups">
      {#each summary.groups as g}
        <span class="ver-chip" class:stale={g.effective !== summary.dbEffective || (!!summary.airac && g.cycle !== summary.airac)}>
          DB {g.effective ?? "?"} · AIRAC {g.cycle ?? "?"} — {g.count.toLocaleString()}
        </span>
      {/each}
    </div>
    <div class="imported-actions">
      <button disabled={busy.bulk || !nav?.loaded} onclick={updateAllImported}>Update all to current</button>
      <button class="danger" disabled={busy.bulk} onclick={askDeleteAll}>Delete all</button>
    </div>
  </section>
{/if}

{#if busy.bulk}
  <div class="overlay">
    <div class="progress-box">
      <div class="progress-title">{progress && progress.total ? "Importing routes…" : "Working…"}</div>
      {#if progress && progress.total}
        <div class="progress-track"><div class="progress-fill" style="width:{Math.round((progress.done / progress.total) * 100)}%"></div></div>
        <div class="progress-num">{progress.done.toLocaleString()} / {progress.total.toLocaleString()}</div>
      {/if}
    </div>
  </div>
{/if}

{#if pending}
  <div class="overlay" onclick={() => (pending = null)} role="presentation">
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div class="confirm-box" onclick={(e) => e.stopPropagation()} role="dialog" tabindex="-1">
      {#if pending.kind === "importAll"}
        <h3>Import {pending.count.toLocaleString()} routes?</h3>
        <p>This writes {pending.count.toLocaleString()} <code>.fms</code> files into <code>Output/FMS plans</code> for the selected add-on(s). Large batches can take a little while.</p>
      {:else}
        <h3>Delete all {pending.count.toLocaleString()} imported routes?</h3>
        <p>This removes every <code>.fms</code> file CDR Loader has written. This can't be undone.</p>
      {/if}
      <div class="confirm-actions">
        <button onclick={() => (pending = null)}>Cancel</button>
        <button class={pending.kind === "deleteAll" ? "danger" : "primary"} onclick={confirmPending}>
          {pending.kind === "deleteAll" ? "Delete all" : "Import all"}
        </button>
      </div>
    </div>
  </div>
{/if}

<svelte:window onkeydown={(e) => e.key === "Escape" && (selected = null)} />

{#if selected}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div class="overlay" onclick={() => (selected = null)} role="presentation">
    <div class="detail" onclick={(e) => e.stopPropagation()} role="dialog" tabindex="-1">
      <div class="detail-head">
        <div>
          <span class="mono code big">{selected.rcode}</span>
          <span class="od">{selected.orig} → {selected.dest}</span>
        </div>
        <button class="x" onclick={() => (selected = null)}>×</button>
      </div>

      <div class="route-string mono">{selected.route}</div>
      <div class="meta-grid">
        <div><span class="k">Dep fix</span>{selected.depFix || "—"}</div>
        <div><span class="k">Nav eqp</span>{navEqpLabel(selected.navEqp)}</div>
        <div><span class="k">Coord req</span>{selected.coordReq}</div>
        <div><span class="k">Dep ARTCC</span>{selected.dcntr}</div>
        <div><span class="k">Arr ARTCC</span>{selected.acntr}</div>
        <div><span class="k">Traversed</span>{selected.tcntrs}</div>
        {#if selected.play}<div><span class="k">Play</span>{selected.play}</div>{/if}
      </div>

      {#if !nav?.loaded}
        <div class="warn-box">Navdata not loaded — set your X-Plane path in Setup to generate the flight plan.</div>
      {:else if busy.preview}
        <div class="dim">Building flight plan…</div>
      {:else if preview}
        {#if preview.unresolved > 0}
          <div class="warn-box">{preview.unresolved} waypoint(s) not found in AIRAC {nav.cycle} — they'll load by identifier and may need confirming in the FMC.</div>
        {/if}
        {#each preview.warnings as w}<div class="warn-line">⚠ {w}</div>{/each}
        <div class="preview-head">Generated <span class="mono">{preview.rcode}.fms</span> · {preview.legCount} waypoints · AIRAC {nav.cycle}</div>
        <pre class="fms">{preview.fms}</pre>
      {/if}

      <div class="import-controls">
        <div class="profile-picks">
          {#each settings?.profiles ?? [] as p}
            <label><input type="checkbox" bind:checked={chosenProfiles[p.id]} style="width:auto" /> {p.name}</label>
          {/each}
        </div>
        <button class="primary" disabled={!nav?.loaded || busy.import} onclick={doImport}>
          {busy.import ? "Importing…" : importedSet.has(selected.rcode) ? "Update .fms" : "Import .fms"}
        </button>
        {#if importedSet.has(selected.rcode)}
          <button class="danger" onclick={() => doRemove(selected!.rcode)}>Remove</button>
        {/if}
      </div>
      <div class="hint">After importing, open the aircraft FMC → RTE/INIT page and type <span class="mono">{selected.rcode}</span> into the CO ROUTE (Zibo) / CO RTE (ToLiss) field, or pick it in the default GPS flight-plan list.</div>
    </div>
  </div>
{/if}

<style>
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 12px 20px;
    background: var(--bg-elev);
    border-bottom: 1px solid var(--border);
    position: sticky;
    top: 0;
    z-index: 5;
  }
  .brand { display: flex; align-items: center; gap: 12px; }
  .logo {
    font-weight: 800; letter-spacing: 1px; background: var(--accent-dim);
    color: #fff; padding: 6px 10px; border-radius: 8px; font-size: 16px;
  }
  .title { font-weight: 700; font-size: 16px; }
  .sub { color: var(--text-dim); font-size: 12px; }
  .db-status { display: flex; align-items: center; gap: 10px; }
  .db-dates, .db-count { color: var(--text-dim); font-size: 12px; }
  .pill {
    font-size: 12px; font-weight: 600; padding: 3px 9px; border-radius: 999px;
    border: 1px solid var(--border);
  }
  .pill.valid { color: var(--green); border-color: var(--green); }
  .pill.expiring { color: var(--amber); border-color: var(--amber); }
  .pill.expired, .pill.missing { color: var(--red); border-color: var(--red); }

  .toast {
    margin: 10px 20px; padding: 10px 14px; border-radius: 8px; font-size: 13px;
    border: 1px solid var(--border);
  }
  .toast.ok { border-color: var(--green); background: rgba(46,160,67,.12); }
  .toast.warn { border-color: var(--amber); background: rgba(210,153,34,.12); }
  .toast.err { border-color: var(--red); background: rgba(248,81,73,.12); }

  .setup-banner {
    margin: 20px; padding: 22px; border: 1px dashed var(--accent);
    border-radius: 12px; background: var(--bg-elev);
  }
  .setup-banner h2 { margin: 0 0 6px; }
  .setup-banner p { color: var(--text-dim); margin: 0 0 14px; }
  .detected { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin-bottom: 12px; }
  .manual { display: flex; gap: 8px; max-width: 640px; }

  .settings-panel {
    margin: 12px 20px; padding: 14px 18px; background: var(--bg-elev);
    border: 1px solid var(--border); border-radius: 10px;
  }
  .settings-panel .row { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; padding: 5px 0; }
  .profile-chip { background: var(--bg-elev2); border: 1px solid var(--border); border-radius: 6px; padding: 3px 8px; font-size: 12px; }
  .addon-list { display: flex; flex-direction: column; gap: 4px; margin: 4px 0 2px; padding-left: 4px; }
  .addon-row { display: flex; align-items: center; gap: 10px; }
  .addon-name { min-width: 200px; }
  .badge { font-size: 11px; padding: 2px 7px; border-radius: 999px; border: 1px solid var(--border); }
  .badge.ok { color: var(--green); border-color: var(--green); }
  .badge.off { color: var(--text-dim); }
  .addon-row .path { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 520px; }
  .bulk-bar { display: flex; align-items: center; gap: 14px; flex-wrap: wrap; background: var(--bg-elev); border: 1px solid var(--border); border-radius: 10px; padding: 10px 14px; margin: 0 2px 12px; }
  .bulk-label { color: var(--text-dim); font-size: 12px; }
  .bulk-profiles { display: flex; gap: 12px; flex-wrap: wrap; }
  .bulk-profiles label { font-size: 12px; display: flex; align-items: center; gap: 5px; }
  .bulk-actions { display: flex; gap: 8px; align-items: center; margin-left: auto; flex-wrap: wrap; }
  .ok-text { color: var(--green); font-weight: 600; }
  .err-text { color: var(--red); }
  .dim { color: var(--text-dim); }
  .small { font-size: 11px; }

  main { padding: 12px 20px 80px; }
  .filters {
    display: grid; grid-template-columns: repeat(4, 1fr); gap: 10px;
    background: var(--bg-elev); border: 1px solid var(--border); border-radius: 10px; padding: 14px;
  }
  .filters label { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--text-dim); }
  .filter-actions { display: flex; gap: 8px; align-items: flex-end; }
  .result-meta { margin: 12px 2px; font-size: 13px; }
  .table-wrap { border: 1px solid var(--border); border-radius: 10px; overflow: auto; max-height: calc(100vh - 360px); }
  table { width: 100%; border-collapse: collapse; font-size: 13px; }
  thead th {
    position: sticky; top: 0; background: var(--bg-elev2); text-align: left;
    padding: 9px 10px; border-bottom: 1px solid var(--border); color: var(--text-dim); font-weight: 600; cursor: help;
  }
  tbody td { padding: 7px 10px; border-bottom: 1px solid var(--border); }
  tbody tr { cursor: pointer; }
  tbody tr:hover { background: var(--bg-elev); }
  tbody tr.sel { background: rgba(47,129,247,.12); }
  .mono { font-family: var(--mono); }
  .code { font-weight: 600; }
  .route { color: var(--text-dim); max-width: 460px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .dot { display: inline-block; width: 7px; height: 7px; border-radius: 50%; background: var(--green); margin-left: 6px; vertical-align: middle; }
  .eqp { font-size: 11px; padding: 2px 6px; border-radius: 4px; border: 1px solid var(--border); }
  .eqp.e2 { color: var(--accent); border-color: var(--accent); }
  .eqp.e3 { color: var(--amber); border-color: var(--amber); }
  .empty { padding: 30px; text-align: center; color: var(--text-dim); }

  .imported-bar {
    position: fixed; bottom: 0; left: 0; right: 0; background: var(--bg-elev);
    border-top: 1px solid var(--border); padding: 8px 20px; display: flex; gap: 8px;
    align-items: center; flex-wrap: wrap; z-index: 4;
  }
  .imp-chip { font-family: var(--mono); font-size: 12px; background: var(--bg-elev2); border: 1px solid var(--border); border-radius: 6px; padding: 2px 4px 2px 8px; display: inline-flex; align-items: center; gap: 4px; }
  .badge.warn { color: var(--amber); border-color: var(--amber); }
  .ver-groups { display: flex; gap: 6px; flex-wrap: wrap; }
  .ver-chip { font-family: var(--mono); font-size: 11px; background: var(--bg-elev2); border: 1px solid var(--border); border-radius: 6px; padding: 2px 7px; color: var(--text-dim); }
  .ver-chip.stale { color: var(--amber); border-color: var(--amber); }
  .imported-actions { display: flex; gap: 8px; margin-left: auto; }
  .x { background: none; border: none; color: var(--text-dim); padding: 0 4px; font-size: 16px; line-height: 1; }
  .x:hover { color: var(--red); }

  .overlay {
    position: fixed; inset: 0; background: rgba(0,0,0,.55); display: flex;
    align-items: flex-start; justify-content: center; padding: 40px 20px; z-index: 10; overflow: auto;
  }
  .detail {
    background: var(--bg-elev); border: 1px solid var(--border); border-radius: 12px;
    width: min(760px, 100%); padding: 20px;
  }
  .detail-head { display: flex; justify-content: space-between; align-items: center; }
  .code.big { font-size: 20px; }
  .od { margin-left: 12px; color: var(--text-dim); }
  .route-string { margin: 14px 0; padding: 12px; background: var(--bg); border: 1px solid var(--border); border-radius: 8px; word-break: break-word; }
  .meta-grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; margin-bottom: 14px; }
  .meta-grid .k { display: block; color: var(--text-dim); font-size: 11px; text-transform: uppercase; }
  .warn-box { background: rgba(210,153,34,.12); border: 1px solid var(--amber); border-radius: 8px; padding: 10px; margin-bottom: 10px; font-size: 13px; }
  .warn-line { color: var(--amber); font-size: 12px; margin: 2px 0; }
  .preview-head { color: var(--text-dim); font-size: 12px; margin: 8px 0 4px; }
  .fms { background: var(--bg); border: 1px solid var(--border); border-radius: 8px; padding: 12px; font-family: var(--mono); font-size: 12px; max-height: 260px; overflow: auto; white-space: pre; }
  .import-controls { display: flex; align-items: center; gap: 14px; margin-top: 16px; flex-wrap: wrap; }
  .profile-picks { display: flex; gap: 14px; flex-wrap: wrap; }
  .profile-picks label { font-size: 13px; display: flex; align-items: center; gap: 5px; }
  .hint { margin-top: 14px; color: var(--text-dim); font-size: 12px; line-height: 1.5; }

  .progress-box { background: var(--bg-elev); border: 1px solid var(--border); border-radius: 12px; padding: 24px 28px; min-width: 340px; text-align: center; }
  .progress-title { margin-bottom: 14px; font-weight: 600; }
  .progress-track { height: 10px; background: var(--bg); border: 1px solid var(--border); border-radius: 999px; overflow: hidden; }
  .progress-fill { height: 100%; background: var(--accent); transition: width 0.2s; }
  .progress-num { margin-top: 10px; font-family: var(--mono); color: var(--text-dim); font-size: 13px; }

  .confirm-box { background: var(--bg-elev); border: 1px solid var(--border); border-radius: 12px; padding: 22px 24px; width: min(460px, 100%); }
  .confirm-box h3 { margin: 0 0 8px; }
  .confirm-box p { color: var(--text-dim); margin: 0 0 18px; line-height: 1.5; }
  .confirm-actions { display: flex; justify-content: flex-end; gap: 10px; }
  code { background: var(--bg); padding: 1px 5px; border-radius: 4px; font-family: var(--mono); font-size: 12px; }
</style>
