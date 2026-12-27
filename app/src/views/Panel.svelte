<script lang="ts">
  // What opens from the tab: the passwords put there, and unlocking.
  import PanelCard from 'perecix-common/PanelCard.svelte';
  import { tr } from '../lib/i18n';
  import { onMount, tick } from 'svelte';
  import { api, on, errText, isCancelled, colorFor, initial, noteActivity, applyTheme, type Summary, type LocalSettings, type LockedName, type TotpCode, type QuickStatus } from '../lib/api';
  import Icon from '../lib/Icon.svelte';
  import Logo from '../lib/Logo.svelte';

  let { route = '' }: { route?: string } = $props();
  void route;

  let unlocked = $state(false);
  let exists = $state(true);
  let settings = $state<LocalSettings | null>(null);
  let items = $state<Summary[]>([]);
  let names = $state<LockedName[]>([]);
  let query = $state('');
  let sel = $state(0);
  let copied = $state<string | null>(null);
  let note = $state('');
  let pinned = $state(false);
  let open = false;
  let password = $state('');
  let error = $state('');
  let busy = $state(false);
  let codes = $state<Record<string, TotpCode>>({});

  let searchEl = $state<HTMLInputElement | null>(null);
  let pwEl = $state<HTMLInputElement | null>(null);
  let copyTimer: ReturnType<typeof setTimeout> | undefined;
  let totpTimer: ReturnType<typeof setInterval> | undefined;

  const filtered = $derived(
    items.filter((i) => {
      const q = query.trim().toLowerCase();
      return !q || q.split(/\s+/).every((w) => `${i.title} ${i.username} ${i.url} ${i.tags.join(' ')}`.toLowerCase().includes(w));
    }),
  );

  async function refresh() {
    try {
      settings = await api.getSettings();
      applyTheme(settings.theme);
      const st = await api.status();
      unlocked = st.unlocked;
      exists = st.exists;
      if (unlocked) {
        items = await api.list('tab');
        refreshCodes();
      } else {
        items = [];
        names = await api.lockedNames();
        quick = await api.quickStatus().catch(() => null);
      }
      note = defaultFooter();
    } catch (e) {
      error = errText(e);
    }
  }

  function defaultFooter() {
    if (!unlocked) return exists ? tr('A nevek zárolva is látszanak, a másolás csak feloldás után működik.', 'Names are visible while locked; copying works only after unlocking.') : tr('Még nincs széf: hozd létre a szerkesztőben.', 'There is no vault yet. Create one in the editor.');
    const m = settings?.autolock_minutes ?? 0;
    return tr(`${items.length} bejegyzés · feloldva`, `${items.length} ${items.length === 1 ? 'entry' : 'entries'} · unlocked`) + (m ? tr(` · automatikus zárolás ${m} perc tétlenség után`, ` · locks after ${m} min of inactivity`) : '');
  }

  async function refreshCodes() {
    if (!unlocked || !settings?.totp_button) return;
    const next: Record<string, TotpCode> = {};
    for (const i of items.filter((x) => x.has_totp)) {
      try {
        next[i.id] = await api.totp(i.id);
      } catch {
        /* wrong key: we do not show it */
      }
    }
    codes = next;
  }

  async function copy(item: Summary, field: 'password' | 'username' | 'totp' | 'url') {
    noteActivity();
    try {
      const secs = await api.copy(item.id, field);
      copied = `${item.id}:${field}`;
      const what = field === 'password' ? tr('A jelszó', 'Password') : field === 'username' ? tr('A felhasználónév', 'Username') : field === 'totp' ? tr('A 2FA-kód', '2FA code') : tr('A webcím', 'Web address');
      note = secs > 0 ? tr(`${what} a vágólapon – ${secs} mp múlva törlődik`, `${what} copied – clears in ${secs} s`) : tr(`${what} a vágólapon`, `${what} copied`);
      clearTimeout(copyTimer);
      copyTimer = setTimeout(() => {
        copied = null;
        note = defaultFooter();
      }, 2500);
    } catch (e) {
      note = errText(e);
    }
  }

  let quick = $state<QuickStatus | null>(null);

  async function doQuick() {
    if (busy) return;
    busy = true;
    error = '';
    try {
      await api.unlockQuick();
      await refresh();
      await tick();
      searchEl?.focus();
    } catch (err) {
      const t = errText(err);
      if (!isCancelled(t)) error = t;
      quick = await api.quickStatus().catch(() => null);
    } finally {
      busy = false;
    }
  }

  async function doUnlock(e: Event) {
    e.preventDefault();
    if (!password || busy) return;
    busy = true;
    error = '';
    try {
      await api.unlock(password);
      password = '';
      await refresh();
      await tick();
      searchEl?.focus();
    } catch (err) {
      error = errText(err);
      password = '';
      pwEl?.focus();
    } finally {
      busy = false;
    }
  }

  function key(e: KeyboardEvent) {
    noteActivity();
    if (!unlocked) return;
    if (e.key === 'ArrowDown') {
      sel = Math.min(sel + 1, filtered.length - 1);
      e.preventDefault();
    } else if (e.key === 'ArrowUp') {
      sel = Math.max(sel - 1, 0);
      e.preventDefault();
    } else if (e.key === 'Enter' && filtered[sel]) {
      copy(filtered[sel], 'password');
      e.preventDefault();
    }
  }

  // Only if the keyboard is here: with the pointer it opens without taking that from the program in use.
  async function focusField() {
    await tick();
    if (open && document.hasFocus() && !document.activeElement?.matches('input')) (unlocked ? searchEl : pwEl)?.focus();
  }

  async function togglePin() {
    pinned = !pinned;
    await api.panelPin(pinned);
  }

  onMount(() => {
    document.documentElement.style.background = 'transparent';
    document.body.style.background = 'transparent';
    refresh();
    totpTimer = setInterval(() => {
      if (Object.keys(codes).length) refreshCodes();
    }, 1000);
    const subs = [
      on('tab-panel', async (v: boolean) => {
        open = v;
        if (!v) {
          query = '';
          password = '';
          error = '';
          pinned = false;
          return;
        }
        pinned = await api.panelPinned();
        await refresh();
        sel = 0;
        await focusField();
      }),
      on('locked', () => {
        pinned = false;
        void refresh();
      }),
      on('unlocked', refresh),
      on('vault-changed', refresh),
      on('vault-available', refresh),
      on('settings-changed', refresh),
      on('clipboard-cleared', () => {
        note = tr('A vágólap törölve.', 'Clipboard cleared.');
        setTimeout(() => (note = defaultFooter()), 2500);
      }),
    ];
    return () => {
      clearInterval(totpTimer);
      subs.forEach((p) => p.then((u) => u()));
    };
  });

  $effect(() => {
    void query;
    sel = 0;
  });
</script>

<svelte:window onkeydown={key} onpointermove={noteActivity} onfocus={focusField} />

<PanelCard label="Perecix Safe panel" openLabel={tr('Szerkesztő megnyitása', 'Open editor')} onopen={() => void api.openEditor()} onclose={() => void api.tabClose()} onheight={(h) => void api.tabHeight(h)}>
  {#snippet logo()}<Logo size={15} />{/snippet}
  {#snippet openIcon()}<Icon name="edit" />{/snippet}
  {#snippet more()}
    {#if unlocked}
      <button class="icon-btn" title={tr('Zárolás', 'Lock')} aria-label={tr('Zárolás', 'Lock')} onclick={() => api.lock()}><Icon name="lock" /></button>
      <button class="icon-btn" class:on={pinned} title={pinned ? tr('Rögzítés feloldása', 'Unpin') : tr('Panel rögzítése', 'Pin panel')} aria-label={tr('Panel rögzítése', 'Pin panel')} aria-pressed={pinned} onclick={togglePin}><Icon name="pin" /></button>
    {:else}
      <span class="badge">{tr('Zárolva', 'Locked')}</span>
    {/if}
  {/snippet}
  {#if unlocked}
    <div class="search">
      <label>
        <Icon name="search" size={15} />
        <input bind:this={searchEl} bind:value={query} placeholder={tr(tr('Keresés…', 'Search…'), 'Search…')} aria-label={tr('Keresés', 'Search')} spellcheck="false" />
      </label>
    </div>
    <div class="list" role="listbox" aria-label={tr('Jelszavak', 'Passwords')}>
      {#each filtered as item, i (item.id)}
        <div class="row" class:sel={i === sel} role="option" aria-selected={i === sel} tabindex="-1" onmouseenter={() => (sel = i)}>
          <div class="avatar" style="width:28px;height:28px;background:{colorFor(item.title, item.color)};font-size:13px">{initial(item.title)}</div>
          <div class="text">
            <div class="title">{item.title}</div>
            {#if settings?.show_username && item.username}
              <button class="user" class:done={copied === `${item.id}:username`} title={tr('Kattints a felhasználónév másolásához', 'Click to copy the username')} onclick={() => copy(item, 'username')}>
                {copied === `${item.id}:username` ? tr('Felhasználónév másolva', 'Username copied') : item.username}
              </button>
            {/if}
          </div>
          {#if settings?.totp_button && item.has_totp && codes[item.id]}
            <button class="totp mono" title={tr(`2FA-kód másolása (még ${codes[item.id].remaining} mp)`, `Copy 2FA code (${codes[item.id].remaining} s left)`)} onclick={() => copy(item, 'totp')}>
              {copied === `${item.id}:totp` ? tr('Másolva', 'Copied') : codes[item.id].code.replace(/^(\d{3})(\d+)$/, '$1 $2')}
            </button>
          {/if}
          {#if settings?.url_button && item.url}
            <button class="icon-btn" title={tr('Webcím megnyitása', 'Open web address')} aria-label={tr('Webcím megnyitása', 'Open web address')} onclick={() => api.openUrl(item.id)}><Icon name="external" /></button>
          {/if}
          {#if settings?.user_copy_button && item.username}
            <button class="icon-btn" title={tr('Felhasználónév másolása', 'Copy username')} aria-label={tr('Felhasználónév másolása', 'Copy username')} onclick={() => copy(item, 'username')}>
              <Icon name={copied === `${item.id}:username` ? 'check' : 'key'} />
            </button>
          {/if}
          {#if item.has_password}
            <button class="pw" class:done={copied === `${item.id}:password`} title={tr('Jelszó másolása', 'Copy password')} aria-label={tr(`Jelszó másolása: ${item.title}`, `Copy password: ${item.title}`)} onclick={() => copy(item, 'password')}>
              <Icon name={copied === `${item.id}:password` ? 'check' : 'copy'} stroke={copied === `${item.id}:password` ? 2.6 : 2.2} />
            </button>
          {/if}
        </div>
      {:else}
        <div class="empty">
          {#if items.length === 0}
            {tr('Még nincs bejegyzés a fülön. A szerkesztőben jelöld be: „A fülön látszik”.', 'No entries on the tab yet. In the editor, turn on “Shown on the tab”.')}
            <button class="btn small" onclick={() => api.openEditor()}>{tr('Szerkesztő megnyitása', 'Open editor')}</button>
          {:else}
            {tr('Nincs találat', 'No results')}
          {/if}
        </div>
      {/each}
    </div>
  {:else}
    <div class="list locked">
      {#each names as n}
        <div class="lrow">
          <div class="avatar soft" style="width:24px;height:24px;font-size:12px">{initial(n.title)}</div>
          <div class="title">{n.title}</div>
          <span class="lk"><Icon name="lock" size={14} /></span>
        </div>
      {/each}
    </div>
  {/if}
  {#snippet footer()}
    {#if !unlocked}
      {#if exists}
        <form class="unlock" onsubmit={doUnlock}>
          <label for="mp">{tr('Mesterjelszó', 'Master password')}</label>
          <div class="row2">
            <input id="mp" bind:this={pwEl} type="password" bind:value={password} autocomplete="current-password" disabled={busy} />
            <button class="btn primary" type="submit" disabled={busy || !password}>{busy ? tr('Feloldás…', 'Unlocking…') : tr('Feloldás', 'Unlock')}</button>
          </div>
          {#if quick?.enabled && !quick.blocked}
            <button class="btn" type="button" onclick={doQuick} disabled={busy}>{tr('Feloldás', 'Unlock')}: {quick.method}</button>
          {/if}
          {#if error}<div class="error" role="alert">{error}</div>{/if}
        </form>
      {:else}
        <div class="unlock"><button class="btn primary" onclick={() => api.openEditor()}>{tr('Széf létrehozása', 'Create vault')}</button></div>
      {/if}
    {/if}
    <footer aria-live="polite">{note}</footer>
  {/snippet}
</PanelCard>

<style>
  :global(html),
  :global(body) {
    overflow: hidden;
  }
  .icon-btn.on {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .badge {
    font-size: 12px;
    font-weight: 600;
    color: var(--warn-ink);
    background: var(--warn-bg);
    padding: 4px 8px;
    border-radius: 999px;
  }
  .search {
    padding: 0 8px 8px;
  }
  .search label {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 38px;
    padding: 0 12px;
    border: 1px solid var(--border-strong);
    border-radius: 9px;
    background: var(--bg);
    color: var(--faint);
  }
  .search input {
    border: 0;
    background: transparent;
    outline: none;
    flex: 1;
    min-width: 0;
    color: var(--text);
  }
  .list {
    overflow-y: auto;
    min-height: 60px;
    max-height: 520px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 6px 6px 10px;
    border-radius: 9px;
    min-height: 44px;
  }
  .row.sel {
    background: var(--surface-2);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
  }
  .title {
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }
  .user {
    border: 0;
    background: none;
    padding: 0;
    font-size: 12px;
    color: var(--muted);
    max-width: 100%;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    text-align: left;
  }
  .user:hover {
    text-decoration: underline;
  }
  .user.done {
    color: var(--ok-ink);
  }
  .totp {
    height: 32px;
    padding: 0 8px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .totp:hover {
    background: var(--surface-2);
  }
  .pw {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    border: 1px solid transparent;
    background: var(--accent-soft);
    color: var(--accent-ink);
    display: flex;
    align-items: center;
    justify-content: center;
    flex: none;
  }
  .pw:hover {
    border-color: var(--accent-line);
  }
  .pw.done {
    background: var(--ok-bg);
    color: var(--ok-ink);
    border-color: var(--ok-border);
  }
  .empty {
    padding: 20px 12px;
    color: var(--muted);
    font-size: 13px;
    text-align: center;
    display: flex;
    flex-direction: column;
    gap: 10px;
    align-items: center;
  }
  .locked .lrow {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    min-height: 36px;
    color: var(--muted);
  }
  .locked .lrow .title {
    flex: 1;
  }
  .avatar.soft {
    background: var(--surface-2);
    color: var(--muted);
  }
  .lk {
    color: var(--faint);
    display: flex;
  }
  .unlock {
    border-top: 1px solid var(--border);
    background: var(--bg);
    padding: 12px 16px 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .unlock label {
    font-size: 13px;
    font-weight: 600;
  }
  .row2 {
    display: flex;
    gap: 8px;
  }
  .row2 input {
    flex: 1;
    min-width: 0;
    height: 38px;
    padding: 0 12px;
    border: 1px solid var(--border-strong);
    border-radius: 9px;
    background: var(--surface);
  }
  footer {
    border-top: 1px solid var(--border);
    padding: 9px 16px;
    font-size: 12px;
    color: var(--muted);
    background: var(--bg);
  }
</style>
