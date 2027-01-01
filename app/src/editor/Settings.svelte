<script lang="ts">
  import AboutCard from 'perecix-common/AboutCard.svelte';
  import MessageBar from 'perecix-common/MessageBar.svelte';
  import SettingsBlock from 'perecix-common/SettingsBlock.svelte';
  import SettingsCard from 'perecix-common/SettingsCard.svelte';
  import SettingsPage from 'perecix-common/SettingsPage.svelte';
  import SettingsRow from 'perecix-common/SettingsRow.svelte';
  import { tr, locale } from '../lib/i18n';
  import { onMount } from 'svelte';
  import { bubble } from '../lib/bubble';
  import { declineQuickOffer } from '../lib/quick-offer';
  import { api, on, isMobile, errText, fmtAgo, applyTheme, type Status, type LocalSettings, type SharedSettings, type SyncStatus, type ImportFile, type ImportPlan, type QuickStatus, type BrowserInfo, type UrlMode } from '../lib/api';
  import Icon from '../lib/Icon.svelte';
  import Apps from './Apps.svelte';
  import Generator from './Generator.svelte';
  import Strength from './Strength.svelte';

  let { status, page, narrow, onPage }: { status: Status; page: string; narrow: boolean; onPage: (p: string) => void } = $props();

  let s = $state<LocalSettings | null>(null);
  let shared = $state<SharedSettings | null>(null);
  let sync = $state<SyncStatus>(status.sync);
  let msg = $state('');
  let error = $state('');
  let hasRecovery = $state(status.has_recovery);

  // master password
  let oldPw = $state('');
  let newPw = $state('');
  let newPw2 = $state('');
  let recoveryKey = $state('');
  let busy = $state(false);
  let updMsg = $state('');
  let updBusy = $state(false);

  async function checkUpdate() {
    updBusy = true;
    updMsg = '';
    try {
      const u = await api.updateCheck();
      updMsg = u ? tr(`Elérhető a ${u.version} – a fenti sávban telepítheted.`, `Version ${u.version} is available. You can install it from the bar above.`) : tr('A legfrissebb verziót használod.', 'You are using the latest version.');
    } catch (e) {
      updMsg = errText(e);
    } finally {
      updBusy = false;
    }
  }

  const PAGES = ([
    ['general', tr('Általános', 'General')],
    ['tab', tr('Fül és panel', 'Tab and panel')],
    ['security', tr('Biztonság', 'Security')],
    ['generator', tr('Generátor', 'Generator')],
    ['sync', tr('Szinkron', 'Sync')],
    ['browser', tr('Böngésző', 'Browser')],
    ['ai', tr('AI-k (MCP)', 'AIs (MCP)')],
    ['apps', tr('Alkalmazások', 'Apps')],
    ['import', 'Import'],
    ['export', tr('Export és mentés', 'Export and backup')],
    ['about', tr('Névjegy', 'About')],
  ] as const).filter(([k]) => !isMobile || (k !== 'tab' && k !== 'browser' && k !== 'ai' && k !== 'apps'));

  // Floating padlock (only on Android)
  let bubbleOn = $state(false);
  let bubbleNeedsPermission = $state(false);
  async function loadBubble() {
    const st = await bubble.status().catch(() => null);
    if (!st) return;
    bubbleOn = st.on !== false;
    // Back from the phone's settings with the permission: it starts at once.
    if (bubbleOn && st.permission && !st.running) await bubble.show().catch(() => {});
    if (bubbleNeedsPermission && st.permission) flash(tr('A lebegő lakat bekapcsolva.', 'The floating padlock is on.'));
    bubbleNeedsPermission = bubbleOn && !st.permission;
  }
  async function toggleBubble(on: boolean) {
    bubbleOn = on;
    try {
      if (!on) {
        bubbleNeedsPermission = false;
        await bubble.hide();
        return;
      }
      if (!(await bubble.status()).permission) {
        bubbleNeedsPermission = true;
        await bubble.show().catch(() => {}); // the choice is kept, it starts once it is allowed
        await bubble.permit();
        return;
      }
      await bubble.show();
      flash(tr('A lebegő lakat akkor látszik, amikor a Perecix Safe a háttérben van.', 'The floating padlock is visible while Perecix Safe is in the background.'));
    } catch (e) {
      error = errText(e);
    }
  }
  onMount(() => {
    if (!isMobile) return;
    loadBubble();
    // It may have been allowed in the phone's settings, or turned off with a long press.
    const f = () => document.visibilityState === 'visible' && loadBubble();
    document.addEventListener('visibilitychange', f);
    return () => document.removeEventListener('visibilitychange', f);
  });

  onMount(() => {
    load();
    loadQuick();
    const subs = [
      on('sync-status', (v: SyncStatus) => (sync = v)),
      on('settings-changed', load),
      on('quick-unlock-reset', () => ((quickReset = true), loadQuick())),
    ];
    return () => subs.forEach((p) => p.then((u) => u()));
  });

  // Chrome extension
  let browser = $state<BrowserInfo | null>(null);
  let newExcl = $state('');
  async function loadBrowser() {
    try {
      browser = await api.browserInfo();
    } catch (e) {
      error = errText(e);
    }
  }
  async function unpair(h: string) {
    await api.browserUnpair(h);
    await loadBrowser();
  }
  function addRule(list: 'autofill_exclusions' | 'never_save', url: string, mode: UrlMode = 'domain') {
    if (!shared || !url.trim()) return;
    shared[list] = [...shared[list], { url: url.trim(), mode }];
    commitShared();
  }
  function removeRule(list: 'autofill_exclusions' | 'never_save', i: number) {
    if (!shared) return;
    shared[list] = shared[list].filter((_, j) => j !== i);
    commitShared();
  }
  $effect(() => {
    if (page === 'browser') loadBrowser();
    if (page === 'ai') api.aiCommand().then((c) => (aiCommand = c));
  });

  // AIs (MCP)
  let aiCommand = $state('');
  let copied = $state('');
  const AIS = $derived([
    ['Claude Code', `claude mcp add --scope user perecix-safe -- "${aiCommand}" mcp`],
    ['Codex', `codex mcp add perecix-safe -- "${aiCommand}" mcp`],
  ]);
  // Works without the `claude` and `codex` commands too, which the desktop apps don't put on the PATH.
  const AI_MESSAGE = $derived(tr(
    `Add hozzá magadhoz a Perecix Safe MCP-szerverét, minden projektemhez (felhasználói szinten).
Név: perecix-safe
Típus: stdio
Program: ${aiCommand}
Egyetlen argumentum: mcp
Ha a „claude” vagy a „codex” parancs nem érhető el, írd be a beállításfájlodba: a Claude Code-nál a ~/.claude.json legfelső szintű „mcpServers” részébe, a Codexnél a ~/.codex/config.toml [mcp_servers.perecix-safe] részébe. A fájl többi részét hagyd változatlanul. A végén szólj, hogy indítsalak újra.`,
    `Add the MCP server of Perecix Safe to yourself, for all my projects (user scope).
Name: perecix-safe
Type: stdio
Program: ${aiCommand}
Its only argument: mcp
If the “claude” or “codex” command isn’t available, write it into your settings file: for Claude Code the top-level “mcpServers” of ~/.claude.json, for Codex the [mcp_servers.perecix-safe] part of ~/.codex/config.toml. Leave the rest of the file as it is. When done, tell me to restart you.`));
  async function copyCommand(name: string, text: string) {
    await navigator.clipboard.writeText(text);
    copied = name;
    setTimeout(() => (copied = ''), 2500);
  }

  async function load() {
    s = await api.getSettings();
    shared = await api.getShared();
    sync = await api.syncStatus();
  }

  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  function commit() {
    if (!s) return;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(async () => {
      try {
        await api.setSettings($state.snapshot(s!) as LocalSettings);
        applyTheme(s!.theme);
        error = '';
        flash(tr('Mentve.', 'Saved.'));
      } catch (e) {
        error = errText(e);
        s = await api.getSettings();
      }
    }, 250);
  }

  async function commitShared() {
    if (!shared) return;
    await api.setShared($state.snapshot(shared) as SharedSettings);
    flash(tr('Mentve.', 'Saved.'));
  }

  function flash(t: string) {
    msg = t;
    setTimeout(() => msg === t && (msg = ''), 2000);
  }

  async function changePw(e: Event) {
    e.preventDefault();
    error = '';
    if (newPw.length < 8) return (error = tr('Az új mesterjelszó legalább 8 karakter legyen.', 'The new master password must be at least 8 characters long.'));
    if (newPw !== newPw2) return (error = tr('A két új jelszó nem egyezik.', 'The two new passwords don\'t match.'));
    busy = true;
    try {
      const hadRecovery = await api.changePassword(oldPw, newPw);
      oldPw = newPw = newPw2 = '';
      if (hadRecovery) {
        hasRecovery = false;
        recoveryKey = '';
      }
      flash(
        tr('A mesterjelszó megváltozott, és a széf új kulcsot kapott. A többi gépeden a következő szinkronkor az újat kell megadni.', 'The master password has changed and the vault has a new key. Your other devices will ask for the new one at the next sync.') +
          (hadRecovery ? tr(' A régi helyreállító kulcs érvényét vesztette: készíts újat!', ' The old recovery key is no longer valid: create a new one!') : ''),
      );
    } catch (err) {
      error = errText(err);
    } finally {
      busy = false;
    }
  }

  async function makeRecovery() {
    const { ask } = await import('@tauri-apps/plugin-dialog');
    if (hasRecovery && !(await ask(tr('Új helyreállító kulcs készül; a régi érvényét veszti. Folytatod?', 'A new recovery key will be created and the old one will stop working. Continue?'), { title: tr('Helyreállító kulcs', 'Recovery key'), okLabel: tr('Új kulcs', 'New key'), cancelLabel: tr('Mégse', 'Cancel') }))) return;
    recoveryKey = await api.createRecovery();
    hasRecovery = true;
  }

  async function removeRecovery() {
    await api.removeRecovery();
    hasRecovery = false;
    recoveryKey = '';
  }

  // quick unlock
  let quick = $state<QuickStatus | null>(null);
  let quickPw = $state('');
  let quickBusy = $state(false);
  let quickAsk = $state(false);
  let quickReset = $state(false);

  const quickHint = $derived(
    quick?.method === 'Windows Hello'
      ? tr('Feloldás Windows Hellóval (PIN, ujjlenyomat vagy arcfelismerés) a mesterjelszó helyett. Gépenként kell bekapcsolni.', 'Unlock with Windows Hello (PIN, fingerprint or face recognition) instead of the master password. Turn it on separately on each device.')
      : quick?.method === 'Touch ID'
        ? tr('Feloldás Touch ID-val (vagy a Mac jelszavával) a mesterjelszó helyett. Gépenként kell bekapcsolni.', "Unlock with Touch ID (or the Mac's password) instead of the master password. Turn it on separately on each device.")
        : tr('Feloldás ujjlenyomattal a mesterjelszó helyett. Gépenként kell bekapcsolni.', 'Unlock with your fingerprint instead of the master password. Turn it on separately on each device.'),
  );

  async function loadQuick() {
    quick = await api.quickStatus();
  }

  async function quickOn(ev: Event) {
    ev.preventDefault();
    error = '';
    quickBusy = true;
    try {
      await api.quickEnable(quickPw);
      quickPw = '';
      quickAsk = false;
      quickReset = false;
      await loadQuick();
      flash(tr(`A gyors feloldás bekapcsolva (${quick?.method}).`, `Quick unlock is on (${quick?.method}).`));
    } catch (e) {
      error = errText(e);
    } finally {
      quickBusy = false;
    }
  }

  async function quickOff() {
    await api.quickDisable();
    declineQuickOffer();
    await loadQuick();
  }

  // import
  let impFile = $state<ImportFile | null>(null);
  let impPw = $state('');
  let impPlan = $state<ImportPlan | null>(null);
  let impBusy = $state(false);

  async function impPick() {
    error = '';
    impPlan = null;
    impPw = '';
    try {
      impFile = await api.importPick();
      if (impFile && impFile.kind !== 'kdbx') await impPreview();
    } catch (e) {
      error = errText(e);
    }
  }

  async function impPreview(ev?: Event) {
    ev?.preventDefault();
    error = '';
    impBusy = true;
    try {
      impPlan = await api.importPreview(impFile?.kind === 'kdbx' ? impPw : undefined);
      impPw = '';
    } catch (e) {
      error = errText(e);
    } finally {
      impBusy = false;
    }
  }

  async function impCommit() {
    impBusy = true;
    try {
      const n = await api.importCommit();
      flash(tr(`${n} bejegyzés importálva.`, n === 1 ? '1 entry imported.' : `${n} entries imported.`));
      impReset(false);
    } catch (e) {
      error = errText(e);
    } finally {
      impBusy = false;
    }
  }

  function impReset(cancel = true) {
    if (cancel) api.importCancel();
    impFile = null;
    impPlan = null;
    impPw = '';
  }

  async function doExport(kind: 'backup' | 'csv') {
    if (kind === 'csv') {
      const { ask } = await import('@tauri-apps/plugin-dialog');
      const ok = await ask(tr('A CSV-fájlban minden jelszó titkosítatlanul, olvasható szövegként lesz. Csak akkor mentsd, ha tényleg szükséged van rá, és utána töröld. A Kulcsok típusú elemek nem kerülnek bele.', 'The CSV file will contain every password unencrypted, as readable text. Save it only if you really need it, and delete it afterwards. Items of the Keys type are not included.'), {
        title: tr('Titkosítatlan export', 'Unencrypted export'),
        kind: 'warning',
        okLabel: tr('Megértettem, mentés', 'I understand, save'),
        cancelLabel: tr('Mégse', 'Cancel'),
      });
      if (!ok) return;
    }
    try {
      if (await api.exportTo(kind)) flash(kind === 'csv' ? tr('Exportálva. Ne felejtsd el törölni, ha már nem kell.', 'Exported. Remember to delete the file when you no longer need it.') : tr('A titkosított mentés elkészült.', 'The encrypted backup is ready.'));
    } catch (e) {
      error = errText(e);
    }
  }

  async function login() {
    error = '';
    busy = true;
    try {
      await api.syncLogin();
      flash(tr('Bejelentkezve.', 'Signed in.'));
      sync = await api.syncStatus();
    } catch (e) {
      error = errText(e);
    } finally {
      busy = false;
    }
  }

  async function loadClient() {
    try {
      if (await api.installGoogleClient()) {
        sync = await api.syncStatus();
        flash(tr('A Google-kliens betöltve.', 'The Google client is loaded.'));
      }
    } catch (e) {
      error = errText(e);
    }
  }

  async function resolve(keep: 'remote' | 'local') {
    const { ask } = await import('@tauri-apps/plugin-dialog');
    const text =
      keep === 'remote'
        ? tr('A Google-fiókodban lévő széf lesz az érvényes ezen a gépen. A mostani helyi széf egy biztonsági mentésbe kerül az adatmappában. Utána a Drive-on lévő széf mesterjelszavával kell feloldani.', 'The vault in your Google account will be used on this device. The current local vault is backed up in the data folder. After that, unlock with the master password of the vault on Drive.')
        : tr('Ennek a gépnek a széfje felülírja a Google-fiókodban lévőt. A többi gépeden lévő eltérő széf ezzel nem szinkronizál tovább.', 'The vault on this device overwrites the one in your Google account. A different vault on your other devices will no longer sync with it.');
    if (!(await ask(text, { title: tr('Melyik széf maradjon?', 'Which vault do you want to keep?'), kind: 'warning', okLabel: tr('Folytatás', 'Continue'), cancelLabel: tr('Mégse', 'Cancel') }))) return;
    try {
      await api.syncResolve(keep);
      flash(tr('Kész.', 'Done.'));
    } catch (e) {
      error = errText(e);
    }
  }
</script>

<SettingsPage title={tr('Beállítások', 'Settings')} pages={PAGES.map(([id, text]) => ({ id, text }))} page={page as (typeof PAGES)[number][0]} onpage={onPage} compact={narrow}>
  {#if msg}<div class="msg" role="status">{msg}</div>{/if}
  {#if error}<div class="problem"><MessageBar kind="bad">{error}</MessageBar></div>{/if}

  {#if s && page === 'general'}
    <SettingsCard>
      <SettingsRow text={tr('Téma', 'Theme')}><select class="input" bind:value={s.theme} onchange={commit}><option value="light">{tr('Világos', 'Light')}</option><option value="dark">{tr('Sötét', 'Dark')}</option><option value="system">{tr('A rendszer szerint', 'Same as system')}</option></select></SettingsRow>
      <SettingsRow text={tr('Nyelv (Language)', 'Language')}><select class="input" bind:value={s.language} onchange={commit}><option value="system">{tr('A rendszer szerint', 'Same as system')}</option><option value="hu">Magyar</option><option value="en">English</option></select></SettingsRow>
      {#if !isMobile}<SettingsRow text={tr('Indítás a rendszerrel (bejelentkezéskor)', 'Start with the system (when you sign in)')}><input type="checkbox" bind:checked={s.autostart} onchange={commit} /></SettingsRow>{/if}
    </SettingsCard>
    {#if isMobile}
      <SettingsCard title={tr('Lebegő lakat', 'Floating padlock')}>
        <SettingsRow text={tr('Lebegő lakat más alkalmazások fölött', 'Floating padlock over other apps')}><input type="checkbox" checked={bubbleOn} onchange={(e) => toggleBubble((e.currentTarget as HTMLInputElement).checked)} /></SettingsRow>
        <SettingsBlock>
          <p class="muted small">{tr('Koppintásra egy kis ablak nyílik az éppen használt alkalmazás fölött, csak a fülre tett bejegyzésekkel; egy koppintás másolja a jelszót, és az ablak bezárul. Húzással áthelyezheted; ha az alul megjelenő X-re húzod, a Perecix Safe következő megnyitásáig eltűnik; hosszan nyomva kikapcsol.', 'Tap it to open a small panel above the app you are using, with only the entries on the tab; one tap copies the password and closes the panel. Drag it to move it, or onto the X at the bottom to hide it until you next open Perecix Safe; press and hold to turn it off.')}</p>
          {#if bubbleNeedsPermission}
            <p class="warn">{tr('A telefon listájában válaszd a Perecix Safe-et, és engedélyezd a „Megjelenítés más alkalmazások fölött” lehetőséget, majd gyere vissza ide. Ha a telefon nem hagyja bekapcsolni: Beállítások › Alkalmazások › Perecix Safe › ⋮ › Korlátozott beállítások engedélyezése.', 'Choose Perecix Safe in the phone\'s list and allow it to “Display over other apps”, then come back here. If the phone does not let you turn it on: Settings › Apps › Perecix Safe › ⋮ › Allow restricted settings.')}</p>
            <button class="btn" onclick={() => bubble.permit()}>{tr('Engedély megadása', 'Give permission')}</button>
          {/if}
        </SettingsBlock>
      </SettingsCard>
    {/if}
  {:else if s && page === 'tab'}
    <SettingsCard hint={tr('Ezek a beállítások csak erre a gépre vonatkoznak, kivéve a lista sorrendjét.', 'These settings apply to this computer only, except for the list order.')}>
      <SettingsRow text={tr('Fül a képernyő szélén', 'Tab at the edge of the screen')} hint={tr('Ha ráviszed az egeret, megnyílik a jelszavaid listája. Bármelyik szélre húzhatod.', 'Move the pointer to it to open the list of your passwords. Drag it to any edge.')}><input type="checkbox" bind:checked={s.tab_visible} onchange={commit} /></SettingsRow>
    </SettingsCard>
    <SettingsCard title={tr('A lista sorai', 'List rows')}>
      <SettingsRow text={tr('Felhasználónév a megnevezés alatt (kattintásra másolódik)', 'Username under the name (click to copy)')}><input type="checkbox" bind:checked={s.show_username} onchange={commit} /></SettingsRow>
      <SettingsRow text={tr('Külön gomb a felhasználónév másolásához', 'Separate button for copying the username')}><input type="checkbox" bind:checked={s.user_copy_button} onchange={commit} /></SettingsRow>
      <SettingsRow text={tr('2FA-kód gomb, ha van kód', '2FA code button if there is a code')}><input type="checkbox" bind:checked={s.totp_button} onchange={commit} /></SettingsRow>
      <SettingsRow text={tr('Webcím megnyitása gomb', 'Open web address button')}><input type="checkbox" bind:checked={s.url_button} onchange={commit} /></SettingsRow>
      {#if shared}
        <SettingsRow text={tr('Sorrend', 'Order')}><select class="input" bind:value={shared.tab_sort} onchange={commitShared}><option value="manual">{tr('Kézi (húzással, A fülön nézetben)', 'Manual (by dragging, in the On the tab view)')}</option><option value="alpha">{tr('Betűrendben', 'Alphabetical')}</option><option value="recent">{tr('Legutóbb használt elöl', 'Most recently used first')}</option></select></SettingsRow>
      {/if}
    </SettingsCard>
  {:else if s && page === 'security'}
    <SettingsCard title={tr('Automatikus zárolás', 'Automatic lock')}>
      <SettingsRow text={tr('Zárolás tétlenség után', 'Lock after inactivity')}><select class="input" bind:value={s.autolock_minutes} onchange={commit}>
            {#each [1, 2, 5, 10, 15, 30, 60, 0] as m}<option value={m}>{m ? tr(`${m} perc`, `${m} min`) : tr('soha', 'never')}</option>{/each}</select></SettingsRow>
      <SettingsRow text={tr('Zárolás a képernyő zárolásakor (alvás után mindig zárol)', 'Lock when the screen locks (it always locks after sleep)')}><input type="checkbox" bind:checked={s.lock_on_screen_lock} onchange={commit} /></SettingsRow>
      <SettingsRow text={tr('Vágólap törlése másolás után', 'Clear clipboard after copying')}><select class="input" bind:value={s.clipboard_seconds} onchange={commit}>
            {#each [0, 10, 15, 30, 60, 120] as m}<option value={m}>{m ? tr(`${m} mp`, `${m} s`) : tr('soha', 'never')}</option>{/each}</select></SettingsRow>
      {#if !isMobile}<SettingsRow text={tr('Az ablakok rejtése képernyőmegosztáskor és képernyőképen', 'Hide the windows in screen sharing and screenshots')} hint={tr('Bekapcsolva a fül, a panel és a szerkesztő nem látszik képernyőmegosztáskor (Teams, Zoom), képernyőképen és távoli elérésnél (pl. TeamViewer) sem. Alapból ki van kapcsolva.', 'When on, the tab, the panel and the editor are not visible in screen sharing (Teams, Zoom), screenshots or remote access (e.g. TeamViewer). It is off by default.')}><input type="checkbox" bind:checked={s.hide_from_capture} onchange={commit} /></SettingsRow>{/if}
      <SettingsBlock><p class="muted small">{tr('A másolt jelszó nem kerül a Windows vágólap-előzményeibe és a felhős vágólapra, macOS-en pedig a vágólapkezelők sem mentik. Megjegyzés: bizonyos eszközökön ez eltérhet – egyes vágólapkezelő programok a jelölést figyelmen kívül hagyják, és a törlés előtt elmenthetik a másolt jelszót.', 'Copied passwords are kept out of the Windows clipboard history and the cloud clipboard, and on macOS clipboard managers don\'t save them either. Note: this may differ on some devices. Some clipboard managers ignore the marking and may save a copied password before it is cleared.')}</p></SettingsBlock>
    </SettingsCard>
    <SettingsCard title={tr('Mesterjelszó módosítása', 'Change master password')}>
      <SettingsBlock>
        <form class="pwform" onsubmit={changePw}>
                  <label class="field"><span>{tr('Jelenlegi', 'Current')}</span><input type="password" bind:value={oldPw} autocomplete="current-password" /></label>
                  <label class="field"><span>{tr('Új', 'New')}</span><input type="password" bind:value={newPw} autocomplete="new-password" /></label>
                  <Strength password={newPw} />
                  <label class="field"><span>{tr('Új még egyszer', 'New again')}</span><input type="password" bind:value={newPw2} autocomplete="new-password" /></label>
                  <div><button class="btn primary" type="submit" disabled={busy}>{busy ? tr('Módosítás…', 'Changing…') : tr('Módosítás', 'Change')}</button></div></form>
      </SettingsBlock>
    </SettingsCard>
    <SettingsCard title={tr('Helyreállító kulcs', 'Recovery key')}>
      <SettingsBlock>
        <p class="muted">{tr('Ha elfelejted a mesterjelszót, ezzel a kulccsal még feloldhatod a széfet. Nyomtasd ki vagy írd fel, és tartsd biztonságos helyen.', 'If you forget the master password, you can still unlock the vault with this key. Print it or write it down, and keep it in a safe place.')}</p>
        {#if recoveryKey}
          <div class="rk mono">{recoveryKey}</div>
          <p class="warn">{tr('Ezt a kulcsot most látod utoljára. Írd fel vagy nyomtasd ki, mielőtt elhagyod ezt az oldalt.', 'This is the only time you will see this key. Write it down or print it before you leave this page.')}</p>
          <div class="btns"><button class="btn" onclick={() => api.copyText(recoveryKey)}><Icon name="copy" />{tr('Másolás', 'Copy')}</button><button class="btn" onclick={() => window.print()}>{tr('Nyomtatás', 'Print')}</button></div>
        {/if}
        <div class="btns">
          <button class="btn primary" onclick={makeRecovery}>{hasRecovery ? tr('Új helyreállító kulcs', 'New recovery key') : tr('Helyreállító kulcs készítése', 'Create recovery key')}</button>
          {#if hasRecovery}<button class="btn danger" onclick={removeRecovery}>{tr('Kulcs érvénytelenítése', 'Revoke key')}</button>{/if}
        </div>
      </SettingsBlock>
    </SettingsCard>
    {#if shared}
      <SettingsCard title={tr('Gyors feloldás', 'Quick unlock')}>
        {#if !quick}
          <SettingsBlock><p class="muted">{tr('Ellenőrzés…', 'Checking…')}</p></SettingsBlock>
        {:else if !quick.available}
          <SettingsBlock><p class="muted">{quick.method ? tr(`Ezen a gépen nincs beállítva ${quick.method}.`, `${quick.method} is not set up on this device.`) : tr('Ezen a rendszeren nincs gyors feloldás.', 'Quick unlock is not available on this system.')}{quick.method === 'Windows Hello' ? tr(' A Gépház › Fiókok › Bejelentkezési lehetőségek alatt kapcsolható be (PIN, ujjlenyomat vagy arc).', ' You can turn it on under Settings › Accounts › Sign-in options (PIN, fingerprint or face).') : ''}</p></SettingsBlock>
        {:else if quick.enabled}
          <SettingsRow text={tr('Bekapcsolva', 'On') + (quick.blocked ? tr(` – most nem használható: ${quick.blocked}`, ` – not available now: ${quick.blocked}`) : '')} hint={quickHint} buttons><button class="btn" onclick={quickOff}>{tr('Kikapcsolás', 'Turn off')}</button></SettingsRow>
        {:else}
          <SettingsBlock>
            <p class="muted">{quickHint}</p>
            {#if quickReset}<p class="warn">{tr('A mesterjelszó megváltozott, ezért a gyors feloldás kikapcsolt. Kapcsold be újra.', 'The master password has changed, so quick unlock was turned off. Turn it on again.')}</p>{/if}
            {#if quickAsk}
              <form class="pwform" onsubmit={quickOn}>
                              <label class="field"><span>{tr('Mesterjelszó (megerősítéshez)', 'Master password (to confirm)')}</span><input type="password" bind:value={quickPw} autocomplete="current-password" /></label>
                              <div class="btns">
                                <button class="btn primary" type="submit" disabled={quickBusy || !quickPw}>{quickBusy ? tr(`Várakozás: ${quick.method}…`, `Waiting for ${quick.method}…`) : tr('Bekapcsolás', 'Turn on')}</button>
                                <button class="btn" type="button" onclick={() => ((quickAsk = false), (quickPw = ''))}>{tr('Mégse', 'Cancel')}</button>
                              </div></form>
            {:else}
              <button class="btn primary" onclick={() => (quickAsk = true)}>{tr('Bekapcsolás', 'Turn on')}</button>
            {/if}
          </SettingsBlock>
        {/if}
        <SettingsRow text={tr('A mesterjelszót így is kéri', 'Still ask for the master password')} hint={tr('Hogy el ne felejtsd, a megadott időnként a mesterjelszót is meg kell adni. Ez a beállítás minden gépeden ugyanaz.', 'So that you don\'t forget it, you also need to enter the master password this often. This setting is the same on all your devices.')}><select class="input" bind:value={shared.quick_unlock_days} onchange={commitShared}>
              {#each [1, 3, 7, 14, 30, 60, 90] as d}<option value={d}>{tr(`${d} naponta`, d === 1 ? 'every day' : `every ${d} days`)}</option>{/each}</select></SettingsRow>
      </SettingsCard>
    {/if}
  {:else if page === 'generator'}
    <SettingsCard hint={tr('Az alapértelmezett beállítások minden gépeden ugyanezek.', 'The default settings are the same on all your devices.')}><SettingsBlock><Generator saveDefaults /></SettingsBlock></SettingsCard>
  {:else if page === 'sync'}
    <SettingsCard>
      {#if !sync.client_configured}
        <SettingsBlock>
          <p>{tr('A Google-bejelentkezéshez kell egy OAuth-kliensfájl (google_client.json). A telepítőbe épített kliens hiányzik, ezért töltsd be kézzel.', 'Signing in with Google needs an OAuth client file (google_client.json). The one built into the installer is missing, so load it by hand.')}</p>
          <button class="btn" onclick={loadClient}>{tr('google_client.json betöltése…', 'Load google_client.json…')}</button>
        </SettingsBlock>
      {:else if !sync.signed_in}
        <SettingsBlock>
          <p>{tr('A széf titkosítva a Google Drive-od rejtett alkalmazásmappájába kerül. A Google csak titkosított adatot lát, a program pedig semmi mást nem lát a Drive-odból.', 'The vault is stored encrypted in a hidden app folder on your Google Drive. Google sees only encrypted data, and the app sees nothing else on your Drive.')}</p>
          <button class="btn primary" onclick={login} disabled={busy}>{busy ? tr('Várakozás a bejelentkezésre…', 'Waiting for sign-in…') : tr('Bejelentkezés Google-lel', 'Sign in with Google')}</button>
        </SettingsBlock>
      {:else}
        <SettingsRow text={tr('Bejelentkezve', 'Signed in')} hint={sync.email || tr('Google-fiók', 'Google account')} buttons><button class="btn" onclick={() => api.syncLogout()}>{tr('Kijelentkezés', 'Sign out')}</button></SettingsRow>
        <SettingsRow
          text={sync.state === 'syncing' ? tr('Szinkronizálás…', 'Syncing…') : `${tr('Utolsó szinkron', 'Last synced')}: ${fmtAgo(sync.last_sync)}`}
          error={sync.state === 'error' ? `${tr('Hiba', 'Error')}: ${sync.error}` : sync.state === 'conflict' ? sync.error : ''} buttons
        ><button class="btn" onclick={() => api.syncNow()}>{tr('Szinkron most', 'Sync now')}</button></SettingsRow>
        <SettingsBlock>
          {#if sync.state === 'conflict'}
            <div class="btns">
              <button class="btn" onclick={() => resolve('remote')}>{tr('A Google-fiókban lévőt tartom meg', 'Keep the one in the Google account')}</button>
              <button class="btn" onclick={() => resolve('local')}>{tr('Ennek a gépnek a széfjét tartom meg', 'Keep the vault on this device')}</button>
            </div>
          {/if}
          <p class="muted small">{tr('Helyi módosítás után kb. 1 másodpercen belül feltölt, és 10 másodpercenként megnézi a Drive-ot. Ha ugyanazt a bejegyzést két gépen is módosítod, a később módosított marad meg, a másik jelszava a jelszóelőzményekbe kerül. A fül helye és a gépenkénti beállítások nem szinkronizálódnak.', 'Local changes are uploaded within about 1 second, and Drive is checked every 10 seconds. If you change the same entry on two devices, the later change is kept and the other password goes into the password history. The tab position and the settings of each device are not synced.')}</p>
        </SettingsBlock>
      {/if}
    </SettingsCard>
  {:else if s && page === 'browser'}
    <SettingsCard hint={tr('A Perecix Safe Chrome-bővítménye a megadott oldalakon kitölti a belépőmezőket, kérésre be is lép, és felajánlja az új jelszavak mentését. Saját adatot nem tárol: mindent ettől az apptól kér, ezért ennek futnia kell.', 'The Perecix Safe extension for Chrome fills in the sign-in fields on the sites you set, signs in if you want it to, and offers to save new passwords. It stores no data of its own: it asks this app for everything, so the app must be running.')}>
      <SettingsRow text={tr('Chrome-bővítmény engedélyezése ezen a gépen', 'Allow the Chrome extension on this computer')}><input type="checkbox" bind:checked={s.browser_enabled} onchange={() => { commit(); setTimeout(loadBrowser, 600); }} /></SettingsRow>
      {#if s.browser_enabled}
        <SettingsRow text={tr('Felugró ablak a fókuszba kerülő belépőmezőknél', 'Pop-up next to the sign-in field in focus')}><input type="checkbox" bind:checked={s.browser_inline_popup} onchange={commit} /></SettingsRow>
        <SettingsRow text={tr('Ha az app nem fut, automatikus kitöltésre beállított oldalon kérdés nélkül induljon el', 'If the app is not running, start it without asking on sites set to fill in automatically')}><input type="checkbox" bind:checked={s.browser_launch_auto} onchange={commit} /></SettingsRow>
      {/if}
    </SettingsCard>
    {#if s.browser_enabled}
      <SettingsCard title={tr('A bővítmény telepítése', 'Install the extension')}>
        <SettingsBlock>
          <ol class="steps">
            <li>{tr('Nyisd meg a Chrome-ban a', 'In Chrome, open the')} <span class="mono selectable" title={tr('Kattints rá a kijelöléshez, majd Ctrl+C vagy jobb klikk › Másolás', 'Click to select, then Ctrl+C or right-click › Copy')}>chrome://extensions</span> {tr('oldalt, és kapcsold be jobb felül a', 'page and turn on')} <strong>{tr('Fejlesztői módot', 'Developer mode')}</strong>{tr('.', ' in the top right corner.')}</li>
            <li>{tr('Kattints a', 'Click')} <strong>{tr('Kicsomagolt bővítmény betöltése', 'Load unpacked')}</strong> {tr('gombra, és válaszd ki ezt a mappát (másold ki, és illeszd be a megnyíló ablak címsorába):', 'and select this folder (copy it and paste it into the address bar of the window that opens):')}<br /><span class="mono small selectable" title={tr('Kattints rá a kijelöléshez, majd Ctrl+C vagy jobb klikk › Másolás', 'Click to select, then Ctrl+C or right-click › Copy')}>{browser?.extension_dir ?? ''}</span></li>
            <li>{tr('Kattints a bővítmény ikonjára a Chrome-ban, és engedélyezd a párosítást az appban megjelenő ablakban.', 'Click the extension\'s icon in Chrome, and allow the pairing in the window that appears in the app.')}</li>
          </ol>
          <p class="muted small">{tr('A fejlesztői módnak bekapcsolva kell maradnia. Az app frissítésekor a bővítmény is frissül, és magától újratölti magát.', 'Developer mode has to stay on. When the app updates, the extension updates too and reloads itself.')}</p>
        </SettingsBlock>
      </SettingsCard>
      <SettingsCard title={tr('Párosított böngészők', 'Paired browsers')}>
        {#each browser?.pairings ?? [] as p}
          <SettingsRow text={p.name} hint={`${tr('párosítva', 'paired')} ${new Date(p.created).toLocaleDateString(locale)}${p.last_seen ? tr(`, utoljára ${fmtAgo(p.last_seen)}`, `, last seen ${fmtAgo(p.last_seen)}`) : ''}`} buttons><button class="btn" onclick={() => unpair(p.key_hash)}>{tr('Visszavonás', 'Revoke')}</button></SettingsRow>
        {:else}
          <SettingsBlock><p class="muted">{tr('Még nincs párosított böngésző.', 'No browsers are paired yet.')}</p></SettingsBlock>
        {/each}
      </SettingsCard>
      {#if shared}
        <SettingsCard title={tr('Kizárt oldalak', 'Excluded sites')} hint={tr('Ezeken az oldalakon (aldomainekkel együtt) a bővítmény semmit nem csinál. Minden gépeden érvényes.', 'The extension does nothing on these sites (including subdomains). Applies on all your devices.')}>
          {#each shared.autofill_exclusions as r, i}
            <SettingsRow text={r.url} buttons><button class="btn" onclick={() => removeRule('autofill_exclusions', i)}>{tr('Törlés', 'Delete')}</button></SettingsRow>
          {/each}
          <SettingsBlock>
            <form class="add" onsubmit={(e) => { e.preventDefault(); addRule('autofill_exclusions', newExcl); newExcl = ''; }}>
              <input class="input" bind:value={newExcl} placeholder={tr('pelda.hu', 'example.com')} spellcheck="false" aria-label={tr('Kizárandó domain', 'Domain to exclude')} />
              <button class="btn" disabled={!newExcl.trim()}>{tr('Hozzáadás', 'Add')}</button>
            </form>
          </SettingsBlock>
        </SettingsCard>
        {#if shared.never_save.length}
          <SettingsCard title={tr('Mentés nélküli oldalak', 'Sites without saving')} hint={tr('Ezeken az oldalakon a bővítmény nem ajánlja fel a jelszó mentését.', 'On these sites the extension does not offer to save the password.')}>
            {#each shared.never_save as r, i}
              <SettingsRow text={r.url} buttons><button class="btn" onclick={() => removeRule('never_save', i)}>{tr('Törlés', 'Delete')}</button></SettingsRow>
            {/each}
          </SettingsCard>
        {/if}
      {/if}
    {/if}
  {:else if s && page === 'ai'}
    <SettingsCard hint={tr('Egy AI (például a Claude Code vagy a Codex) megkérheti a Perecix Safe-et, hogy mentsen el egy titkos fájlt, például egy aláírókulcsot. Az AI csak a fájl helyét adja meg, a tartalmát az app olvassa be. Minden mentésről te döntesz az app ablakában.', 'An AI (such as Claude Code or Codex) can ask Perecix Safe to save a secret file, for example a signing key. The AI gives only the place of the file, the app reads its content. You decide about every save in the window of the app.')}>
      <SettingsRow text={tr('AI-k kérhetik fájlok mentését', 'AIs can ask for files to be saved')} hint={tr('Csak erről a gépről, a te fiókodból. A széfből semmit nem olvashatnak ki, nem írhatnak át és nem törölhetnek.', 'Only from this computer and your account. They can’t read, change or delete anything in the vault.')}><input type="checkbox" bind:checked={s.ai_enabled} onchange={commit} /></SettingsRow>
      {#if s.ai_enabled}
        <SettingsRow text={tr('AI hozzáadása', 'Add an AI')} hint={tr('A gomb egy üzenetet másol. Illeszd be az AI-nak, az beállítja magának a kapcsolatot, utána indítsd újra.', 'The button copies a message. Paste it to the AI, which sets up the connection for itself, then restart it.')} buttons>
          <button class="btn" title={AI_MESSAGE} onclick={() => copyCommand('message', AI_MESSAGE)}><Icon name={copied === 'message' ? 'check' : 'copy'} size={14} />{copied === 'message' ? tr('Másolva', 'Copied') : tr('Üzenet az AI-nak', 'Message for the AI')}</button>
        </SettingsRow>
        <SettingsRow text={tr('Hozzáadás paranccsal', 'Add with a command')} hint={tr('Terminálban futtatható parancs. Csak akkor működik, ha ott a „claude” vagy a „codex” parancs elérhető.', 'A command to run in a terminal. It works only if the “claude” or “codex” command is available there.')} buttons>
          {#each AIS as [name, text]}<button class="btn" title={text} onclick={() => copyCommand(name, text)}><Icon name={copied === name ? 'check' : 'copy'} size={14} />{copied === name ? tr('Másolva', 'Copied') : name}</button>{/each}
        </SettingsRow>
      {/if}
    </SettingsCard>
  {:else if s && page === 'apps'}
    <Apps bind:s {commit} />
  {:else if page === 'import'}
    <SettingsCard>
      <SettingsBlock>
        <p class="muted">{tr('Bejegyzések áthozása más jelszókezelőből vagy böngészőből. Előbb mentsd ki onnan az adatokat egy fájlba:', 'Bring over entries from another password manager or browser. First export the data from there to a file:')}</p>
        <ul class="muted small formats">
          <li><strong>KeePass, KeePassXC:</strong> {tr('az adatbázisfájl (.kdbx) közvetlenül, a jelszavával; vagy CSV-export', 'the database file (.kdbx) directly, with its password; or a CSV export')}</li>
          <li><strong>Bitwarden:</strong> {tr('Eszközök › Széf exportálása, „.json” vagy „.csv” (nem a titkosított változat)', 'Tools › Export vault, “.json” or “.csv” (not the encrypted version)')}</li>
          <li><strong>1Password:</strong> {tr('Fájl › Exportálás, CSV formátum', 'File › Export, CSV format')}</li>
          <li><strong>Chrome, Edge:</strong> {tr('Beállítások › Jelszavak › Exportálás (CSV)', 'Settings › Passwords › Export (CSV)')}</li>
          <li><strong>Firefox:</strong> {tr('Jelszavak (about:logins) › ⋯ › Bejelentkezések exportálása (CSV)', 'Passwords (about:logins) › ⋯ › Export passwords (CSV)')}</li>
          <li>{tr('LastPass és más programok CSV-exportja is többnyire működik', 'CSV exports from LastPass and other apps mostly work too')}</li>
        </ul>
        {#if !impFile}
          <div><button class="btn primary" onclick={impPick}>{tr('Fájl kiválasztása…', 'Choose file…')}</button></div>
        {:else}
          <p><strong>{impFile.name}</strong></p>
          {#if impFile.kind === 'kdbx' && !impPlan}
            <form class="pwform" onsubmit={impPreview}>
              <label class="field"><span>{tr('A KeePass-adatbázis jelszava', 'Password of the KeePass database')}</span><input type="password" bind:value={impPw} autocomplete="off" /></label>
              <div class="btns">
                <button class="btn primary" type="submit" disabled={impBusy || !impPw}>{impBusy ? tr('Megnyitás…', 'Opening…') : tr('Megnyitás', 'Open')}</button>
                <button class="btn" type="button" onclick={() => impReset()}>{tr('Mégse', 'Cancel')}</button>
              </div>
            </form>
          {:else if impBusy && !impPlan}
            <p class="muted">{tr('Beolvasás…', 'Reading…')}</p>
          {:else if impPlan}
            <p>{tr('Felismert formátum', 'Detected format')}: <strong>{impPlan.source}</strong></p>
            <p>
              {tr(`${impPlan.new} új bejegyzés`, `${impPlan.new} new ${impPlan.new === 1 ? 'entry' : 'entries'}`)}{impPlan.with_totp ? tr(`, ebből ${impPlan.with_totp} 2FA-kulccsal`, `, ${impPlan.with_totp} with a 2FA key`) : ''}.
              {#if impPlan.duplicates}{tr(`${impPlan.duplicates} már megvan a széfben (vagy kétszer szerepel a fájlban), ezeket kihagyom.`, `${impPlan.duplicates} already in the vault (or listed twice in the file) will be skipped.`)}{/if}
            </p>
            {#if impPlan.sample.length}
              <p class="muted small">{tr('Például', 'For example')}: {impPlan.sample.join(', ')}{impPlan.new > impPlan.sample.length ? ', …' : ''}</p>
            {/if}
            <p class="muted small">{tr('Az importált bejegyzések nem kerülnek a fülre; a szerkesztőben egyenként feltehetők. A mappák és csoportok címkék lesznek.', 'Imported entries are not put on the tab; you can add them one by one in the editor. Folders and groups become tags.')}</p>
            <div class="btns">
              <button class="btn primary" onclick={impCommit} disabled={impBusy || impPlan.new === 0}>{impPlan.new === 0 ? tr('Nincs új bejegyzés', 'No new entries') : tr(`${impPlan.new} bejegyzés importálása`, impPlan.new === 1 ? 'Import 1 entry' : `Import ${impPlan.new} entries`)}</button>
              <button class="btn" onclick={() => impReset()}>{tr('Mégse', 'Cancel')}</button>
            </div>
            <p class="muted small">{tr('Import után töröld a kimentett fájlt, ha titkosítatlan (CSV vagy JSON): abban minden jelszó olvasható.', 'After importing, delete the exported file if it is unencrypted (CSV or JSON): every password in it is readable.')}</p>
          {:else}
            <div class="btns"><button class="btn" onclick={() => impReset()}>{tr('Másik fájl', 'Another file')}</button></div>
          {/if}
        {/if}
      </SettingsBlock>
    </SettingsCard>
  {:else if page === 'export'}
    <SettingsCard>
      <SettingsRow text={tr('Titkosított mentés', 'Encrypted backup')} hint={tr('A széf egy másolata, ugyanazzal a mesterjelszóval. Biztonságosan eltehető pendrive-ra vagy felhőbe.', 'A copy of the vault with the same master password. It is safe to keep on a USB stick or in the cloud.')} buttons><button class="btn primary" onclick={() => doExport('backup')}>{tr('Mentés fájlba…', 'Save to file…')}</button></SettingsRow>
      <SettingsRow text={tr('CSV-export', 'CSV export')} hint={tr('Más jelszókezelőbe költözéshez. A jelszavak titkosítatlanul kerülnek a fájlba.', 'For moving to another password manager. The passwords are written to the file unencrypted.')} buttons><button class="btn danger" onclick={() => doExport('csv')}>{tr('Export CSV-be…', 'Export to CSV…')}</button></SettingsRow>
    </SettingsCard>
  {:else if page === 'about'}
    <AboutCard
      app="Perecix Safe" version="{tr('verzió', 'version')} {status.version}" license={tr('Licenc: MIT', 'License: MIT')} result={updMsg}
      checkLabel={updBusy ? tr('Keresés…', 'Checking…') : tr('Frissítések keresése', 'Check for updates')} busy={updBusy} quitLabel={tr('Kilépés a programból', 'Quit the app')} oncheck={checkUpdate} onquit={() => api.quit()}
    >
      <SettingsBlock>
        <p class="muted small">{tr('A program indításkor és 6 óránként magától keres frissítést.', 'The app checks for updates by itself at startup and every 6 hours.')}</p>
        <p class="muted small">{tr('Titkosítás: Argon2id kulcsszármaztatás (64 MiB, 3 kör) és XChaCha20-Poly1305. A mesterjelszó és a nyers adatok soha nem hagyják el a gépet.', 'Encryption: Argon2id key derivation (64 MiB, 3 passes) and XChaCha20-Poly1305. The master password and the unencrypted data never leave this device.')}</p>
      </SettingsBlock>
    </AboutCard>
  {/if}
</SettingsPage>

<style>
  .btns {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
  }
  .formats {
    margin: 0 0 12px;
    padding-left: 18px;
    line-height: 1.6;
  }
  .small {
    font-size: 12.5px;
  }
  .pwform {
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: 380px;
  }
  .rk {
    font-size: 17px;
    padding: 14px;
    border: 2px dashed var(--accent-line);
    border-radius: 10px;
    background: var(--accent-softer);
    word-break: break-all;
    user-select: all;
  }
  .warn {
    color: var(--warn-ink);
    background: var(--warn-bg);
    padding: 10px 12px;
    border-radius: 9px;
    font-size: 13px;
  }
  .steps {
    margin: 0;
    padding-left: 20px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    line-height: 1.5;
  }
  .steps .mono {
    font-family: ui-monospace, Consolas, monospace;
    word-break: break-all;
  }
  .selectable {
    user-select: all;
    -webkit-user-select: all;
    cursor: text;
  }
  .problem {
    margin-bottom: 16px;
  }
  .add {
    display: flex;
    gap: 8px;
  }
  .add .input {
    flex: 0 1 280px;
  }
  /* Floating feedback: it does not push the content down when saving. */
  .msg {
    position: fixed;
    right: 20px;
    bottom: 20px;
    z-index: 50;
    max-width: min(460px, calc(100vw - 40px));
    background: var(--ok-bg);
    color: var(--ok-ink);
    padding: 10px 14px;
    border-radius: 9px;
    font-size: 13px;
    box-shadow: var(--shadow);
    pointer-events: none;
  }
</style>
