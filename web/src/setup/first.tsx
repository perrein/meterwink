// What the first setup asks besides the photo and its frames: what the meter counts, where the values go,
// and who may open the pages.

import { config, state } from '../base/store';
import type { ValueConfig } from '../base/api';
import { t } from '../base/i18n';
import { saveSettings, useForm } from '../parts/form';
import { Button, Field, Icon, Row } from '../parts/ui';
import { LINKS, typed } from '../device/services';
import { LostPassword } from '../device/care';
import { save, type StepProps } from './work';

type Kind = ValueConfig['kind'];
/** With the units that such meters show, the usual one first. */
export const KINDS: Record<Kind, [name: string, units: string[]]> = {
  water: [t`Water`, ['m³', 'L', 'gal', 'ft³']],
  gas: [t`Gas`, ['m³', 'ft³', 'kWh']],
  energy: [t`Energy`, ['kWh', 'MWh', 'GJ']],
  other: [t`Something else`, []],
};

export function KindStep({ head, work, change, next }: StepProps) {
  const value = work.draft.values[0]!, units = KINDS[value.kind][1];
  const choose = (kind: Kind) => {
    value.kind = kind;
    // One that suits the other kind too stays.
    if (KINDS[kind][1].length && !KINDS[kind][1].includes(value.unit)) value.unit = KINDS[kind][1][0]!;
    change();
  };
  const set = (unit: string) => { value.unit = unit; change(); };
  return <div class="work ask">
    {head}
    <div class="choices kinds" role="group" aria-label={t`The meter counts`}>{(Object.keys(KINDS) as Kind[]).map(kind =>
      <Button key={kind} aria-pressed={kind === value.kind} act={() => choose(kind)}><Icon name={kind} /><strong>{KINDS[kind][0]}</strong></Button>)}
    </div>
    <section>
      <h2>{t`Unit`}</h2>
      <p class="soft">{t`It is written next to the digits.`}</p>
      <div class="actions units">
        {units.length > 0 && <div class="chips">{units.map(unit => <Button key={unit} aria-pressed={unit === value.unit} act={() => set(unit)}>{unit}</Button>)}</div>}
        <input aria-label={units.length ? t`Another unit` : t`Unit`} placeholder={units.length ? t`another` : ''} value={units.includes(value.unit) ? '' : value.unit}
          maxLength={6} autocapitalize="none" autocomplete="off" spellcheck={false} onInput={e => set(e.currentTarget.value.trim())} />
      </div>
    </section>
    <div class="dock"><Button kind="main" disabled={!value.unit} act={async () => { await save(work); next(); }}>{t`Next`}</Button></div>
  </div>;
}

/** Home Assistant, with only what it needs. */
export function HomeStep({ head, work, next }: StepProps) {
  const { form, change, text, secret, changed } = useForm(config.value!.mqtt);
  const connect = async () => {
    if (!form.server) throw new Error(t`Enter the name or the address of the server.`);
    await saveSettings({ mqtt: { ...typed(form), enabled: true } });
    change({ password: undefined, certificate_key: undefined });
    // Going back to the frames must not undo it.
    work.draft.mqtt = config.peek()!.mqtt;
  };
  const link = state.value!.mqtt, [name, look] = LINKS[link], done = link === 'connected' && !changed;
  return <div class="work ask">
    {head}
    <p>{t`The meter appears there by itself, ready for its energy dashboard. Both talk through MQTT.`}</p>
    <form class="stack" onSubmit={e => e.preventDefault()}>
      <Field label={t`Server`}><input {...text('server', 260)} placeholder="homeassistant.local" /></Field>
      <div class="pair">
        <Field label={t`User`}><input {...text('user', 128)} /></Field>
        <Field label={t`Password`}><input {...secret('password', !!config.value!.mqtt.user)} /></Field>
      </div>
      {link !== 'off' && <div role="status"><Row label={t`State`}><strong class={look}>{name}</strong></Row></div>}
      <p class="soft">{t`The user is the one made for MQTT in Home Assistant. Another database or your own server can be set later, in the settings.`}</p>
      <div class="dock">
        {!done && <Button act={next}>{t`Skip`}</Button>}
        {done ? <Button kind="main" act={next}>{t`Next`}</Button> : <Button kind="main" type="submit" act={connect}>{t`Connect`}</Button>}
      </div>
    </form>
  </div>;
}

/** The last one: from now on, the pages may ask for a password. */
export function PasswordStep({ head, work, next }: StepProps) {
  const { access, name } = config.value!;
  const { form, text, secret, changed, undo } = useForm(access);
  const protect = async () => {
    if ((form.password?.length ?? 0) < 8) throw new Error(t`Choose a password of at least 8 characters.`);
    await saveSettings({ access: { ...form, enabled: true } });
    work.draft.access = config.peek()!.access;
    next();
  };
  return <div class="work ask">
    {head}
    <p>{t`Without a password, everyone on your network can open these pages. With one, the browser asks for it at the first visit.`}</p>
    <form class="stack" onSubmit={e => e.preventDefault()}>
      <div class="pair">
        <Field label={t`User`}><input {...text('user', 64)} /></Field>
        <Field label={t`Password`}><input {...secret('password', access.enabled)} /></Field>
      </div>
      <LostPassword />
      <div><Row label={t`To come back here`} text={<a href={`http://${name}.local`}>http://{name}.local</a>} /></div>
      <div class="dock">
        <Button act={() => { undo(); next(); }}>{t`Skip`}</Button>
        <Button kind="main" type="submit" disabled={!changed} act={protect}>{t`Protect`}</Button>
      </div>
    </form>
  </div>;
}
