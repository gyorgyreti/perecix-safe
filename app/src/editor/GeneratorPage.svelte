<script lang="ts">
  import SettingsBlock from 'perecix-common/SettingsBlock.svelte';
  import SettingsCard from 'perecix-common/SettingsCard.svelte';
  import SettingsPage from 'perecix-common/SettingsPage.svelte';
  import { tr } from '../lib/i18n';
  import Generator from './Generator.svelte';

  let { narrow }: { narrow: boolean } = $props();
</script>

<SettingsPage title={tr('Jelszógenerátor', 'Password generator')} compact={narrow}>
  <SettingsCard hint={tr('A beállítások alapértelmezésként mentődnek, és minden gépeden ugyanezek lesznek.', 'These settings are saved as the defaults and are the same on all your devices.')}><SettingsBlock><Generator saveDefaults /></SettingsBlock></SettingsCard>
</SettingsPage>
