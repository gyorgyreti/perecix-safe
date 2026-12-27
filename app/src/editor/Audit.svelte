<script lang="ts">
  import SettingsBlock from 'perecix-common/SettingsBlock.svelte';
  import SettingsCard from 'perecix-common/SettingsCard.svelte';
  import SettingsPage from 'perecix-common/SettingsPage.svelte';
  import SettingsRow from 'perecix-common/SettingsRow.svelte';
  import { tr, locale } from '../lib/i18n';
  import { onMount } from 'svelte';
  import { api, errText, type Finding, type Breach } from '../lib/api';
  import Icon from '../lib/Icon.svelte';

  let { narrow, onOpen }: { narrow: boolean; onOpen: (id: string) => void } = $props();

  let findings = $state<Finding[]>([]);
  let breaches = $state<Breach[] | null>(null);
  let checking = $state(false);
  let error = $state('');

  const LABEL: Record<string, string> = { weak: tr('Gyenge jelszó', 'Weak password'), reused: tr('Ismételten használt', 'Reused'), old: tr('Régi jelszó', 'Old password'), expired: tr('Lejárt', 'Expired'), expiring: tr('Hamarosan lejár', 'Expires soon') };

  onMount(async () => {
    try {
      findings = await api.audit();
    } catch (e) {
      error = errText(e);
    }
  });

  async function check() {
    checking = true;
    error = '';
    try {
      breaches = await api.breaches();
    } catch (e) {
      error = errText(e);
    } finally {
      checking = false;
    }
  }

  const groups = $derived(['weak', 'reused', 'old', 'expired', 'expiring'].map((k) => ({ k, items: findings.filter((f) => f.kind === k) })).filter((g) => g.items.length));
</script>

<SettingsPage title={tr('Biztonsági ellenőrzés', 'Security check')} compact={narrow}>
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  <SettingsCard>
    <SettingsRow text={tr('Kiszivárgott jelszavak', 'Leaked passwords')} hint={tr('A Have I Been Pwned adatbázisa alapján. A jelszavak nem hagyják el a gépet: csak a hash-ük első 5 karaktere megy ki.', 'Based on the Have I Been Pwned database. Your passwords never leave this computer: only the first 5 characters of their hashes are sent.')} buttons>
      <button class="btn primary" onclick={check} disabled={checking}>{checking ? tr('Ellenőrzés…', 'Checking…') : tr('Ellenőrzés most', 'Check now')}</button>
    </SettingsRow>
    {#if breaches?.length === 0}
      <SettingsBlock><p class="ok"><Icon name="check" />{tr('Egyik jelszavad sem szerepel ismert adatszivárgásban.', 'None of your passwords appear in a known data breach.')}</p></SettingsBlock>
    {/if}
    {#each breaches ?? [] as b}
      <button class="row" onclick={() => onOpen(b.entry_id)}><strong>{b.title}</strong><span class="bad">{tr(`${b.count.toLocaleString(locale)} szivárgásban szerepel – cseréld le`, `Seen ${b.count.toLocaleString(locale)} times in data breaches – change it`)}</span></button>
    {/each}
  </SettingsCard>

  {#if groups.length === 0}
    <SettingsCard><SettingsBlock><p class="ok"><Icon name="check" />{tr('Nincs gyenge, ismételten használt, régi vagy lejárt jelszó.', 'No weak, reused, old or expired passwords.')}</p></SettingsBlock></SettingsCard>
  {/if}
  {#each groups as g}
    <SettingsCard title="{LABEL[g.k]} ({g.items.length})">
      {#each g.items as f}
        <button class="row" onclick={() => onOpen(f.entry_id)}><strong>{f.title}</strong><span class="muted">{f.detail}</span></button>
      {/each}
    </SettingsCard>
  {/each}
</SettingsPage>

<style>
  .row {
    display: flex;
    gap: 12px;
    align-items: baseline;
    justify-content: space-between;
    width: 100%;
    min-height: 44px;
    padding: 12px 16px;
    border: 0;
    border-radius: 11px;
    background: none;
    text-align: left;
  }
  .row:not(:first-child) {
    border-top: 1px solid var(--border);
    border-radius: 0;
  }
  .row:hover {
    background: var(--surface-2);
  }
  .ok {
    display: flex;
    gap: 8px;
    align-items: center;
    color: var(--ok-ink);
    font-weight: 600;
  }
  .bad {
    color: var(--danger);
    font-weight: 600;
    font-size: 13px;
  }
</style>
