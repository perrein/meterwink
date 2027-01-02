// Where the values are sent: Home Assistant, InfluxDB, a webhook.

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';
import { type Delivery, type Influx, type Mqtt, type State, type Webhook } from '../base/api';
import { change, saveSettings, useForm, useUnsaved } from '../parts/form';
import { Line } from '../parts/lines';
import { inside, t, written } from '../base/i18n';
import { config, detail, open, state } from '../base/store';
import { Button, Choice, Field, More, Row, Toggle } from '../parts/ui';

/** Chooses which photos are sent or kept. */
export const WhichPhotos = ({ label, value, set }: { label: string; value: Webhook['photo']; set: (value: Webhook['photo']) => void }) =>
  <Choice label={label} value={value} names={[['never', t`Never`], ['failures', t`When the reading fails`], ['always', t`Always`]]} set={set} />;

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

export const LINKS: Record<State['mqtt'], [string, string]> = {
  off: [t`Off`, 'soft'],
  connecting: [t`Connecting…`, 'soft busy-text'],
  connected: [t`Connected`, 'good'],
  refused: [t`Wrong user or password`, 'bad'],
  unreachable: [t`The server does not answer`, 'bad'],
};

export function delivery({ state, detail }: Delivery): [string, string] {
  switch (state) {
    case 'off': return [t`Off`, 'soft'];
    case 'waiting': return [t`Waiting for a reading`, 'soft'];
    case 'sent': return [t`Last value received`, 'good'];
    case 'failed': {
      if (detail?.startsWith('HTTP 401') || detail?.startsWith('HTTP 403')) return [t`Wrong user, password or key`, 'bad'];
      return [detail?.startsWith('HTTP') ? t`Refused: ${detail}` : t`The server does not answer`, 'bad'];
    }
  }
}

interface ServiceProps<T> {
  id: string; name: string; help: string; settings: T;
  /** Whether it can be turned on as it is. */
  known: boolean;
  /** How it goes, and how that looks. */
  link: [string, string];
  change: (enabled: boolean) => void;
  /** What it gets, once it is on. */
  sent: ComponentChildren;
  children: (done: () => void) => ComponentChildren;
}
/** A service: a switch, what it gets, and its form. */
function Service<T extends { enabled: boolean }>({ id, name, help, settings: { enabled }, known, link: [text, look], change, sent, children }: ServiceProps<T>) {
  const [wanted, want] = useState(false), [editing, edit] = useState(false), opened = detail.value === id;
  const form = !enabled || editing || look === 'bad', done = () => { edit(false); want(false); };
  return <Line id={id} name={name} value={enabled && inside(text)} warns={enabled && look === 'bad'} help={help} on={enabled || wanted && opened} set={on => {
    if (on && !known) { want(true); if (!opened) open(id); return; }
    done();
    if (on !== enabled) change(on);
  }}>
    {!state.value?.device.network && <p class="soft">{t`Without a network, nothing can be sent.`}</p>}
    {enabled && <>
      <Row label={t`State`}><strong class={look}>{text}</strong></Row>
      {sent}
      {!form && <div class="actions"><Button act={() => edit(true)}>{t`Change`}</Button></div>}
    </>}
    {form && children(done)}
  </Line>;
}

interface FormProps { enabled: boolean; changed: boolean; ready: boolean; save: () => Promise<unknown>; undo: () => void; done: () => void; children: ComponentChildren; help?: ComponentChildren }
/** The form of a service, which is only sent with its button. */
function ServiceForm({ enabled, changed, ready, save, undo, done, children, help }: FormProps) {
  useUnsaved(changed, save);
  return <form class="stack" onSubmit={e => e.preventDefault()}>
    {children}
    <div class="actions">
      <Button kind="main" type="submit" disabled={!ready || enabled && !changed} act={async () => { await save(); done(); }}>{enabled ? t`Save` : t`Connect`}</Button>
      {(enabled || changed) && <Button act={() => { undo(); done(); }}>{t`Cancel`}</Button>}
    </div>
    {help}
  </form>;
}

/** What to do in Home Assistant, before the first connection. */
const Guide = () => <More title={t`How to do it?`}><ol class="guide">
  <li>{t`In Home Assistant, install and start “Mosquitto broker”. An MQTT server that you already have works too.`}</li>
  <li>{t`Still there, add a user for the meter, in the settings of the people.`}</li>
  <li>{t`Here, type the address of Home Assistant and this user.`}</li>
  <li>{t`The meter appears by itself among its devices, ready for the energy dashboard.`}</li>
</ol></More>;

/** The topic of each value, and what was sent there last. */
function Sent({ topic }: { topic: string }) {
  const values = config.value?.values ?? [], { last = [], demo, demo_sent: sent } = state.value ?? {};
  /** The values here are not those that it has. */
  const apart = demo && !sent;
  return <>
    <div>{values.map(({ id, name, unit }, i) => {
      const value = last.find(last => last.id === id)?.value;
      return <Row key={id} label={values.length > 1 ? name : t`Value`} text={`${topic}/${i ? `${id}/` : ''}state`}>
        {!apart && value && <strong>{written(value)} {unit}</strong>}
      </Row>;
    })}</div>
    <p class="soft">{apart ? t`During the demonstration, it keeps the last value that it got.` : demo ? t`These values are made up.` : t`After each reading, with the flow, the time and whether the value is valid.`}</p>
  </>;
}

/** What the other services get. */
const Values = () => <div>{config.value!.values.map(({ id, name, unit }, _, all) => {
  const value = state.value?.last.find(last => last.id === id)?.value;
  return <Row key={id} label={all.length > 1 ? name : t`Value`}>{value ? `${written(value)} ${unit}` : '–'}</Row>;
})}</div>;

export function MqttLine({ settings, link }: { settings: Mqtt; link: State['mqtt'] }) {
  return <Service id="mqtt" name={t`Home Assistant`} help={t`The meter appears there by itself, ready for its energy dashboard. Both talk through MQTT.`} settings={settings} known={!!settings.server}
    link={LINKS[link]} change={enabled => change({ mqtt: { ...settings, enabled } })} sent={<Sent topic={settings.topic} />}>
    {done => <MqttForm settings={settings} done={done} />}
  </Service>;
}
function MqttForm({ settings, done }: { settings: Mqtt; done: () => void }) {
  const { form, change, text, secret, ...bar } = useForm(settings);
  const save = async () => {
    await saveSettings({ mqtt: { ...typed(form), enabled: true } });
    change({ password: undefined, certificate_key: undefined });
  };
  return <ServiceForm {...bar} enabled={settings.enabled} ready={!!form.server} save={save} done={done} help={!settings.enabled && <Guide />}>
    <Field label={t`Address`}><input {...text('server', 260)} placeholder="homeassistant.local" /></Field>
    <div class="pair">
      <Field label={t`User`}><input {...text('user', 128)} /></Field>
      <Field label={t`Password`}><input {...secret('password', !!settings.user)} /></Field>
    </div>
    <div><Toggle label={t`Add the meter to Home Assistant`} value={form.home_assistant} set={home_assistant => change({ home_assistant })} /></div>
    <More title={t`Topics and encryption`}>
      <Field label={t`Start of the topics`}><input {...text('topic', 64)} /></Field>
      {form.home_assistant && <Field label={t`Discovery prefix of Home Assistant`}><input {...text('discovery', 64)} placeholder="homeassistant" /></Field>}
      <div><Toggle label={t`Encrypted connection (TLS)`} value={form.encrypted} set={encrypted => change({ encrypted })} /></div>
      {form.encrypted && <Certificates text={text} stored={settings} />}
    </More>
  </ServiceForm>;
}

export function InfluxLine({ settings, link }: { settings: Influx; link: Delivery }) {
  return <Service id="influx" name="InfluxDB" help={t`A database that keeps every reading, for long charts.`} settings={settings} known={!!settings.server}
    link={delivery(link)} change={enabled => change({ influx: { ...settings, enabled } })} sent={<Values />}>
    {done => <InfluxForm settings={settings} done={done} />}
  </Service>;
}
function InfluxForm({ settings, done }: { settings: Influx; done: () => void }) {
  const { form, change, text, secret, ...bar } = useForm(settings), old = form.version === 1;
  const save = async () => { await saveSettings({ influx: { ...typed(form), enabled: true } }); change({ secret: undefined, certificate_key: undefined }); };
  return <ServiceForm {...bar} enabled={settings.enabled} ready={!!form.server} save={save} done={done}>
    <Choice label={t`Version`} value={old ? 1 : 2} names={[[2, '2, 3'], [1, '1']]} set={version => change({ version })} />
    <Field label={t`Address`}><input {...text('server', 256)} placeholder="http://192.168.1.20:8086" /></Field>
    <div class="pair">
      <Field label={old ? t`Database` : t`Bucket`}><input {...text('database', 256)} /></Field>
      {old ? <Field label={t`User`}><input {...text('user', 256)} /></Field>
        : <Field label={t`Organization`}><input {...text('organization', 256)} /></Field>}
    </div>
    <Field label={old ? t`Password` : t`Token`}><input {...secret('secret', !!settings.server)} /></Field>
    <More title={t`Names and encryption`}>
      <Field label={t`Measurement`}><input {...text('measurement', 256)} /></Field>
      <Field label={t`Field`}><input {...text('field', 256)} /></Field>
      {form.server.startsWith('https:') && <Certificates text={text} stored={settings} />}
    </More>
  </ServiceForm>;
}

export function WebhookLine({ settings, link }: { settings: Webhook; link: Delivery }) {
  return <Service id="webhook" name={t`Your own server`} help={t`It receives each reading as it comes, in JSON (webhook).`} settings={settings} known={!!settings.url}
    link={delivery(link)} change={enabled => change({ webhook: { ...settings, enabled } })} sent={<Values />}>
    {done => <WebhookForm settings={settings} done={done} />}
  </Service>;
}
function WebhookForm({ settings, done }: { settings: Webhook; done: () => void }) {
  const { form, change, text, secret, ...bar } = useForm(settings);
  const save = async () => { await saveSettings({ webhook: { ...typed(form), enabled: true } }); change({ key: undefined, password: undefined, certificate_key: undefined }); };
  return <ServiceForm {...bar} enabled={settings.enabled} ready={!!form.url} save={save} done={done}>
    <Field label={t`Address`}><input {...text('url', 256)} placeholder="https://example.com/meter" /></Field>
    <WhichPhotos label={t`Send the photo too`} value={form.photo} set={photo => change({ photo })} />
    <More title={t`Key, user and encryption`}>
      <Field label={t`Key (header APIKEY)`}><input {...secret('key', !!settings.url)} /></Field>
      <div class="pair">
        <Field label={t`User`}><input {...text('user', 256)} /></Field>
        <Field label={t`Password`}><input {...secret('password', !!settings.user)} /></Field>
      </div>
      {form.url.startsWith('https:') && <Certificates text={text} stored={settings} />}
    </More>
  </ServiceForm>;
}
