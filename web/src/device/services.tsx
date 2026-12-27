// Where the values are sent: Home Assistant, InfluxDB, a webhook.

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';
import { type Delivery, type Influx, type Mqtt, type State, type Webhook } from '../base/api';
import { SaveBar, saveSettings, useForm } from '../parts/form';
import { t, written } from '../base/i18n';
import { config, state } from '../base/store';
import { Button, Field, More, Row, Toggle } from '../parts/ui';

/** Chooses which photos are sent or kept. */
export function WhichPhotos({ label, value, set }: { label: string; value: Webhook['photo']; set: (value: Webhook['photo']) => void }) {
  return <Row label={label} control>
    <select value={value} onChange={e => set(e.currentTarget.value as Webhook['photo'])}>
      <option value="never">{t`Never`}</option>
      <option value="failures">{t`When the reading fails`}</option>
      <option value="always">{t`Always`}</option>
    </select>
  </Row>;
}

/** The certificates of an encrypted connection. */
function Certificates<T extends { certificate: string }>({ text, stored }: { text: (key: 'authority' | 'certificate' | 'certificate_key', longest: number) => object; stored: T }) {
  const [own, setOwn] = useState(stored.certificate !== '');
  return <>
    <Field label={t`Certificate of your own authority (PEM), if the server does not have a public one`}>
      <textarea {...text('authority', 8192)} rows={3} placeholder="-----BEGIN CERTIFICATE-----" />
    </Field>
    {own ? <>
      <Field label={t`Certificate of the device (PEM)`}>
        <textarea {...text('certificate', 8192)} rows={3} placeholder="-----BEGIN CERTIFICATE-----" />
      </Field>
      <Field label={t`Private key of this certificate (PEM)`}>
        <textarea {...text('certificate_key', 8192)} rows={3} placeholder={stored.certificate ? t`unchanged` : '-----BEGIN PRIVATE KEY-----'} />
      </Field>
    </> : <Button act={() => setOwn(true)}>{t`The server asks for a certificate`}</Button>}
  </>;
}

/** An empty key means that nobody typed any: the device keeps the one it has. */
export const typed = <T extends { certificate_key?: string }>(form: T) => ({ ...form, certificate_key: form.certificate_key || undefined });

const OFF = t`Off`;

interface SectionProps { title?: string; about?: string; name: string; look: string; enabled: boolean; enable: (enabled: boolean) => void; children: ComponentChildren }
const Section = ({ title, about, name, look, enabled, enable, children }: SectionProps) =>
  <form class="stack" onSubmit={e => e.preventDefault()}>
    {title && <h2>{title}</h2>}
    <div>
      {/* Off is what the switch already says. */}
      {name !== OFF && <Row label={t`State`}><strong class={look}>{name}</strong></Row>}
      <Toggle label={t`Send the values`} text={about} value={enabled} set={enable} />
    </div>
    {children}
  </form>;

/** What to do in Home Assistant, before the first connection. */
const Guide = () => <div class="aside">
  <h2>{t`In four steps`}</h2>
  <ol class="guide">
    <li>{t`In Home Assistant, install and start “Mosquitto broker”. An MQTT server that you already have works too.`}</li>
    <li>{t`Still there, add a user for the meter, in the settings of the people.`}</li>
    <li>{t`Here, turn on “Send the values”, and type the address of Home Assistant and this user.`}</li>
    <li>{t`The meter appears by itself among its devices, ready for the energy dashboard.`}</li>
  </ol>
</div>;

/** The topic of each value, and what was sent there last. */
function Sent({ topic }: { topic: string }) {
  const values = config.value?.values ?? [], { last = [], demo, demo_sent: sent } = state.value ?? {};
  /** The values here are not those that it has. */
  const apart = demo && !sent;
  return <div class="aside">
    <h2>{t`What Home Assistant gets`}</h2>
    <div>{values.map(({ id, name, unit }, i) => {
      const value = last.find(last => last.id === id)?.value;
      return <Row key={id} label={values.length > 1 ? name : t`Value`} text={`${topic}/${i ? `${id}/` : ''}state`}>
        {!apart && value && <strong>{written(value)} {unit}</strong>}
      </Row>;
    })}</div>
    <p class="soft">{apart ? t`During the demonstration, it keeps the last value that it got.` : demo ? t`These values are made up.` : t`After each reading, with the flow, the time and whether the value is valid.`}</p>
  </div>;
}

export const LINKS: Record<State['mqtt'], [string, string]> = {
  off: [OFF, 'soft'],
  connecting: [t`Connecting…`, 'soft busy-text'],
  connected: [t`Connected`, 'good'],
  refused: [t`Wrong user or password`, 'bad'],
  unreachable: [t`The server does not answer`, 'bad'],
};

export function MqttSection({ settings, link }: { settings: Mqtt; link: State['mqtt'] }) {
  const { form, change, text, secret, ...bar } = useForm(settings);
  const save = async () => {
    if (form.enabled && !form.server) throw new Error(t`Enter the name or the address of the server.`);
    await saveSettings({ mqtt: typed(form) });
    change({ password: undefined, certificate_key: undefined });
  };
  const [name, look] = LINKS[link];
  return <section class="beside"><div><Section name={name} look={look} enabled={form.enabled} enable={enabled => change({ enabled })}>
    {form.enabled && <>
      <Field label={t`Server`}><input {...text('server', 260)} placeholder="homeassistant.local" /></Field>
      <div class="pair">
        <Field label={t`User`}><input {...text('user', 128)} /></Field>
        <Field label={t`Password`}><input {...secret('password', !!settings.user)} /></Field>
      </div>
      <div>
        <Toggle label={t`Add the meter to Home Assistant`} value={form.home_assistant} set={home_assistant => change({ home_assistant })} />
      </div>
      <More title={t`Advanced settings`}>
        <Field label={t`Start of the topics`}><input {...text('topic', 64)} /></Field>
        {form.home_assistant && <Field label={t`Discovery prefix of Home Assistant`}><input {...text('discovery', 64)} placeholder="homeassistant" /></Field>}
        <Toggle label={t`Encrypted connection (TLS)`} value={form.encrypted} set={encrypted => change({ encrypted })} />
        {form.encrypted && <Certificates text={text} stored={settings} />}
      </More>
    </>}
    <SaveBar {...bar} save={save} />
  </Section></div>
    {settings.enabled ? <Sent topic={settings.topic} /> : <Guide />}
  </section>;
}

function delivery({ state, detail }: Delivery): [string, string] {
  switch (state) {
    case 'off': return [OFF, 'soft'];
    case 'waiting': return [t`Waiting for a reading`, 'soft'];
    case 'sent': return [t`Last value received`, 'good'];
    case 'failed': {
      if (detail?.startsWith('HTTP 401') || detail?.startsWith('HTTP 403')) return [t`Wrong user, password or key`, 'bad'];
      return [detail?.startsWith('HTTP') ? t`Refused: ${detail}` : t`The server does not answer`, 'bad'];
    }
  }
}

export function InfluxSection({ settings, link }: { settings: Influx; link: Delivery }) {
  const { form, change, text, secret, ...bar } = useForm(settings);
  const save = async () => { await saveSettings({ influx: typed(form) }); change({ secret: undefined, certificate_key: undefined }); };
  const [name, look] = delivery(link), old = form.version === 1;
  return <section><Section title="InfluxDB" about={t`A database that keeps every reading, for long charts.`} name={name} look={look} enabled={form.enabled} enable={enabled => change({ enabled })}>
    {form.enabled && <>
      <Row label={t`Version`} control>
        <select value={form.version} onChange={e => change({ version: Number(e.currentTarget.value) })}>
          <option value={2}>2, 3</option>
          <option value={1}>1</option>
        </select>
      </Row>
      <Field label={t`Address`}><input {...text('server', 256)} placeholder="http://192.168.1.20:8086" /></Field>
      <Field label={old ? t`Database` : t`Bucket`}><input {...text('database', 256)} /></Field>
      {old ? <Field label={t`User`}><input {...text('user', 256)} /></Field>
        : <Field label={t`Organization`}><input {...text('organization', 256)} /></Field>}
      <Field label={old ? t`Password` : t`Token`}><input {...secret('secret', !!settings.server)} /></Field>
      <More title={t`Advanced settings`}>
        <Field label={t`Measurement`}><input {...text('measurement', 256)} /></Field>
        <Field label={t`Field`}><input {...text('field', 256)} /></Field>
        {form.server.startsWith('https:') && <Certificates text={text} stored={settings} />}
      </More>
    </>}
    <SaveBar {...bar} save={save} />
  </Section></section>;
}

export function WebhookSection({ settings, link }: { settings: Webhook; link: Delivery }) {
  const { form, change, text, secret, ...bar } = useForm(settings);
  const save = async () => { await saveSettings({ webhook: typed(form) }); change({ key: undefined, password: undefined, certificate_key: undefined }); };
  const [name, look] = delivery(link);
  return <section><Section title={t`Your own server (webhook)`} about={t`It receives each reading as it comes, with the photo if you want.`} name={name} look={look} enabled={form.enabled} enable={enabled => change({ enabled })}>
    {form.enabled && <>
      <p class="soft">{t`Each reading is sent to this address, in JSON.`}</p>
      <Field label={t`Address`}><input {...text('url', 256)} placeholder="https://example.com/meter" /></Field>
      <WhichPhotos label={t`Send the photo too`} value={form.photo} set={photo => change({ photo })} />
      <More title={t`Advanced settings`}>
        <Field label={t`Key (header APIKEY)`}><input {...secret('key', !!settings.url)} /></Field>
        <Field label={t`User`}><input {...text('user', 256)} /></Field>
        <Field label={t`Password`}><input {...secret('password', !!settings.user)} /></Field>
        {form.url.startsWith('https:') && <Certificates text={text} stored={settings} />}
      </More>
    </>}
    <SaveBar {...bar} save={save} />
  </Section></section>;
}
