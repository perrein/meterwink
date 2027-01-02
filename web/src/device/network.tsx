// The network of the device: how it is reached, and who may open its pages.

import { useEffect, useState } from 'preact/hooks';
import type { Config } from '../base/api';
import { t } from '../base/i18n';
import { detail, open } from '../base/store';
import { SaveBar, Written, change, saveSettings, useForm, useUnsaved } from '../parts/form';
import { Glance, Line, Lines, Rest, type PartProps } from '../parts/lines';
import { strength } from '../parts/reach';
import { Ask, Button, Field, Icon, Wait, attempt, tell } from '../parts/ui';
import { AddressLine } from './address';
import { LostPassword } from './care';
import { LossesLine } from './connection';
import { JoinDialog, Ladder, OWN, WifiProblem, loadWifi, saveWifi, stored, strayOf } from './wifi';

function NameLine({ name }: { name: string }) {
  const { form, change, text, secret: _, ...bar } = useForm({ name });
  return <Line id="name" name={t`Name`} value={`${name}.local`} help={t`The device answers at ${`http://${form.name}.local`}. Give another name to each one.`}>
    <form class="stack" onSubmit={e => e.preventDefault()}>
      <Field label={t`Name on the network`}><input {...text('name', 32)} onInput={e => change({ name: e.currentTarget.value.trim().toLowerCase() })} /></Field>
      <SaveBar {...bar} save={() => saveSettings(form)} />
    </form>
  </Line>;
}

function PasswordForm({ settings }: { settings: Config['access'] }) {
  const { form, change, text, secret, undo, changed } = useForm(settings), { enabled } = settings;
  const save = async () => {
    if (!enabled && (form.password?.length ?? 0) < 8) throw new Error(t`Choose a password of at least 8 characters.`);
    await saveSettings({ access: { ...form, enabled: true } });
    change({ password: undefined });
  };
  useUnsaved(changed, save);
  return <form class="stack" onSubmit={e => e.preventDefault()}>
    <div class="pair">
      <Field label={t`User`}><input {...text('user', 64)} /></Field>
      <Field label={enabled ? t`New password` : t`Password, at least 8 characters`}><input {...secret('password', enabled)} /></Field>
    </div>
    <div class="actions">
      <Button kind="main" type="submit" disabled={enabled ? !changed : !form.password} act={save}>{enabled ? t`Save` : t`Protect these pages`}</Button>
      {changed && <Button act={undo}>{t`Cancel`}</Button>}
    </div>
    <LostPassword />
  </form>;
}

function PasswordLine({ settings }: { settings: Config['access'] }) {
  const [wanted, want] = useState(false), [asking, setAsking] = useState(false), { enabled } = settings;
  return <Line id="password" name={t`Password`} value={enabled ? t`protected` : t`none`} help={enabled ? t`These pages ask for a password.` : t`Everyone on your network can open these pages.`}
    on={enabled || wanted && detail.value === 'password'} set={on => {
      if (enabled) setAsking(true);
      else { want(on); open(on ? 'password' : ''); }
    }}>
    <PasswordForm settings={settings} />
    {asking && <RemovePassword settings={settings} close={() => setAsking(false)} />}
  </Line>;
}
const RemovePassword = ({ settings, close }: { settings: Config['access']; close: () => void }) =>
  <Ask title={t`Remove the password?`} yes={t`Remove the password`} danger close={close} act={() => saveSettings({ access: { ...settings, enabled: false } })}>
    <p>{t`Everyone on your network can then open these pages.`}</p>
  </Ask>;

export function NetworkPart({ device: { device }, settings }: PartProps) {
  const [joining, setJoining] = useState<{ wanted?: string } | null>(null), [asking, setAsking] = useState(false);
  useEffect(() => { attempt(loadWifi()); }, []);
  const { network, wifi, address } = device, again = (wanted: string) => setJoining({ wanted });
  const names = { address: t`Fixed address`, time: t`Time server`, alone: t`Live without Wi-Fi` };
  return <>
    <WifiProblem device={device} again={again} />
    <Glance facts={network ? [
      [strength(network.signal), t`signal of ${network.name}`],
      [address, device.fixed_address ? t`fixed address` : t`address`],
      [String(wifi.losses), t`lost connections in 24 hours`],
    ] : [['Meter', t`its own network`], [OWN.slice(7), t`address`]]}>
      <Button act={() => setJoining({})}><Icon name="plus" />{t`Add a network`}</Button>
      {!wifi.alone && <a class="button" href="#device/network/losses">{t`See the lost connections`}</a>}
    </Glance>
    <Lines>
      <Line id="wifi" name={t`Wi-Fi`} warns={!!wifi.refused || !!strayOf(device)} value={wifi.refused ? t`password refused` : network ? `${network.name}, ${strength(network.signal)}` : t`without a router`}
        help={wifi.alone ? t`The device only keeps its own network.` : t`The device tries these networks in their order. When one is missing or refuses the password, it goes on to the next one, and comes back as soon as it can.`}>
        {stored.value ? <Ladder device={device} settings={stored.value} again={again} /> : <Wait />}
        <div class="actions"><Button kind="main" act={() => setJoining({})}><Icon name="plus" />{t`Add a network`}</Button></div>
      </Line>
      <NameLine name={settings.name} />
      {!wifi.alone && <LossesLine wifi={wifi} />}
      <PasswordLine settings={settings.access} />
      <Rest names={names}>
        <AddressLine name={names.address} device={device} />
        <Line id="time" name={names.time} value={settings.time_server || 'pool.ntp.org'} help={t`Where the device gets the time.`}>
          <Field label={t`Address`}><Written value={settings.time_server} maxLength={64} placeholder="pool.ntp.org" set={time_server => change({ time_server })} /></Field>
        </Line>
        <Line id="alone" name={names.alone} on={wifi.alone} stuck={!stored.value} set={alone => { if (alone) setAsking(true); else setJoining({}); }} help={t`For a cellar or a shed without any network`} />
      </Rest>
    </Lines>
    {joining && <JoinDialog wanted={joining.wanted} close={() => setJoining(null)} />}
    {asking && <Ask title={t`Live without Wi-Fi?`} yes={t`Live without Wi-Fi`} close={() => setAsking(false)} act={async () => { await saveWifi({ alone: true }); tell(t`The device is restarting.`); }}>
      <p>{t`The device restarts and only keeps its own network, “Meter”. To see the meter, join it with your phone and open`} <strong>{OWN}</strong>.</p>
      <p class="soft">{t`Nothing is sent to Home Assistant or to other services. After a power cut, the clock is only right again once you open these pages.`}</p>
    </Ask>}
  </>;
}

/** What the menu says of it. */
export const networkState = ({ device: { device: { wifi, network } } }: PartProps) =>
  wifi.refused ? t`password refused` : network ? `${network.name}, ${strength(network.signal)}` : t`without a router`;
