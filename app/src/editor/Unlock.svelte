<script lang="ts">
  import { tr } from '../lib/i18n';
  import { onMount } from 'svelte';
  import { api, errText, isCancelled, type AiAsk, type Status, type QuickStatus } from '../lib/api';
  import { onBack } from '../lib/back';
  import Icon from '../lib/Icon.svelte';
  import Logo from '../lib/Logo.svelte';

  // offer: may the Hello / Touch ID / fingerprint prompt come up by itself when this screen appears?
  let { status, offer, ask, waits = '', onDone, onPassword }: { status: Status; offer: boolean; ask: AiAsk | null; waits?: string; onDone: () => void; onPassword: (password: string) => void } = $props();

  let pw = $state('');
  let error = $state('');
  let busy = $state(false);
  let recovery = $state(false);
  let rk = $state('');
  let np1 = $state('');
  let np2 = $state('');
  let input: HTMLInputElement;

  let quick = $state<QuickStatus | null>(null);

  function toPassword() {
    recovery = false;
    error = '';
  }
  onBack(() => {
    if (!recovery) return false;
    toPassword();
    return true;
  });

  onMount(async () => {
    input?.focus();
    quick = await api.quickStatus().catch(() => null);
    if (offer && quick?.enabled && !quick.blocked) unlockQuick();
  });

  /** The window was opened again while locked: offers quick unlock once. */
  export async function offerQuick() {
    if (busy || recovery) return;
    quick = await api.quickStatus().catch(() => null);
    if (quick?.enabled && !quick.blocked) unlockQuick();
  }

  async function unlockQuick() {
    if (busy) return;
    busy = true;
    error = '';
    try {
      await api.unlockQuick();
      onDone();
    } catch (err) {
      const t = errText(err);
      if (!isCancelled(t)) error = t;
      quick = await api.quickStatus().catch(() => null);
      input?.focus();
    } finally {
      busy = false;
    }
  }

  async function unlock(e: Event) {
    e.preventDefault();
    if (!pw || busy) return;
    busy = true;
    error = '';
    try {
      await api.unlock(pw);
      onPassword(pw);
      pw = '';
    } catch (err) {
      error = errText(err);
      pw = '';
      input?.focus();
    } finally {
      busy = false;
    }
  }

  async function useRecovery(e: Event) {
    e.preventDefault();
    error = '';
    if (np1.length < 8) return (error = tr('Az új mesterjelszó legalább 8 karakter legyen.', 'The new master password must be at least 8 characters long.'));
    if (np1 !== np2) return (error = tr('A két jelszó nem egyezik.', 'The two passwords don\'t match.'));
    busy = true;
    try {
      await api.unlockRecovery(rk, np1);
      onPassword(np1);
      rk = np1 = np2 = '';
    } catch (err) {
      error = errText(err);
    } finally {
      busy = false;
    }
  }
</script>

<div class="wrap">
  <div class="box">
    <div class="brand"><h1><Logo size={26} /></h1></div>
    {#if ask}
      <p class="muted ask">{ask.saved ? tr('Feloldás után eldöntheted, mi legyen az eredeti fájlokkal:', 'After unlocking you can decide what should happen to the original files:') : tr(`Egy AI (${ask.client}) fájlt mentene a széfbe. Feloldás után eldöntheted, engeded-e:`, `An AI (${ask.client}) wants to save a file in the vault. After unlocking you can decide about it:`)} <strong>{ask.title}</strong></p>
    {:else if waits}
      <p class="muted ask">{tr('Ez vár arra, hogy feloldd a széfet:', 'This is waiting for you to unlock the vault:')} <strong>{waits}</strong></p>
    {/if}
    {#if !recovery}
      <form onsubmit={unlock}>
        <label class="field"><span>{tr('Mesterjelszó', 'Master password')}</span><input bind:this={input} type="password" bind:value={pw} autocomplete="current-password" disabled={busy} /></label>
        {#if error}<div class="error" role="alert">{error}</div>{/if}
        <button class="btn primary" type="submit" disabled={busy || !pw}>{busy ? tr('Feloldás…', 'Unlocking…') : tr('Feloldás', 'Unlock')}</button>
        {#if quick?.enabled}
          {#if quick.blocked}
            <p class="muted small">{quick.method}: {quick.blocked}</p>
          {:else}
            <button class="btn" type="button" onclick={unlockQuick} disabled={busy}><Icon name="lock" size={15} />{tr('Feloldás', 'Unlock')}: {quick.method}</button>
          {/if}
        {/if}
      </form>
      {#if status.has_recovery}
        <button class="link" onclick={() => ((recovery = true), (error = ''))}>{tr('Elfelejtettem a mesterjelszót – feloldás helyreállító kulccsal', 'I forgot my master password. Unlock with a recovery key')}</button>
      {/if}
      {#if status.sync.signed_in}
        <p class="muted small">{tr('Szinkron', 'Sync')}: {status.sync.email}</p>
      {/if}
    {:else}
      <form onsubmit={useRecovery}>
        <label class="field"><span>{tr('Helyreállító kulcs', 'Recovery key')}</span><input class="mono" bind:value={rk} placeholder="ABCD-EFGH-…" spellcheck="false" /></label>
        <label class="field"><span>{tr('Új mesterjelszó', 'New master password')}</span><input type="password" bind:value={np1} autocomplete="new-password" /></label>
        <label class="field"><span>{tr('Új mesterjelszó még egyszer', 'New master password again')}</span><input type="password" bind:value={np2} autocomplete="new-password" /></label>
        {#if error}<div class="error" role="alert">{error}</div>{/if}
        <div class="actions">
          <button type="button" class="btn" onclick={toPassword}>{tr('Vissza', 'Back')}</button>
          <button class="btn primary" type="submit" disabled={busy}>{busy ? tr('Feloldás…', 'Unlocking…') : tr('Feloldás és új jelszó', 'Unlock and set new password')}</button>
        </div>
      </form>
    {/if}
  </div>
</div>

<style>
  .wrap {
    min-height: 100vh;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 32px;
  }
  .box {
    width: 100%;
    max-width: 400px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 16px;
    padding: 32px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  h1 {
    margin: 0;
    font-size: 24px;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .ask {
    margin: 0;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .link {
    border: 0;
    background: none;
    color: var(--accent-ink);
    padding: 0;
    text-align: left;
    font-size: 13px;
  }
  .link:hover {
    text-decoration: underline;
  }
  .small {
    font-size: 12px;
    margin: 0;
  }
</style>
