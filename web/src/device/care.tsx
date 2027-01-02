// Looking after the device: the way back in, backups.

import { useRef, useState } from 'preact/hooks';
import { call, get, put, type Config, type History, type State } from '../base/api';
import { Line } from '../parts/lines';
import { t } from '../base/i18n';
import { loadConfig, refresh, state } from '../base/store';
import { Ask, Button, More, download, tell } from '../parts/ui';

/** The way back in, for someone who stands at the device. */
export function LostPassword() {
  const button = state.value?.device.chip === 'esp32s3';
  return <More title={t`If the password is lost`}>
    <ol class="how">
      <li><span>{button ? t`On the device, hold the BOOT button for 5 seconds. When the lamp flashes slowly, let it go.`
        : t`Switch the device off and on 5 times in a row, each time after about 3 seconds. The lamp flashes.`}</span></li>
      <li><span>{t`Its “Meter” network appears for 10 minutes. Join it with a phone: the pages open without a password.`}</span></li>
    </ol>
    <p class="soft">{t`Only the passwords and the fixed address of the device are removed.`} {button && t`Switching it off and on 5 times in a row does the same. Holding the button for 15 seconds, until the lamp flashes fast, erases everything.`}</p>
  </More>;
}

/** A button that opens a file. */
export function Pick({ accept, label, kind, pick }: { accept: string; label: string; kind?: 'main'; pick: (file: File) => unknown }) {
  const input = useRef<HTMLInputElement>(null);
  return <>
    <input ref={input} type="file" accept={accept} hidden onChange={e => {
      const file = e.currentTarget.files?.[0];
      // The same file can then be chosen again.
      e.currentTarget.value = '';
      if (file) pick(file);
    }} />
    <Button kind={kind} act={() => input.current!.click()}>{label}</Button>
  </>;
}

/** Nothing can be dropped with a finger. */
const TOUCH = matchMedia('(hover: none)').matches;

/** A place where a file can be dropped, or chosen. `touch` is what it says where it can only be chosen. */
export function Drop({ text, touch, kind, accept, pick }: { text: string; touch: string; kind?: 'main'; accept: string; pick: (file: File) => unknown }) {
  const [over, setOver] = useState(false);
  return <div class={over ? 'drop over' : 'drop'} onDragOver={e => { e.preventDefault(); setOver(true); }} onDragLeave={() => setOver(false)}
    onDrop={e => {
      e.preventDefault();
      setOver(false);
      const file = e.dataTransfer?.files[0];
      if (file) pick(file);
    }}>
    <strong>{TOUCH ? touch : text}</strong>
    <Pick kind={kind} accept={accept} label={t`Choose a file`} pick={pick} />
  </div>;
}

/** The first version was for a single value. */
interface Backup { meter_backup: 2; config: Config; previous: State['previous']; history: History; photo: string | null }

export async function saveBackup(name: string, previous: State['previous']) {
  const [config, history, photo] = await Promise.all([
    get<Config>('config'), get<History>('history'),
    call('GET', 'reference.jpg').then(response => response.blob(), () => null),
  ]);
  const encoded = photo && await new Promise<string>(done => {
    const reader = new FileReader();
    reader.onload = () => done(reader.result as string);
    reader.readAsDataURL(photo);
  });
  const content: Backup = { meter_backup: 2, config, previous, history, photo: encoded };
  const day = new Date().toISOString().slice(0, 10);
  download(`${name}-${day}.json`, 'application/json', JSON.stringify(content));
}

/** Models may be files that this device does not have, or come from an older firmware. It then takes its own. */
function withoutMissingModels(config: Config, { digit_models, needle_models }: State): Partial<Config> {
  const { digit_model, second_digit_model, third_digit_model, needle_model, ...others } = config;
  const digits = { digit_model, second_digit_model, third_digit_model };
  return {
    ...others,
    ...Object.values(digits).every(name => !name || digit_models.includes(name)) && digits,
    ...needle_models.includes(needle_model) && { needle_model },
  };
}

async function restore(file: File) {
  const content = await file.text().then(JSON.parse).catch(() => null) as Backup | null;
  if (content?.meter_backup !== 2) throw new Error(t`This file is not a backup of this device.`);
  // The password is not in the file: this page keeps the one it has.
  const { access } = await get<Config>('config');
  // Only a photo that is in the file itself: a backup must not make the page fetch an address.
  if (content.photo?.startsWith('data:image/jpeg')) await call('PUT', 'reference.jpg', await (await fetch(content.photo)).blob());
  await put('config', { ...withoutMissingModels(content.config, await get<State>('state')), access });
  await put('history', content.history);
  for (const [id, value] of Object.entries(content.previous)) await put('value', { id, value });
  await Promise.all([loadConfig(), refresh()]);
  tell(t`Backup restored`);
}

export function BackupLine({ state: { previous }, name }: { state: State; name: string }) {
  const [file, setFile] = useState<File | null>(null);
  return <Line id="backup" name={t`Backup`} quick={<Button act={() => saveBackup(name, previous)}>{t`Save`}</Button>}
    help={t`The settings, the value, the history and the reference photo in one file. Passwords are left out.`}>
    <Drop accept=".json" text={t`Drop a backup here to restore it`} touch={t`Restore a backup`} pick={setFile} />
    {file && <Ask title={t`Restore this backup?`} yes={t`Restore`} close={() => setFile(null)} act={() => restore(file)}>
      <p class="soft">{t`It replaces the settings, the value and the history of the device.`} {file.name}</p>
    </Ask>}
  </Line>;
}
