<script lang="ts">
  import EmptyState from 'perecix-common/EmptyState.svelte';
  import { tr } from '../lib/i18n';
  import { api, errText, colorFor, initial, type Summary } from '../lib/api';
  import Icon from '../lib/Icon.svelte';

  let { view, selected, onSelect, onNew }: { view: string; selected: string | null; onSelect: (id: string) => void; onNew: () => void } = $props();

  let items = $state<Summary[]>([]);
  let query = $state('');
  let error = $state('');
  let dragId = $state<string | null>(null);
  let overId = $state<string | null>(null);
  let sort = $state<'manual' | 'alpha' | 'recent'>('manual');

  const reorderable = $derived(view === 'tab' && sort === 'manual' && !query);
  const title = $derived(
    view === 'keys' ? tr('Kulcsok', 'Keys') : view === 'favorites' ? tr('Kedvencek', 'Favorites') : view === 'tab' ? tr('A fülön', 'On the tab') : view.startsWith('tag:') ? `#${view.slice(4)}` : tr('Jelszavak', 'Passwords'),
  );

  // Searching from the passwords (the start page) goes through the whole vault, the keys too.
  const searchLabel = $derived(view === 'passwords' ? tr('Keresés a széfben', 'Search the vault') : tr(`Keresés: ${title.toLowerCase()}`, `Search: ${title.toLowerCase()}`));
  // Where both kinds are listed, the keys come last, under a heading of their own.
  const firstKey = $derived(view === 'keys' ? -1 : items.findIndex((i) => i.kind === 'keys'));

  async function load() {
    try {
      items = await api.list(view, query);
      if (view === 'tab') sort = (await api.getShared()).tab_sort;
      error = '';
    } catch (e) {
      error = errText(e);
    }
  }

  $effect(() => {
    void query;
    load();
  });

  async function drop(target: string) {
    if (!dragId || dragId === target) return;
    const ids = items.map((i) => i.id);
    const from = ids.indexOf(dragId);
    const to = ids.indexOf(target);
    ids.splice(to, 0, ids.splice(from, 1)[0]);
    items = ids.map((id) => items.find((i) => i.id === id)!);
    dragId = overId = null;
    await api.setTabOrder(ids);
  }

</script>

<section aria-label={title}>
  <div class="top">
    <input class="input" type="search" bind:value={query} placeholder={searchLabel} aria-label={tr('Keresés', 'Search')} spellcheck="false" />
    <button class="btn primary" aria-label={tr('Új bejegyzés', 'New entry')} title={tr('Új bejegyzés', 'New entry')} onclick={onNew}><Icon name="plus" size={18} stroke={2.4} /></button>
  </div>
  {#if view === 'tab'}
    <div class="hint">{reorderable ? tr('Húzd a sorokat a fülön mutatott sorrendhez.', 'Drag the rows to set their order on the tab.') : sort === 'alpha' ? tr('Sorrend: betűrendben (Beállítások › Fül és panel)', 'Order: alphabetical (Settings › Tab and panel)') : sort === 'recent' ? tr('Sorrend: legutóbb használt elöl', 'Order: most recently used first') : tr('Keresés közben a sorrend nem módosítható.', 'The order can\'t be changed while searching.')}</div>
  {/if}
  {#if error}<div class="error pad">{error}</div>{/if}
  <div class="items" role="listbox" aria-label={title}>
    {#each items as it, i (it.id)}
      {#if i === firstKey}<div class="kind" role="presentation">{tr('Kulcsok', 'Keys')}</div>{/if}
      <div
        class="item"
        class:active={it.id === selected}
        class:over={overId === it.id && dragId !== it.id}
        role="option"
        aria-selected={it.id === selected}
        tabindex="0"
        draggable={reorderable}
        ondragstart={() => (dragId = it.id)}
        ondragover={(e) => {
          if (reorderable) {
            e.preventDefault();
            overId = it.id;
          }
        }}
        ondragend={() => (dragId = overId = null)}
        ondrop={() => drop(it.id)}
        onclick={() => onSelect(it.id)}
        onkeydown={(e) => e.key === 'Enter' && onSelect(it.id)}
      >
        {#if reorderable}<span class="grip"><Icon name="drag" size={14} /></span>{/if}
        <div class="avatar" style="width:32px;height:32px;background:{colorFor(it.title, it.color)}">{initial(it.title)}</div>
        <div class="txt">
          <div class="t">{it.title}{#if it.favorite}<span class="star"><Icon name="star" size={12} fill /></span>{/if}</div>
          <div class="u">{it.kind === 'keys' ? it.key_names.join(', ') || tr('Kulcsok', 'Keys') : it.username || it.url || ' '}</div>
        </div>
        {#if it.on_tab && view !== 'tab'}<span class="tabmark" title={tr('A fülön látszik', 'Shown on the tab')}><Icon name="tab" size={14} /></span>{/if}
      </div>
    {:else}
      <EmptyState text={query ? tr('Nincs találat.', 'No results.') : view === 'tab' ? tr('Még nincs bejegyzés a fülön.', 'No entries on the tab yet.') : view === 'keys' ? tr('Még nincs kulcs a széfben.', 'No keys in the vault yet.') : view === 'passwords' ? tr('Még nincs jelszó a széfben.', 'No passwords in the vault yet.') : tr('Még nincs bejegyzés.', 'No entries yet.')} />
    {/each}
  </div>
</section>

<style>
  section {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  .top {
    padding: 14px;
    display: flex;
    gap: 8px;
    border-bottom: 1px solid var(--border);
  }
  .top .input {
    flex: 1;
    height: 36px;
  }
  .hint {
    font-size: 12px;
    color: var(--muted);
    padding: 10px 16px 4px;
  }
  .pad {
    padding: 8px 16px;
  }
  .items {
    overflow-y: auto;
    flex: 1;
  }
  .kind {
    padding: 14px 16px 6px;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }
  .item {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 16px;
    border-left: 3px solid transparent;
    cursor: pointer;
  }
  .item:hover {
    background: var(--surface-2);
  }
  .item.active {
    background: var(--accent-softer);
    border-left-color: var(--accent-line);
  }
  .item.over {
    box-shadow: inset 0 2px 0 var(--accent-line);
  }
  .grip {
    color: var(--faint);
    display: flex;
    cursor: grab;
  }
  .txt {
    flex: 1;
    min-width: 0;
  }
  .t {
    font-weight: 500;
    display: flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .star {
    color: #b45309;
    display: flex;
  }
  .u {
    font-size: 12.5px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tabmark {
    color: var(--accent-ink);
    display: flex;
  }
</style>
