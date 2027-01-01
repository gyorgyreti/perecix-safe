<script lang="ts">
  import Dialog from 'perecix-common/Dialog.svelte';
  import { tr } from '../lib/i18n';
  import { api, errText, type AppAsk } from '../lib/api';
  import * as texts from '../lib/apps';
  const { fieldName } = texts, LEVEL = texts.levels(), DAYS = texts.days(), MINUTES = texts.minutes();

  // An app asks to be connected, or to read something from the vault. It can't be left with Escape: the app is waiting.
  let { ask, onAnswered }: { ask: AppAsk; onAnswered: () => void } = $props();

  const every = $derived(ask.why === 'every'), connect = $derived(ask.why === 'connect');
  // svelte-ignore state_referenced_locally
  let fields = $state([...new Set([ask.field, ...ask.had])]);
  // svelte-ignore state_referenced_locally
  let days = $state(connect ? 0 : 90);
  let minutes = $state(0);
  let busy = $state(false);
  let error = $state('');

  const who = $derived(ask.script || ask.who.name);
  const title = $derived(connect ? tr(`Összekötöd ezt az appot: ${ask.who.name}?`, `Connect this app: ${ask.who.name}?`) : tr(`${who}: olvashat a széfből?`, `${who}: may it read from the vault?`));
  const WHY: Partial<Record<AppAsk['why'], string>> = {
    changed: tr('A script megváltozott, mióta engedélyezted. Csak akkor engedd, ha tudsz a változásról.', 'The script has changed since you allowed it. Allow it only if you know about the change.'),
    expired: tr('Az engedélye lejárt.', 'Its permission has expired.'),
    field: tr('Eddig ennek a bejegyzésnek csak más mezőjét olvashatta.', 'Until now it could read only another field of this entry.'),
  };

  async function answer(what: Promise<void>) {
    busy = true;
    error = '';
    try {
      await what;
      onAnswered();
    } catch (e) {
      error = errText(e);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog {title}>
  {#if connect}
    <p class="path">{ask.who.path}</p>
    <p>{LEVEL[ask.who.level]}</p>
    <p>{ask.who.level === 'weak' ? tr('Az összekötéssel még semmit nem olvashat ki.', 'Being connected does not let it read anything yet.') : tr('Az összekötéssel még semmit nem olvashat ki: bejegyzésenként külön kérdezek.', 'Being connected does not let it read anything yet: you will be asked about each entry.')}</p>
    {#if ask.off}<p>{tr('Ezzel a Beállítások › Alkalmazások kapcsolót is bekapcsolod. Más app ettől még nem olvashat semmit.', 'This also turns on Settings › Apps. No other app can read anything because of it.')}</p>{/if}
    <label class="field"><span>{tr('Meddig legyen összekötve?', 'How long should it be connected?')}</span><select class="input" bind:value={days} disabled={busy}>{#each DAYS as [n, text]}<option value={n}>{text}</option>{/each}</select></label>
  {:else}
    {#if WHY[ask.why]}<p class="warn">{WHY[ask.why]}</p>{/if}
    <dl>
      <dt>{tr('App', 'App')}</dt><dd>{ask.who.name}<span class="path">{ask.who.path}</span></dd>
      {#if ask.script}<dt>Script</dt><dd>{ask.script}</dd>{/if}
      <dt>{tr('Bejegyzés', 'Entry')}</dt><dd>{ask.title}</dd>
      <dt>{tr('Ezt kéri', 'It asks for')}</dt><dd>{fieldName(ask.field)}{ask.keys ? tr(' (kulcs)', ' (key)') : ''}</dd>
    </dl>
    {#if every}
      <label class="field"><span>{tr('Meddig ne kérdezzek újra?', 'How long should I not ask again?')}</span><select class="input" bind:value={minutes} disabled={busy}>{#each MINUTES as [n, text]}<option value={n}>{text}</option>{/each}</select></label>
      {#if minutes > 0}<p class="small">{tr('Ha a széf közben zárol, az engedély is megszűnik.', 'If the vault is locked meanwhile, the permission ends too.')}</p>{/if}
    {:else}
      {#if ask.fields.length > 1}
        <fieldset disabled={busy}>
          <legend>{tr('Mit olvashat belőle?', 'What may it read of it?')}</legend>
          {#each ask.fields as f}<label><input type="checkbox" value={f} bind:group={fields} disabled={f === ask.field} />{fieldName(f)}</label>{/each}
        </fieldset>
      {/if}
      <label class="field"><span>{tr('Meddig érvényes?', 'How long is it valid?')}</span><select class="input" bind:value={days} disabled={busy}>{#each DAYS as [n, text]}<option value={n}>{text}</option>{/each}</select></label>
      <p class="small">{tr('Eddig kérdés nélkül olvashatja, amíg a széf fel van oldva. Amit megkapott, azt már ismeri: csak olyannak engedd, amiben megbízol.', 'Until then it can read this without a question while the vault is unlocked. What it has got, it knows: allow it only for what you trust.')}</p>
    {/if}
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#snippet buttons()}
    <!-- What opens over the user's work must not be answered by a key meant for something else. -->
    <!-- svelte-ignore a11y_autofocus -->
    <button class="btn" autofocus onclick={() => answer(api.appsDecline(ask.id))} disabled={busy}>{tr('Elutasítás', 'Decline')}</button>
    <button class="btn primary" onclick={() => answer(api.appsAllow(ask.id, fields, days, minutes))} disabled={busy}>{connect ? tr('Összekötés', 'Connect') : tr('Engedélyezés', 'Allow')}</button>
  {/snippet}
</Dialog>

<style>
  p {
    margin: 0 0 12px;
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 14px;
    margin: 0 0 14px;
  }
  dd {
    margin: 0;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .path {
    display: block;
    color: var(--muted);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  fieldset {
    margin: 0 0 14px;
    padding: 0;
    border: 0;
  }
  legend {
    margin-bottom: 6px;
    padding: 0;
  }
  fieldset label {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 0;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .input {
    color: var(--text);
  }
  .small {
    margin: 10px 0 0;
    font-size: 13px;
  }
  .warn {
    color: var(--text);
    font-weight: 600;
  }
  .error {
    margin: 12px 0 0;
  }
</style>
