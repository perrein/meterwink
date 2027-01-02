// The photos and readings kept on the memory card.

import { useEffect, useState } from 'preact/hooks';
import { get, post, type Archive, type State } from '../base/api';
import { PROBLEMS } from './counter';
import { LANGUAGE, clock, number, t } from '../base/i18n';
import { Written, change } from './form';
import { Line } from './lines';
import { WhichPhotos } from '../device/services';
import { refresh, state } from '../base/store';
import { Ask, Button, Dialog, Field, Icon, Row, Toggle, Wait, tell } from './ui';
import { startOfDay } from '../base/usage';

export interface Shot { url: string; time: number; status: string }

const day = new Intl.DateTimeFormat(LANGUAGE, { weekday: 'long', day: 'numeric', month: 'long' });
const statusText = (status: string) => status === 'valid' ? t`Valid` : PROBLEMS[status]?.[0] ?? status;

/** The days of the card are in UTC: one of here can be on two of them. */
async function load(back: number) {
  const from = startOfDay(-back), to = startOfDay(1 - back);
  const names = [...new Set([from, to - 1].map(time => new Date(time).toISOString().slice(0, 10)))];
  const { days } = await get<{ days: string[] }>('archive');
  const shots: Shot[] = [], texts: { day: string; file: string }[] = [];
  for (const name of names.filter(name => days.includes(name))) {
    const { files } = await get<{ files: string[] }>(`archive/${name}`);
    for (const file of files) {
      const parts = /^(\d\d)(\d\d)(\d\d)-(\w+)\.jpg$/.exec(file);
      if (!parts) { if (/\.(csv|txt)$/.test(file)) texts.push({ day: name, file }); continue; }
      const time = Date.parse(`${name}T${parts[1]}:${parts[2]}:${parts[3]}Z`);
      if (time >= from && time < to) shots.push({ url: `/api/archive/${name}/${file}`, time, status: parts[4]! });
    }
  }
  // Something older is left when the first day of the card is before this one.
  return { shots: shots.reverse(), texts, older: days.length > 0 && days[0]! < names[0]! };
}

/** The photo of a reading, which is stored a few seconds after it. */
export async function photosAround(time: number | null): Promise<Shot | null> {
  if (!time || !state.value?.card?.ready) return null;
  const { shots } = await load(Math.round((startOfDay() - startOfDay(0, new Date(time * 1000))) / 86400000));
  const far = (shot: Shot) => Math.abs(shot.time - time * 1000);
  const nearest = shots.toSorted((a, b) => far(a) - far(b))[0];
  return nearest && far(nearest) < 30000 ? nearest : null;
}

/** What was found for each day, shown while it is asked for again. */
const known = new Map<number, Awaited<ReturnType<typeof load>>>();

export function Photos() {
  const [back, setBack] = useState(0);
  const [failures, setFailures] = useState(false);
  const [found, setFound] = useState(known.get(0) ?? null);
  const [failed, setFailed] = useState('');
  const [chosen, setChosen] = useState<Shot | null>(null);
  const last = state.value?.last[0]?.time;
  // Again with each reading, but only today can change.
  useEffect(() => {
    let current = true;
    setFailed('');
    load(back).then(result => { known.set(back, result); if (current) setFound(result); }, error => { if (current) setFailed(error.message); });
    return () => { current = false; };
  }, [back, back ? 0 : last]);
  const move = (to: number) => { setFound(known.get(to) ?? null); setBack(to); };
  const shots = found?.shots.filter(shot => !failures || shot.status !== 'valid') ?? [];
  return <section>
    <div class="between">
      <h2>{t`Photos`}<small>{day.format(startOfDay(-back))}</small></h2>
      <span class="actions">
        <Button kind="round" aria-label={t`Before`} disabled={!found?.older} act={() => move(back + 1)}><Icon name="back" /></Button>
        <Button kind="round" aria-label={t`After`} disabled={back === 0} act={() => move(back - 1)}><Icon name="next" /></Button>
      </span>
    </div>
    {(failures || shots.length > 0) && <Toggle label={t`Only the readings that failed`} value={failures} set={setFailures} />}
    {failed ? <p class="message">{failed}</p> : !found ? <Wait /> : <>
      {shots.length ? <ul class="shots">{shots.map(shot => <li key={shot.url}>
        <button type="button" onClick={() => setChosen(shot)} aria-label={`${clock(shot.time)}, ${statusText(shot.status)}`}>
          <img src={shot.url} alt="" loading="lazy" width={640} height={480} />
          <span><i class={shot.status === 'valid' ? 'dot' : 'dot warning'} />{clock(shot.time)}</span>
        </button>
      </li>)}</ul> : <p class="soft">{t`No photo on this day.`}</p>}
      <div class="actions">{found.texts.map(({ day, file }) => <a key={day + file} class="button" href={`/api/archive/${day}/${file}`} download={`${day}-${file}`}>
        {file.endsWith('.csv') ? t`Table of the readings` : t`Log of the device`}{found.texts.some(text => text.day !== day) && ` (${new Date(`${day}T12:00`).toLocaleDateString(LANGUAGE, { day: 'numeric', month: 'short' })})`}</a>)}</div>
    </>}
    {chosen && <Dialog close={() => setChosen(null)}>
      <h2>{clock(chosen.time)}</h2>
      <p class="soft">{statusText(chosen.status)}</p>
      <img class="photo" src={chosen.url} alt="" width={640} height={480} />
      <div class="actions">
        <a class="button" href={chosen.url} download>{t`Save to a file`}</a>
        <Button act={() => setChosen(null)}>{t`Close`}</Button>
      </div>
    </Dialog>}
  </section>;
}

/** The last table of the readings on the card. */
export async function saveTable() {
  const { days } = await get<{ days: string[] }>('archive');
  // A day that just began may not have one yet.
  for (const name of days.slice(-3).reverse()) {
    const { files } = await get<{ files: string[] }>(`archive/${name}`), file = files.find(file => file.endsWith('.csv'));
    if (file) { Object.assign(document.createElement('a'), { href: `/api/archive/${name}/${file}`, download: `${name}-${file}` }).click(); return; }
  }
  tell(t`There is no table on the card yet.`);
}

const gigabytes = (bytes: number) => t`${number(bytes / 2 ** 30, 1)} GB`;

export function CardLine({ settings, state: { card, archive } }: { settings: Archive; state: State }) {
  const set = (part: Partial<Archive>) => change({ archive: { ...settings, ...part } });
  const days = (label: string, key: 'photo_days' | 'reading_days') => <Field label={label}>
    <Written value={settings[key]} number={[0, 3650]} inputMode="numeric" set={text => set({ [key]: Math.round(Number(text)) })} />
  </Field>;
  const failed = archive.state === 'failed', wrong = failed || card?.ready === false;
  return <Line id="card" name={t`Memory card`} warns={wrong} value={!card ? t`absent` : !card.ready ? t`to format` : failed ? t`does not save` : t`${number(card.free / 2 ** 30, 1)} GB free`}
    help={t`It keeps the photos and a table of the readings for years.`}>
    {!card ? <ol class="guide">
      <li>{t`Take any card, even a used one.`}</li>
      <li>{t`Switch off the device, and put the card in its slot.`}</li>
      <li>{t`Switch it on again. If the card has another format, the device offers to format it here.`}</li>
    </ol> : !card.ready ? <>
      <p>{t`It is in another format, or damaged. Formatting makes it ready, and erases all that is on it.`}</p>
      <Format size={card.size} kind="main" />
    </> : <>
      <div>
        <Row label={t`Free`}>{t`${gigabytes(card.free)} of ${gigabytes(card.size)}`}</Row>
        {failed && <Row label={t`State`}><strong class="bad">{t`Not saved: ${archive.detail}`}</strong></Row>}
      </div>
      <WhichPhotos label={t`Keep the photos`} value={settings.photos} set={photos => set({ photos })} />
      {settings.photos !== 'never' && days(t`Delete the photos after, in days (0 keeps them all)`, 'photo_days')}
      <div><Toggle label={t`Keep a table of the readings`} value={settings.readings} set={readings => set({ readings })} /></div>
      {settings.readings && days(t`Delete the readings after, in days (0 keeps them all)`, 'reading_days')}
      <Format size={card.size} />
      <p class="soft">{t`To start again with an empty card, or when it often fails.`}</p>
    </>}
  </Line>;
}

/** Before all the rest: nothing is kept until it is formatted. */
export const CardProblem = ({ size }: { size: number }) => <div class="message">
  <h2>{t`The device cannot read this card`}</h2>
  <p>{t`It is in another format, or damaged. Formatting makes it ready, and erases all that is on it.`}</p>
  <Format size={size} kind="strong" />
</div>;

function Format({ size, kind = 'danger' }: { size: number; kind?: 'danger' | 'main' | 'strong' }) {
  const [asking, setAsking] = useState(false);
  return <>
    <div class="actions"><Button kind={kind} act={() => setAsking(true)}>{t`Format the card`}…</Button></div>
    {asking && <Ask title={t`Erase this card of ${gigabytes(size)}?`} yes={t`Erase and format`} danger close={() => setAsking(false)}
      act={async () => { await post('card/format'); await refresh(); tell(t`The card is ready`); }}>
      <p>{t`All its photos, tables and other files are deleted for good. The history and the settings of the device stay.`}</p>
    </Ask>}
  </>;
}
