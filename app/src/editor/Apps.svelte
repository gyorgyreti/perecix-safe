<script lang="ts">
  import { onMount } from 'svelte';
  import SettingsBlock from 'perecix-common/SettingsBlock.svelte';
  import SettingsCard from 'perecix-common/SettingsCard.svelte';
  import SettingsRow from 'perecix-common/SettingsRow.svelte';
  import { tr, locale } from '../lib/i18n';
  import { api, errText, on, type AppsInfo, type LocalSettings } from '../lib/api';
  import { levels, fieldName } from '../lib/apps';
  const LEVEL = levels();

  // Settings › Apps: which programs of this computer may read from the vault, what, until when, and what they have read.
  let { s = $bindable(), commit }: { s: LocalSettings; commit: () => void } = $props();

  let info = $state<AppsInfo | null>(null);
  let error = $state('');
  let more = $state(false);

  async function load() {
    try {
      info = await api.appsList();
    } catch (e) {
      error = errText(e);
    }
  }
  async function revoke(key: string, grant?: string) {
    error = '';
    try {
      await api.appsRevoke(key, grant);
    } catch (e) {
      error = errText(e);
    }
    load();
  }
  onMount(() => {
    load();
    const sub = on('apps-changed', load);
    return () => void sub.then((u) => u());
  });

  const day = (t: number) => new Date(t).toLocaleDateString(locale, { dateStyle: 'medium' });
  const time = (t: number) => new Date(t).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' });
  function ends(t: number) {
    if (!t) return tr('nem jár le', 'does not expire');
    const left = Math.ceil((t - Date.now()) / 86_400_000);
    return left <= 0 ? tr('lejárt', 'has expired') : left <= 7 ? tr(`${left} nap múlva lejár`, left === 1 ? 'expires in 1 day' : `expires in ${left} days`) : tr(`lejár: ${day(t)}`, `expires on ${day(t)}`);
  }
  const used = (t: number) => (t ? tr(`utoljára olvasta: ${time(t)}`, `last read: ${time(t)}`) : tr('még nem olvasta', 'not read yet'));
  const entry = (id: string) => info?.titles[id] ?? tr('(törölt bejegyzés)', '(deleted entry)');
  const uses = $derived(info ? (more ? info.uses : info.uses.slice(0, 10)) : []);
</script>

<SettingsCard hint={tr('Egy másik app, például a Perecix Scripts, elkérhet egy jelszót vagy tokent a széfből, ha összekötöd. Csak erről a gépről, és csak amíg a széf fel van oldva.', 'Another app, such as Perecix Scripts, can ask for a password or a token from the vault if you connect it. Only from this computer, and only while the vault is unlocked.')}>
  <SettingsRow text={tr('Összekötött appok olvashatnak a széfből', 'Connected apps can read from the vault')} hint={tr('Hogy melyik app kér, azt a rendszer mondja meg, nem az app. Egy új appról mindig megkérdezlek.', 'The system tells which app asks, not the app itself. You are always asked about a new app.')}><input type="checkbox" bind:checked={s.apps_enabled} onchange={commit} /></SettingsRow>
</SettingsCard>
{#if error}<p class="error" role="alert">{error}</p>{/if}

{#if info}
  {#each info.apps as a (a.key)}
    <SettingsCard title={a.name}>
      <SettingsRow text={a.path} hint={`${LEVEL[a.level]} ${tr('Összekötve', 'Connected')}: ${day(a.connected)}, ${ends(a.expires)}, ${used(a.last_used)}.`} buttons><button class="btn danger" onclick={() => revoke(a.key)}>{tr('Leválasztás', 'Disconnect')}</button></SettingsRow>
      {#each info.grants.filter((g) => g.app === a.key) as g (g.id)}
        <SettingsRow text={g.script ? `${g.script.name} → ${entry(g.entry)}` : entry(g.entry)} hint={`${g.fields.map(fieldName).join(', ')} · ${ends(g.expires)} · ${used(g.last_used)}`} buttons><button class="btn" onclick={() => revoke(a.key, g.id)}>{tr('Visszavonás', 'Revoke')}</button></SettingsRow>
      {/each}
      {#each info.passes.filter((p) => p.app === a.key) as p}
        <SettingsRow text={entry(p.entry)} hint={`${fieldName(p.field)} · ${p.left === null ? tr('amíg a széf le nem zár', 'until the vault is locked') : tr(`még ${Math.ceil(p.left / 60)} percig`, `for ${Math.ceil(p.left / 60)} more minutes`)}`} buttons><button class="btn" onclick={() => revoke(a.key, '')}>{tr('Visszavonás', 'Revoke')}</button></SettingsRow>
      {/each}
    </SettingsCard>
  {:else}
    {#if s.apps_enabled}<SettingsCard><SettingsBlock><p class="muted">{tr('Még nincs összekötött app. A Perecix Scriptset a saját beállításaiból is összekötheted. Amikor egy app először kér valamit, itt a Safe-ben döntesz róla.', 'No app is connected yet. You can connect Perecix Scripts from its own settings. When an app asks for something for the first time, you decide about it here in the Safe.')}</p></SettingsBlock></SettingsCard>{/if}
  {/each}

  {#if info.uses.length}
    <SettingsCard title={tr('Mit olvastak ki?', 'What was read?')}>
      <SettingsBlock>
        <ul>
          {#each uses as u}<li><span class="muted">{time(u.at)}</span> <strong>{u.script || u.app}</strong>: {u.entry}, {fieldName(u.field)}</li>{/each}
        </ul>
        {#if info.uses.length > 10}<button class="btn" onclick={() => (more = !more)}>{more ? tr('Kevesebb', 'Less') : tr(`Mind (${info.uses.length})`, `All (${info.uses.length})`)}</button>{/if}
      </SettingsBlock>
    </SettingsCard>
  {/if}
{/if}

<style>
  ul {
    margin: 0 0 8px;
    padding: 0;
    list-style: none;
    font-size: 13px;
  }
  li {
    padding: 4px 0;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
  }
</style>
