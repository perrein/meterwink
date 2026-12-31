// How strong a Wi-Fi network is, as bars: seen at once, before the name is read.

import type { Network } from '../base/api';
import { t } from '../base/i18n';

/** From 1 to 4. */
const level = (dbm: number) => dbm > -60 ? 4 : dbm > -70 ? 3 : dbm > -80 ? 2 : 1;
export const strength = (dbm: number) => [t`very weak`, t`weak`, t`good`, t`excellent`][level(dbm) - 1]!;

/** The strongest first. */
export const byStrength = (networks: Network[]) => [...networks].sort((a, b) => b.signal - a.signal);

/** `alone`: without the same in words next to it. */
export const Reach = ({ signal, alone }: { signal: number; alone?: boolean }) =>
  <svg class="reach" viewBox="0 0 24 20" {...alone ? { role: 'img', 'aria-label': strength(signal) } : { 'aria-hidden': true }}>
    {[0, 1, 2, 3].map(i => <rect key={i} class={i < level(signal) ? 'on' : undefined} x={i * 6.25 + .5} y={14 - i * 4.5} width="4.25" height={5.5 + i * 4.5} rx="1.25" />)}
  </svg>;
