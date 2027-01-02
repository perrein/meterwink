// The networks that the device joins, one after the other.

import { signal } from '@preact/signals';
import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';
import { get, put, type Network, type State, type WifiSettings } from '../base/api';
import { t } from '../base/i18n';
import { config, page, state } from '../base/store';
import { Joining } from './joining';
import { Reach, byStrength, strength } from '../parts/reach';
import { Ask, attempt, Button, Dialog, Field, Icon, tell } from '../parts/ui';

/** Whether the device tried this open network and found no Internet behind it. */
const isDeadEnd = (name: string) => !!state.value?.device.wifi.nowhere.includes(name);

function Join({ network, back, trying }: { network: Network; back: () => void; trying?: (yes: boolean) => void }) {
  const [name, setName] = useState(network.name);
  const [password, setPassword] = useState('');
  const [joining, setJoining] = useState(false);
  const show = (yes: boolean) => { setJoining(yes); trying?.(yes); };
  if (joining) return <Joining name={name} again={() => show(false)} />;
  const check = () => {
    if (!name) throw new Error(t`Enter the name of the network.`);
    // Without it, an empty one would replace the one that the device knows. A hidden network may be open.
    if (network.name && network.secured && !password) throw new Error(t`Type the password of this network.`);
    if (password && password.length < 8) throw new Error(t`A Wi-Fi password has at least 8 characters.`);
  };
  const join = async () => {
    check();
    await put('network', { name, password });
    // This page would leave as soon as the device has a network, before saying that it worked.
    if (page.peek() === 'start') location.hash = 'start';
    show(true);
  };
  /** For the day the others are missing: a new router, another house. */
  const keep = async () => {
    check();
    await put('network', { name, password, later: true });
    await loadWifi();
    tell(t`${name} is kept. The device joins it when the others are missing.`);
    back();
  };
  const current = state.value?.device.network?.name;
  return <form class="stack" onSubmit={e => e.preventDefault()}>
    <Field label={t`Network`}><input value={name} maxLength={32} autocapitalize="none" onInput={e => setName(e.currentTarget.value)} /></Field>
    {isDeadEnd(network.name) && <p class="soft">{t`This network did not lead to the Internet. Choose it only if Home Assistant or your server is on it.`}</p>}
    {network.secured && <Field label={t`Password`}>
      <input type="password" value={password} maxLength={63} autocomplete="off" onInput={e => setPassword(e.currentTarget.value)} />
    </Field>}
    <div class="actions">
      <Button act={back}>{t`Choose another network`}</Button>
      {current && name !== current && page.value !== 'start' && <Button act={keep}>{t`Keep for later`}</Button>}
      <Button kind="main" type="submit" act={join}>{t`Join this network`}</Button>
    </div>
  </form>;
}

/** `wanted` is a network whose password has to be typed again. `trying` is told when the device goes to join one. `without`
 * is not worth choosing. */
export function Search({ wanted, trying, without }: { wanted?: string; trying?: (yes: boolean) => void; without?: string }) {
  const [networks, setNetworks] = useState<Network[] | null>(null);
  const [failed, setFailed] = useState('');
  const [chosen, setChosen] = useState<Network | null>(wanted ? { name: wanted, secured: true, signal: 0 } : null);
  const search = () => {
    setChosen(null);
    setNetworks(null);
    setFailed('');
    get<Network[]>('networks').then(found => setNetworks(found.filter(({ name }) => name !== without)), error => setFailed(error.message));
  };
  useEffect(() => { if (!wanted) search(); }, []);
  if (chosen) return <Join network={chosen} back={search} trying={trying} />;
  if (failed) return <><p class="message">{failed}</p><Button act={search}>{t`Search again`}</Button></>;
  if (!networks) return <p class="busy-text">{t`Searching for networks…`}</p>;
  return <>
    {networks.length ? <ul class="networks">{byStrength(networks).map(network => <li key={network.name}>
      <button type="button" onClick={() => setChosen(network)}>
        <Reach signal={network.signal} /><strong>{network.name}</strong><span>{isDeadEnd(network.name) ? t`no Internet` : strength(network.signal)}</span><Icon name={network.secured ? 'lock' : 'next'} />
      </button>
    </li>)}</ul> : <p>{t`No network found. The device only sees 2.4 GHz networks.`}</p>}
    <div class="actions">
      <Button act={() => setChosen({ name: '', secured: true, signal: 0 })}>{t`Hidden network`}</Button>
      <Button act={search}>{t`Search again`}</Button>
    </div>
  </>;
}

/** Where the pages are on the network of the device. */
export const OWN = 'http://192.168.71.1';

/** A long name goes on where a new word starts in it, instead of anywhere. */
const words = (name: string) => name.split(/(?<=[a-z0-9])(?=[A-Z])|(?<=[-_.])/).flatMap((word, i) => i ? [<wbr />, word] : [word]);

/** A network that the device tries, in its order. */
const Rung = ({ place, name, text, on, more, children }: { place: number; name: string; text: ComponentChildren; on?: boolean; more?: ComponentChildren; children?: ComponentChildren }) =>
  <li class={on ? 'on' : undefined}><i>{place}</i><span><strong>{words(name)}</strong><small>{text}</small></span>{children}{more && <div class="actions">{more}</div>}</li>;

/** The networks that the device tries one after the other, so that it always stays in reach. */
export function Ladder({ device, settings, again }: { again: (name: string) => void; device: State['device']; settings: WifiSettings }) {
  const [changed, setChanged] = useState<string | null>(null);
  const [forgetting, setForgetting] = useState<string | null>(null);
  const [protecting, setProtecting] = useState(false);
  const [password, setPassword] = useState('');
  const { known, alone, open, secured } = settings, { network, wifi } = device;
  const forget = (name: string) => saveWifi({ known: known.filter(other => other !== name) });
  const protect = async () => {
    if (password.length < 8) throw new Error(t`A Wi-Fi password has at least 8 characters.`);
    await saveWifi({ password });
    setProtecting(false);
    setPassword('');
    tell(t`The device is restarting.`);
  };
  return <>
    <ol class="ladder">
      {!alone && known.map((name, i) => <Rung key={name} place={i + 1} name={name} on={network?.name === name}
        text={network?.name === name ? <><Reach signal={network.signal} />{t`Connected, ${strength(network.signal)} signal`}</> : wifi.refused === name ? t`Refuses the password` : t`Known`}
        more={changed === name && <>
          {i > 0 && <Button act={() => saveWifi({ known: [name, ...known.filter(other => other !== name)] })}>{t`Prefer`}</Button>}
          <Button act={() => again(name)}>{t`Type its password`}</Button>
          {known.length > 1 && <Button act={() => { if (network?.name !== name) return forget(name); setForgetting(name); }} aria-label={t`Forget ${name}`}>{t`Forget`}</Button>}
        </>}>
        <Button aria-expanded={changed === name} aria-label={t`Change ${name}`} act={() => setChanged(changed === name ? null : name)}>{t`Change`}</Button>
      </Rung>)}
      {!alone && <Rung place={known.length + 1} name={t`An open network`} on={!!network && !known.includes(network.name)}
        text={<>
          {network && !known.includes(network.name) ? <><Reach signal={network.signal} />{t`Connected to ${network.name}, ${strength(network.signal)} signal`}</> : t`Only if it leads to the Internet`}
          {open && wifi.nowhere.length > 0 && <><br />{t`Tried last, without Internet: ${wifi.nowhere.join(', ')}`}</>}
        </>}>
        <input type="checkbox" class="switch" aria-label={t`Join an open network`} checked={open}
          onChange={e => attempt(saveWifi({ open: e.currentTarget.checked }))} />
      </Rung>}
      <Rung place={alone ? 1 : known.length + 2} name="Meter" on={wifi.own && !network} text={alone ? t`The network of the device, at ${OWN}` : t`The network of the device, always there as a last resort`}>
        <Button act={() => setProtecting(!protecting)}>{secured ? t`Password` : t`Protect`}</Button>
      </Rung>
    </ol>
    {alone && !secured && !config.value?.access.enabled && <p class="soft">{t`Everyone near the device can join “Meter” and open these pages: give this network or the pages a password.`}</p>}
    {open && !alone && !config.value?.access.enabled && <p class="soft">{t`Everyone on such a network can open these pages: give them a password.`}</p>}
    {protecting && <form class="stack note" onSubmit={e => e.preventDefault()}>
      <Field label={secured ? t`New password of the “Meter” network` : t`Password of the “Meter” network`}>
        <input type="password" value={password} maxLength={63} autocomplete="new-password" onInput={e => setPassword(e.currentTarget.value)} />
      </Field>
      <div class="actions">
        {secured && <Button act={() => saveWifi({ password: '' })}>{t`Remove the password`}</Button>}
        <Button kind="main" type="submit" disabled={!password} act={protect}>{t`Save and restart`}</Button>
      </div>
    </form>}
    {forgetting !== null && <Ask title={t`Forget ${forgetting}?`} yes={t`Forget`} danger close={() => setForgetting(null)} act={async () => { await forget(forgetting); setChanged(null); }}>
      <p>{t`The device is connected through this network. It goes on to the next one.`}</p>
    </Ask>}
  </>;
}

/** Kept from one visit of the page to the next. */
export const stored = signal<WifiSettings | null>(null);
export const loadWifi = async () => { stored.value = await get<WifiSettings>('wifi'); };

/** What is not told stays as it is. */
export async function saveWifi(part: Partial<WifiSettings> & { password?: string }) {
  const { known, alone, open } = stored.peek()!;
  try { await put('wifi', { known, alone, open, ...part }); } finally { await loadWifi(); }
}

/** An open network that the device joined by itself. */
export const strayOf = ({ network, wifi }: State['device']) => network && !wifi.chosen ? network.name : null;

/** What is wrong with the network, before all the rest. */
export function WifiProblem({ device, again }: { device: State['device']; again: (name: string) => void }) {
  const { refused } = device.wifi, stray = strayOf(device);
  if (!refused && !stray) return null;
  return <div class="message">
    <h2>{refused ? t`${refused} refuses the password` : t`Nobody chose this network`}</h2>
    <p>{!stray ? t`Type it again.` : refused ? t`Meanwhile, the device uses ${stray}, an open network. The “Meter” network stays too.`
      : t`${stray} is open, and none of yours was there. The “Meter” network stays too.`}</p>
    <div class="actions">
      {refused && <Button kind="strong" act={() => again(refused)}>{t`Type its password`}</Button>}
      {stray && <Button act={async () => { await put('network', { name: stray, password: '' }); tell(t`The device is restarting.`); }}>{t`Keep ${stray}`}</Button>}
    </div>
  </div>;
}

/** Joins a network, or keeps it for later. */
export const JoinDialog = ({ wanted, close }: { wanted?: string; close: () => void }) => <Dialog close={close}>
  <div class="between"><h2>{t`Join a network`}</h2><Button act={close}>{t`Close`}</Button></div>
  <Search wanted={wanted} />
</Dialog>;
