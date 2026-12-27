<script lang="ts">
  // The tab at the edge of the screen, the same as in the other Perecix apps, with the state of the lock on it.
  import EdgeTab from 'perecix-common/EdgeTab.svelte';
  import { onMount } from 'svelte';
  import { api, on, type TabLook } from '../lib/api';
  import { tr } from '../lib/i18n';
  import Icon from '../lib/Icon.svelte';

  let { route = '' }: { route?: string } = $props();
  void route;

  let look = $state<TabLook>({ edge: 'right', dragging: false });
  let open = $state(false);
  let unlocked = $state(false);

  onMount(() => {
    document.documentElement.style.background = 'transparent';
    document.body.style.background = 'transparent';
    void api.tabLook().then((v) => (look = v));
    void api.status().then((v) => (unlocked = v.unlocked));
    const subs = [
      on('tab', (v: TabLook) => (look = v)),
      on('tab-panel', (v: boolean) => (open = v)),
      on('locked', () => (unlocked = false)),
      on('unlocked', () => (unlocked = true)),
    ];
    return () => subs.forEach((p) => p.then((u) => u()));
  });

  const menu = () => [
    { id: 'editor', text: tr('Szerkesztő megnyitása', 'Open editor'), action: () => void api.openEditor() },
    { id: 'lock', text: tr('Zárolás', 'Lock'), enabled: unlocked, action: () => void api.lock() },
    { id: 'settings', text: tr('Beállítások', 'Settings'), action: () => void api.openEditor('settings/tab') },
    { id: 'hide', text: tr('Fül elrejtése', 'Hide tab'), action: async () => void api.setSettings({ ...(await api.getSettings()), tab_visible: false }) },
  ];
</script>

<EdgeTab
  {...look}
  {open}
  {menu}
  label={tr('Perecix Safe fül', 'Perecix Safe tab')}
  tip={tr('Perecix Safe: húzd a képernyő bármelyik szélére', 'Perecix Safe: drag it to any edge of the screen')}
  ondragstart={() => void api.tabDragStart()}
  ondragend={() => void api.tabDragEnd()}
  ontoggle={() => void api.tabToggle()}
>
  <Icon name={unlocked ? 'unlock' : 'lock'} size={12} stroke={2.4} />
</EdgeTab>

<style>
  :global(html),
  :global(body) {
    overflow: hidden;
    user-select: none;
  }
</style>
