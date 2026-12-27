<script lang="ts">
  import { tr } from '../lib/i18n';
  import AppWindow from 'perecix-common/AppWindow.svelte';
  import EmptyState from 'perecix-common/EmptyState.svelte';
  import MessageBar from 'perecix-common/MessageBar.svelte';
  import NavItem from 'perecix-common/NavItem.svelte';
  import NavStatus from 'perecix-common/NavStatus.svelte';
  import NavTitle from 'perecix-common/NavTitle.svelte';
  import { onMount } from 'svelte';
  import { api, on, fmtAgo, isMobile, type Status, type Counts } from '../lib/api';
  import { onBack, stepBack } from '../lib/back';
  import Icon from '../lib/Icon.svelte';
  import Logo from '../lib/Logo.svelte';
  import EntryList from './EntryList.svelte';
  import EntryDetail from './EntryDetail.svelte';
  import EntryForm from './EntryForm.svelte';
  import Audit from './Audit.svelte';
  import GeneratorPage from './GeneratorPage.svelte';
  import Settings from './Settings.svelte';
  import UpdateBar from './UpdateBar.svelte';
  import BubbleOffer from './BubbleOffer.svelte';

  // asking: another question is open, so the floating padlock is not offered yet.
  let { status, asking = false, route = $bindable('') }: { status: Status; asking?: boolean; route?: string } = $props();

  // On a narrow screen (phone) the navigation slides in as a drawer, and the list and the details
  // are shown one after the other, not side by side.
  const mq = matchMedia('(max-width: 760px)');
  let narrow = $state(mq.matches);
  let drawer = $state(false);
  onMount(() => {
    const f = () => (narrow = mq.matches);
    mq.addEventListener('change', f);
    return () => mq.removeEventListener('change', f);
  });
  function back() {
    if (editing) editing = null;
    else {
      selected = null;
      if (fromAudit) route = 'audit';
      fromAudit = false;
    }
    newUrl = '';
  }
  // The phone's Back: one step at a time, to the list of passwords.
  onBack(() => {
    if (drawer) drawer = false;
    else if (isList && (editing || selected)) back();
    else if (route && route !== 'passwords') go('passwords');
    else return false;
    return true;
  });

  let counts = $state<Counts | null>(null);
  let selected = $state<string | null>(null);
  let fromAudit = false; // the open entry was opened from the security check, so Back leads there
  let editing = $state<string | null>(null); // entry identifier or 'new'
  let listKey = $state(0);
  // From the browser extension: "new:<address>" a new entry for the page, "entry:<id>" an entry.
  let newUrl = $state('');
  $effect(() => {
    if (route.startsWith('new:')) {
      newUrl = route.slice(4);
      route = 'passwords';
      selected = null;
      editing = 'new';
    } else if (route.startsWith('entry:')) {
      const id = route.slice(6);
      route = 'passwords';
      showEntry(id);
    }
  });
  let rekeyPw = $state('');
  let rekeyErr = $state('');
  let rekeyBusy = $state(false);

  async function rekey(e: Event) {
    e.preventDefault();
    rekeyBusy = true;
    rekeyErr = '';
    try {
      await api.syncAdoptPassword(rekeyPw);
      rekeyPw = '';
    } catch (err) {
      rekeyErr = String(err);
    } finally {
      rekeyBusy = false;
    }
  }

  const view = $derived(isListRoute(route) ? route || 'passwords' : '');
  const isList = $derived(!route || route === 'passwords' || route === 'keys' || route === 'favorites' || route === 'tab' || route.startsWith('tag:'));

  async function refreshCounts() {
    try {
      counts = await api.counts();
    } catch {
      counts = null;
    }
  }

  function go(r: string) {
    drawer = false;
    fromAudit = false;
    route = r;
    editing = null;
    if (!isListRoute(r)) selected = null;
  }
  function isListRoute(r: string) {
    return !r || r === 'passwords' || r === 'keys' || r === 'favorites' || r === 'tab' || r.startsWith('tag:');
  }

  function openEntry(id: string) {
    route = route && isListRoute(route) ? route : 'passwords';
    selected = id;
    editing = null;
    fromAudit = false;
  }

  // An entry not picked from the list on screen (just saved, or from elsewhere): the list goes to its kind.
  async function showEntry(id: string) {
    openEntry(id);
    const kind = (await api.get(id).catch(() => null))?.kind;
    if (kind === undefined || selected !== id || (view !== 'passwords' && view !== 'keys')) return;
    route = kind === 'keys' ? 'keys' : 'passwords';
  }

  onMount(() => {
    refreshCounts();
    const subs = [
      on('vault-changed', () => {
        refreshCounts();
        listKey++;
      }),
    ];
    return () => subs.forEach((p) => p.then((u) => u()));
  });

  const title = $derived(
    isList && editing
      ? editing === 'new' ? tr('Új bejegyzés', 'New entry') : tr('Szerkesztés', 'Edit')
      : route === 'audit'
        ? tr('Biztonsági ellenőrzés', 'Security check')
        : route === 'generator'
          ? tr('Jelszógenerátor', 'Password generator')
          : route.startsWith('settings')
            ? tr('Beállítások', 'Settings')
            : view === 'keys'
              ? tr('Kulcsok', 'Keys')
            : view === 'favorites'
              ? tr('Kedvencek', 'Favorites')
              : view === 'tab'
                ? tr('A fülön', 'On the tab')
                : view.startsWith('tag:')
                  ? `#${view.slice(4)}`
                  : tr('Jelszavak', 'Passwords'),
  );

  const syncText = $derived(
    !status.sync.signed_in
      ? tr('Szinkron kikapcsolva', 'Sync is off')
      : status.sync.state === 'syncing'
        ? tr('Szinkronizálás…', 'Syncing…')
        : status.sync.state === 'rekey'
          ? tr('Új mesterjelszó szükséges', 'New master password needed')
          : status.sync.state === 'error' || status.sync.state === 'conflict'
          ? tr('Szinkronhiba – részletek a beállításokban', 'Sync error – see settings for details')
          : tr(`Szinkronizálva ${fmtAgo(status.sync.last_sync)} · Google`, `Synced ${fmtAgo(status.sync.last_sync)} · Google`),
  );
</script>

{#snippet entries()}
  {#key listKey}
    <EntryList {view} {selected} onSelect={openEntry} onNew={() => ((newUrl = ''), (editing = 'new'), (selected = null))} />
  {/key}
{/snippet}

<AppWindow navLabel={tr('Nézetek', 'Views')} list={isList ? entries : undefined} {narrow} chosen={!!(editing || selected)} bind:open={drawer} closeLabel={tr('Menü bezárása', 'Close menu')}>
  {#snippet bar()}
    {#if isList && (editing || selected)}
      <button class="icon-btn" aria-label={tr('Vissza', 'Back')} onclick={stepBack}><Icon name="back" size={20} /></button>
    {:else}
      <button class="icon-btn" aria-label={tr('Menü', 'Menu')} onclick={() => (drawer = true)}><Icon name="menu" size={20} /></button>
    {/if}
    <b>{title}</b>
    <button class="icon-btn" aria-label={tr('Zárolás', 'Lock')} onclick={() => api.lock()}><Icon name="lock" size={18} /></button>
  {/snippet}
  {#snippet logo()}<Logo />{/snippet}
  {#snippet nav()}
    <NavItem text={tr('Jelszavak', 'Passwords')} count={counts?.passwords} active={view === 'passwords'} onclick={() => go('passwords')}>{#snippet icon()}<Icon name="grid" />{/snippet}</NavItem>
    <NavItem text={tr('Kulcsok', 'Keys')} count={counts?.keys} active={view === 'keys'} onclick={() => go('keys')}>{#snippet icon()}<Icon name="key" />{/snippet}</NavItem>
    <NavItem text={tr('Kedvencek', 'Favorites')} count={counts?.favorites} active={view === 'favorites'} onclick={() => go('favorites')}>{#snippet icon()}<Icon name="star" />{/snippet}</NavItem>
    <NavItem text={tr('A fülön', 'On the tab')} count={counts?.tab} active={view === 'tab'} onclick={() => go('tab')}>{#snippet icon()}<Icon name="tab" />{/snippet}</NavItem>
    {#if counts?.tags.length}
      <NavTitle text={tr('Címkék', 'Tags')} />
      {#each counts.tags as [t, n]}
        <NavItem text="#{t}" count={n} active={view === `tag:${t}`} onclick={() => go(`tag:${t}`)}>{#snippet icon()}<Icon name="tag" />{/snippet}</NavItem>
      {/each}
    {/if}
    <NavTitle text={tr('Eszközök', 'Tools')} />
    <NavItem text={tr('Biztonsági ellenőrzés', 'Security check')} count={counts?.findings || ''} warn active={route === 'audit'} onclick={() => go('audit')}>{#snippet icon()}<Icon name="shield" />{/snippet}</NavItem>
    <NavItem text={tr('Jelszógenerátor', 'Password generator')} active={route === 'generator'} onclick={() => go('generator')}>{#snippet icon()}<Icon name="dice" />{/snippet}</NavItem>
  {/snippet}
  {#snippet foot()}
    <NavStatus text={syncText} title={status.sync.error || undefined}>{#snippet icon()}<Icon name="cloud" size={14} />{/snippet}</NavStatus>
    <NavItem text={tr('Beállítások', 'Settings')} active={route.startsWith('settings')} onclick={() => go('settings')}>{#snippet icon()}<Icon name="settings" />{/snippet}</NavItem>
    <NavItem text={tr('Zárolás', 'Lock')} onclick={() => api.lock()}>{#snippet icon()}<Icon name="lock" />{/snippet}</NavItem>
  {/snippet}
  {#snippet messages()}
    <UpdateBar />
    {#if status.sync.state === 'rekey'}
      <form onsubmit={rekey}>
        <MessageBar kind="warn">
          <strong>{tr('A mesterjelszó egy másik gépen megváltozott.', 'The master password was changed on another device.')}</strong>
          {tr('Add meg az új mesterjelszót a szinkron folytatásához. Az itteni, még fel nem töltött változások megmaradnak.', 'Enter the new master password to continue syncing. Changes made here that are not uploaded yet are kept.')}
          <span class="new">
            <input class="input" type="password" bind:value={rekeyPw} placeholder={tr('Új mesterjelszó', 'New master password')} aria-label={tr('Új mesterjelszó', 'New master password')} autocomplete="current-password" />
            <button class="btn primary" disabled={rekeyBusy || !rekeyPw}>{rekeyBusy ? tr('Folyamatban…', 'In progress…') : tr('Folytatás', 'Continue')}</button>
          </span>
          {#if rekeyErr}<span class="error" role="alert">{rekeyErr}</span>{/if}
        </MessageBar>
      </form>
    {/if}
    {#if isMobile && !asking && isList && !editing && !selected}<BubbleOffer />{/if}
  {/snippet}

  {#if isList}
    {#if editing}
      {#key editing + newUrl}
        <EntryForm
          id={editing === 'new' ? null : editing}
          url={editing === 'new' ? newUrl : ''}
          newKind={view === 'keys' ? 'keys' : ''}
          onSaved={(id) => ((newUrl = ''), showEntry(id))}
          onCancel={() => ((editing = null), (newUrl = ''))}
        />
      {/key}
    {:else if selected}
      {#key selected + listKey}
        <EntryDetail id={selected} onEdit={() => (editing = selected)} onGone={() => (selected = null)} />
      {/key}
    {:else}
      <EmptyState text={tr('Válassz egy bejegyzést, vagy hozz létre újat.', 'Select an entry or create a new one.')}>
        {#snippet buttons()}<button class="btn primary" onclick={() => (editing = 'new')}><Icon name="plus" />{tr('Új bejegyzés', 'New entry')}</button>{/snippet}
      </EmptyState>
    {/if}
  {:else if route === 'audit'}
    <Audit {narrow} onOpen={(id) => (showEntry(id), (fromAudit = true))} />
  {:else if route === 'generator'}
    <GeneratorPage {narrow} />
  {:else}
    <Settings {status} {narrow} page={route.split('/')[1] || 'general'} onPage={(p) => (route = `settings/${p}`)} />
  {/if}
</AppWindow>

<style>
  .new {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 8px 0 4px;
  }
</style>
