// New versions of the firmware: from GitHub, or from a file.

import { useEffect, useState } from 'preact/hooks';
import { get, post, send, type State } from '../base/api';
import { Drop } from './care';
import { change } from '../parts/form';
import { Line, type PartProps } from '../parts/lines';
import { duration, t } from '../base/i18n';
import { open, refresh } from '../base/store';
import { Button, Choice, Dialog, More } from '../parts/ui';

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

const look = async () => { await post('release'); await refresh(); };
const install = async () => { await post('release/install'); await refresh(); };

export function UpdateLine({ device: { update, version, live }, settings: { updates } }: PartProps) {
  const { releases, doing, part, found, looked, error, failed } = update;
  const [lost, setLost] = useState(false);
  const installing = doing === 'installing', ending = installing && part === 100;
  // The page itself comes from the new version.
  useEffect(() => {
    if (!ending) return;
    restarted(live).then(back => { if (back) location.reload(); else setLost(true); });
  }, [ending]);
  const minutes = looked === null ? null : Math.max(0, Date.now() / 1000 - looked) / 60;
  const wrong = error && !doing;
  return <Line id="update" name={t`Update`} warns={!!found && !installing} value={installing ? t`being installed` : found ? t`${found} available` : t`version ${version}`}
    quick={releases && !installing && (found ? <Button kind="main" act={async () => { open('update'); await install(); }}>{t`Install`}</Button>
      : <Button act={look} disabled={!!doing} aria-busy={!!doing}>{t`Look`}</Button>)}
    help={installing ? undefined : found ? t`Version ${version} is installed. It takes a minute, and everything is kept.` : !releases ? t`This version was not published on GitHub: it does not know where to look for the next ones.`
      : doing ? t`Looking on GitHub…` : minutes === null ? t`The device has not looked on GitHub yet.` : t`This is the last version, checked ${minutes < 1 ? t`just now` : t`${duration(minutes * 60)} ago`}.`}>
    {lost && <p class="message">{LOST}</p>}
    {failed && !installing && <p class="message"><strong>{t`Version ${failed} did not work`}</strong>{t`The device went back to the one before by itself. It waits for the next version.`}</p>}
    {wrong && <p class="message"><strong>{found ? t`The version could not be installed` : t`GitHub did not answer`}</strong>{error}</p>}
    {installing ? <Progress part={(part ?? 0) / 100} text={t`The device downloads it. Do not switch it off.`} /> : <>
      {releases && found && <div class="actions">
        <a class="button" href={`${releases}/tag/v${found}`} target="_blank" rel="noreferrer">{t`What changes`}</a>
        <Button act={look} disabled={!!doing}>{t`Look again`}</Button>
      </div>}
      {releases && <>
        <Choice label={t`The next versions`} value={updates} names={[['tell', t`Tell me`], ['install', t`Install it by itself`], ['never', t`Never look for one`]]} set={updates => change({ updates })} />
        <p class="soft">{updates === 'install' ? t`Once a day, and only when nobody has these pages open.`
          : updates === 'tell' ? t`The device asks GitHub once a day. Nothing about you or your meter is sent.`
          : t`The device then never contacts GitHub by itself.`}</p>
      </>}
      <More title={t`Install a file`}><FromFile live={live} /></More>
    </>}
  </Line>;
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
