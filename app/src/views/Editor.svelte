<script lang="ts">
  import { onMount } from 'svelte';
  import { api, on, applyTheme, noteActivity, type AiAsk as Ask, type AppAsk as AppQuestion, type Status } from '../lib/api';
  import AiAsk from '../editor/AiAsk.svelte';
  import AppAsk from '../editor/AppAsk.svelte';
  import Setup from '../editor/Setup.svelte';
  import Unlock from '../editor/Unlock.svelte';
  import Main from '../editor/Main.svelte';
  import QuickOffer from '../editor/QuickOffer.svelte';
  import { isMobile } from '../lib/api';
  import { handleBack } from '../lib/back';
  import { startBubble } from '../lib/bubble';
  import { quickToOffer } from '../lib/quick-offer';

  let { route = '' }: { route?: string } = $props();

  let status = $state<Status | null>(null);
  let nav = $state(route);

  // Quick unlock comes up by itself only when the window is opened, never because the vault was locked: a prompt
  // right after locking would unlock it again. After a lock it is offered once, when the window is next opened.
  let offer = $state(true);
  let offerWhenOpened = false;
  let shownAt = 0;
  let unlockView = $state<{ offerQuick: () => void }>();

  // The master password is kept only while quick unlock is being offered with it.
  let quickOffer = $state<{ password: string; method: string } | null>(null);

  let asking = $state(false);

  // What an AI asks for; a locked vault has to be unlocked first.
  let ask = $state<Ask | null>(null);
  async function loadAsk() {
    if (!isMobile) ask = await api.aiAsk();
  }
  // What another app asks for. While the vault is locked only its name is known.
  let appAsk = $state<AppQuestion | null>(null);
  let waits = $state('');
  async function loadAppAsk() {
    if (!isMobile) appAsk = await api.appsAsk();
  }

  async function onPassword(password: string) {
    asking = true;
    await refresh();
    const method = await quickToOffer();
    if (method && status?.unlocked) quickOffer = { password, method };
    asking = false;
  }

  function onLocked(p: { auto: boolean } | null) {
    // Android stops the app in the background, so an automatic lock that is due comes only just after the app is opened again.
    offer = isMobile && !!p?.auto && document.visibilityState === 'visible' && Date.now() - shownAt < 3000;
    offerWhenOpened = !offer;
    quickOffer = null;
    appAsk = null;
    refresh();
  }

  function onOpened() {
    shownAt = Date.now();
    if (!offerWhenOpened) return;
    offerWhenOpened = false;
    if (unlockView) unlockView.offerQuick();
    else offer = true;
  }

  async function refresh() {
    status = await api.status();
    const s = await api.getSettings();
    applyTheme(s.theme);
  }

  onMount(() => {
    if (!isMobile) return;
    handleBack();
    // Without a vault there is nothing the floating padlock could show.
    api.status().then((s) => s.exists && startBubble());
  });

  onMount(() => {
    refresh();
    loadAsk();
    loadAppAsk();
    const subs = [
      on('ai-ask', loadAsk),
      on('apps-ask', loadAppAsk),
      on('apps-waits', (name: string) => (waits = name)),
      on('locked', onLocked),
      on('editor-opened', onOpened),
      on('unlocked', () => ((waits = ''), refresh(), loadAppAsk())),
      on('vault-available', refresh),
      on('settings-changed', refresh),
      on('sync-status', (s) => status && (status = { ...status, sync: s })),
      on('navigate', (r: string) => (nav = r)),
    ];
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const onScheme = () => refresh();
    mq.addEventListener('change', onScheme);
    const onVisible = () => isMobile && document.visibilityState === 'visible' && onOpened();
    document.addEventListener('visibilitychange', onVisible);
    return () => {
      mq.removeEventListener('change', onScheme);
      document.removeEventListener('visibilitychange', onVisible);
      subs.forEach((p) => p.then((u) => u()));
    };
  });
</script>

<svelte:window onkeydown={noteActivity} onpointerdown={noteActivity} />

{#if !status}
  <div class="loading">Perecix Safe</div>
{:else if !status.exists}
  <Setup {status} onDone={refresh} {onPassword} />
{:else if !status.unlocked}
  <Unlock bind:this={unlockView} {status} {offer} {ask} {waits} onDone={refresh} {onPassword} />
{:else}
  <Main {status} asking={asking || !!quickOffer} bind:route={nav} />
  {#if quickOffer}<QuickOffer {...quickOffer} onClose={() => (quickOffer = null)} />
  {:else if ask && !asking}{#key ask.id}<AiAsk {ask} onAnswered={loadAsk} />{/key}
  {:else if appAsk && !asking}{#key appAsk.id}<AppAsk ask={appAsk} onAnswered={loadAppAsk} />{/key}{/if}
{/if}

<style>
  .loading {
    height: 100vh;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--muted);
  }
</style>
