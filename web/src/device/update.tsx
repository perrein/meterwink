// New versions of the firmware: from GitHub, or from a file.

import { useEffect, useState } from 'preact/hooks';
import { get, post, send, type Config, type State } from '../base/api';
import { Drop } from './care';
import { SaveBar, saveSettings, useForm } from '../parts/form';
import { duration, t } from '../base/i18n';
import { refresh } from '../base/store';
import { Button, Dialog, More, Row } from '../parts/ui';

/** Waits for the device to have started again: its key is then another one. */
async function restarted(before: string | null) {
  const end = Date.now() + 60000;
  while (Date.now() < end) {
    await new Promise(done => setTimeout(done, 2000));
    const state = await get<State>('state').catch(() => null);
    if (state && state.live !== before) return true;
  }
  return false;
}

const LOST = t`The device did not come back. Restart it, it then uses the old version again if the new one does not work.`;

/** `part` from 0 to 1. At the end, the device checks everything and restarts. */
const Progress = ({ part, text }: { part: number; text: string }) => <>
  <div class="progress"><i style={{ transform: `scaleX(${part})` }} /></div>
  <p role="status">{part < 1 ? text : t`The device is restarting.`}</p>
</>;

export function UpdateSection({ state, settings }: { state: State; settings: Config }) {
  const { update } = state;
  return <>
    {update.releases ? <>
      <Online update={update} releases={update.releases} live={state.live} />
      <Habit settings={settings} />
    </> : <section>
      <p>{t`This version was not published on GitHub: it does not know where to look for the next ones.`}</p>
      <div class="actions"><button type="button" class="main" disabled>{t`Look for a new version`}</button></div>
    </section>}
    <section><More title={t`Install a file`}><FromFile live={state.live} /></More></section>
  </>;
}

function Online({ update, releases, live }: { update: State['update']; releases: string; live: string | null }) {
  const { doing, part, found, looked, error, failed } = update;
  const [lost, setLost] = useState(false);
  const installing = doing === 'installing', ending = installing && part === 100;
  // The page itself comes from the new version.
  useEffect(() => {
    if (!ending) return;
    restarted(live).then(back => { if (back) location.reload(); else setLost(true); });
  }, [ending]);
  const look = async () => { await post('release'); await refresh(); };
  const minutes = looked === null ? null : Math.max(0, Date.now() / 1000 - looked) / 60;
  return <section>
    {lost && <p class="message">{LOST}</p>}
    {failed && !installing && <p class="message"><strong>{t`Version ${failed} did not work`}</strong>{t`The device went back to the one before by itself. It waits for the next version.`}</p>}
    {error && !doing && <p class="message"><strong>{found ? t`The version could not be installed` : t`GitHub did not answer`}</strong>{error}</p>}
    {installing ? <>
      <h2>{t`Version ${found!} is being installed`}</h2>
      <Progress part={(part ?? 0) / 100} text={t`The device downloads it. Do not switch it off.`} />
    </> : found ? <>
      <h2>{t`Version ${found} is available`}</h2>
      <p>{t`It takes a minute. The device then restarts, and keeps everything.`}</p>
      <div class="actions">
        <Button kind="main" act={async () => { await post('release/install'); await refresh(); }}>{t`Install`}</Button>
        <a class="button" href={`${releases}/tag/v${found}`} target="_blank" rel="noreferrer">{t`What changes`}</a>
      </div>
    </> : <>
      <p>{doing ? t`Looking on GitHub…` : minutes === null ? t`The device has not looked on GitHub yet.`
        : t`This is the last version, checked ${minutes < 1 ? t`just now` : t`${duration(minutes * 60)} ago`}.`}</p>
      <div class="actions"><Button kind="main" act={look} disabled={!!doing} aria-busy={!!doing}>{t`Look for a new version`}</Button></div>
    </>}
  </section>;
}

function Habit({ settings }: { settings: Config }) {
  const { form, change, text: _, secret: __, ...bar } = useForm({ updates: settings.updates });
  return <section><form class="stack" onSubmit={e => e.preventDefault()}>
    <Row label={t`New version`} control>
      <select value={form.updates} onChange={e => change({ updates: e.currentTarget.value as Config['updates'] })}>
        <option value="tell">{t`Tell me`}</option>
        <option value="install">{t`Install it by itself`}</option>
        <option value="never">{t`Never look for one`}</option>
      </select>
    </Row>
    <p class="soft">{form.updates === 'install' ? t`Once a day, and only when nobody has these pages open.`
      : form.updates === 'tell' ? t`The device asks GitHub once a day. Nothing about you or your meter is sent.`
      : t`The device then never contacts GitHub by itself.`}</p>
    <SaveBar {...bar} save={() => saveSettings(form)} />
  </form></section>;
}

function FromFile({ live }: { live: string | null }) {
  const [file, setFile] = useState<File | null>(null);
  const [part, setPart] = useState<number | null>(null);
  const [failed, setFailed] = useState('');
  const update = async () => {
    setFailed('');
    setPart(0);
    try {
      await send('update', file!, setPart);
      if (!await restarted(live)) throw new Error(LOST);
      location.reload();
    } catch (error) {
      setFailed((error as Error).message);
      setPart(null);
    }
  };
  return <>
    <Drop accept=".bin" kind="main" text={t`Drop the file of the new version here`} touch={t`The file of the new version`} pick={chosen => { setFailed(''); setFile(chosen); }} />
    <p class="soft">{t`If the new version does not start, the device uses the old one again by itself.`}</p>
    {file && <Dialog close={() => { if (part === null) setFile(null); }}>
      <h2>{t`Install this version?`}</h2>
      <p class="soft">{file.name}</p>
      {failed && <p class="message">{failed}</p>}
      {part === null ? <div class="actions">
        <Button act={() => setFile(null)}>{t`Cancel`}</Button>
        <Button kind="main" act={update}>{t`Install`}</Button>
      </div> : <Progress part={part} text={t`Sending… do not switch off the device.`} />}
    </Dialog>}
  </>;
}
