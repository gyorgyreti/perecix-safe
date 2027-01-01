// Texts about the connected apps, for the question (AppAsk.svelte) and the settings (Apps.svelte). Functions, because the language is
// not known yet when this file is loaded.
import { tr } from './i18n';
import type { AppLevel } from './api';

const fields = (): Record<string, string> => ({ username: tr('felhasználónév', 'username'), password: tr('jelszó', 'password'), code: tr('2FA-kód', '2FA code') });
export const fieldName = (f: string) => fields()[f] ?? f.replace(/^custom:/, '');

export const levels = (): Record<AppLevel, string> => ({
  admin: tr('Erősen ellenőrizhető: a fájljait csak rendszergazda írhatja át, és más program nem nyúlhat bele.', 'Can be checked well: only an administrator can change its files, and other programs can’t get into it.'),
  signed: tr('Jól ellenőrizhető: a macOS ellenőrzi az aláírását, és más programot nem enged bele.', 'Can be checked well: macOS checks its signature and keeps other programs out of it.'),
  weak: tr('Gyengén ellenőrizhető: más program átírhatja vagy belenyúlhat. Ezért minden olvasás előtt megkérdezlek.', 'Can’t be checked well: another program could change it or get into it. So you will be asked before every reading.'),
});

export const days = (): [number, string][] => [
  [30, tr('30 nap', '30 days')],
  [90, tr('90 nap', '90 days')],
  [365, tr('1 év', '1 year')],
  [0, tr('Nem jár le', 'It does not expire')],
];
export const minutes = (): [number, string][] => [
  [0, tr('Csak most', 'Only now')],
  [15, tr('15 percig', 'For 15 minutes')],
  [60, tr('1 óráig', 'For 1 hour')],
  [1440, tr('24 óráig', 'For 24 hours')],
  [-1, tr('Amíg a Safe le nem zár', 'Until the vault is locked')],
];
