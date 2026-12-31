<script lang="ts">
  import Dialog from 'perecix-common/Dialog.svelte';
  import { tr } from '../lib/i18n';
  import { api, errText, type AiAsk } from '../lib/api';

  // An AI asks for files to be saved (MCP); after saving, the question is what should happen to the originals.
  // It can't be left with Escape: the AI is waiting for the answer.
  let { ask, onAnswered }: { ask: AiAsk; onAnswered: () => void } = $props();

  // svelte-ignore state_referenced_locally
  let title = $state(ask.title);
  let busy = $state(false);
  let error = $state('');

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

  const size = (n: number) => (n < 1024 ? `${n} B` : `${Math.round(n / 1024)} KB`);
  const many = $derived(ask.files.length > 1);
</script>

{#snippet files()}
  <ul>
    {#each ask.files as f}<li><strong>{f.name}</strong> <span class="nowrap">({size(f.size)})</span><br /><span class="path">{f.path}</span></li>{/each}
  </ul>
{/snippet}

{#if !ask.saved}
  <Dialog title={many ? tr('Egy AI fájlokat mentene a széfbe', 'An AI wants to save files in the vault') : tr('Egy AI egy fájlt mentene a széfbe', 'An AI wants to save a file in the vault')}>
    <p>{tr('Aki kéri:', 'Who asks:')} <strong>{ask.client}</strong></p>
    {@render files()}
    <label class="field"><span>{tr('Az új bejegyzés neve', 'Name of the new entry')}</span><input class="input" bind:value={title} maxlength="100" disabled={busy} /></label>
    <p class="small">{tr('A tartalmat a Perecix Safe olvassa be, és nem adja tovább az AI-nak. A bejegyzés a Kulcsok közé kerül.', 'Perecix Safe reads the content itself and does not pass it on to the AI. The entry goes among the Keys.')}</p>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#snippet buttons()}
      <button class="btn" onclick={() => answer(api.aiDecline(ask.id))} disabled={busy}>{tr('Elutasítás', 'Decline')}</button>
      <button class="btn primary" onclick={() => answer(api.aiSave(ask.id, title))} disabled={busy || !title.trim()}>{busy ? tr('Mentés…', 'Saving…') : tr('Mentés a széfbe', 'Save in the vault')}</button>
    {/snippet}
  </Dialog>
{:else}
  <Dialog title={many ? tr('Elmentve. Töröljem az eredeti fájlokat?', 'Saved. Delete the original files?') : tr('Elmentve. Töröljem az eredeti fájlt?', 'Saved. Delete the original file?')}>
    <p>{tr('A széfben:', 'In the vault:')} <strong>{ask.title}</strong></p>
    {@render files()}
    <p class="small">{tr('A törlés végleges, nem a Lomtárba kerül. Előtte a Perecix Safe visszaolvassa a széfet a lemezről, és csak azt törli, ami bájtra pontosan benne van.', 'Deleting is permanent, it does not go to the Recycle Bin. Before that Perecix Safe reads the vault back from the disk, and deletes only what is in it byte for byte.')}</p>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#snippet buttons()}
      <button class="btn danger" onclick={() => answer(api.aiOriginals(ask.id, true))} disabled={busy}>{many ? tr('Eredetiek törlése', 'Delete the originals') : tr('Eredeti törlése', 'Delete the original')}</button>
      <!-- The place of the button before: a second click there must not delete anything. -->
      <!-- svelte-ignore a11y_autofocus -->
      <button class="btn primary" autofocus onclick={() => answer(api.aiOriginals(ask.id, false))} disabled={busy}>{many ? tr('Megtartom őket', 'Keep them') : tr('Megtartom', 'Keep it')}</button>
    {/snippet}
  </Dialog>
{/if}

<style>
  p {
    margin: 0 0 12px;
  }
  ul {
    margin: 0 0 14px;
    padding: 0;
    list-style: none;
    max-height: 200px;
    overflow: auto;
  }
  li + li {
    margin-top: 8px;
  }
  strong {
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .input {
    color: var(--text);
  }
  .path {
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .nowrap {
    white-space: nowrap;
  }
  .small {
    margin: 12px 0 0;
    font-size: 13px;
  }
  .error {
    margin: 12px 0 0;
  }
</style>
