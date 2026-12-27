<script lang="ts">
  import Dialog from 'perecix-common/Dialog.svelte';
  import { tr } from '../lib/i18n';
  import { api, errText, isCancelled } from '../lib/api';
  import { onBack } from '../lib/back';
  import { declineQuickOffer } from '../lib/quick-offer';

  // Right after the master password was typed, so it does not have to be typed again to turn quick unlock on.
  let { password, method, onClose }: { password: string; method: string; onClose: () => void } = $props();

  let busy = $state(false);
  let error = $state('');

  const title = $derived(
    method === 'Windows Hello'
      ? tr('Legközelebb Windows Hellóval oldod fel?', 'Unlock with Windows Hello next time?')
      : method === 'Touch ID'
        ? tr('Legközelebb Touch ID-val oldod fel?', 'Unlock with Touch ID next time?')
        : tr('Legközelebb ujjlenyomattal oldod fel?', 'Unlock with your fingerprint next time?'),
  );

  onBack(() => {
    if (!busy) onClose();
    return true;
  });

  async function turnOn() {
    busy = true;
    error = '';
    try {
      await api.quickEnable(password);
      onClose();
    } catch (e) {
      const t = errText(e);
      if (!isCancelled(t)) error = t;
    } finally {
      busy = false;
    }
  }

  function notNow() {
    declineQuickOffer();
    onClose();
  }
</script>

<Dialog {title} onclose={() => !busy && onClose()}>
  {tr('Ezen az eszközön nem kell mindig beírnod a mesterjelszót, csak időnként, hogy el ne felejtsd. Később a Beállítások › Biztonság alatt be- és kikapcsolhatod.', 'You won\'t have to type the master password on this device every time, only now and then, so that you don\'t forget it. You can turn this on and off later under Settings › Security.')}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#snippet buttons()}
    <button class="btn" onclick={notNow} disabled={busy}>{tr('Most nem', 'Not now')}</button>
    <button class="btn primary" onclick={turnOn} disabled={busy}>{busy ? tr('Várakozás…', 'Waiting…') : tr('Bekapcsolás', 'Turn on')}</button>
  {/snippet}
</Dialog>

<style>
  .error {
    margin: 12px 0 0;
  }
</style>
