// The photos and readings kept on the memory card.

import { useEffect, useState } from 'preact/hooks';
import { get, post, type Archive, type State } from '../base/api';
import { PROBLEMS } from './counter';
import { LANGUAGE, clock, number, t } from '../base/i18n';
import { SaveBar, saveSettings, useForm } from './form';
import { WhichPhotos } from '../device/services';
import { refresh, state } from '../base/store';
import { Button, Dialog, Icon, More, Row, Toggle, Wait, tell } from './ui';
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

const gigabytes = (bytes: number) => t`${number(bytes / 2 ** 30, 1)} GB`;

export function CardSection({ settings, state }: { settings: Archive; state: State }) {
  const { form, change, text: _, secret: __, ...bar } = useForm(settings);
  const { card, archive } = state;
  const days = (key: 'photo_days' | 'reading_days') => <Row label={t`Delete them after`} text={t`In days. 0 keeps them all.`} control>
    <input type="number" min={0} max={3650} value={form[key]} onInput={e => change({ [key]: Number(e.currentTarget.value) })} />
  </Row>;
  return <>
    {!card ? <section>
      <p>{t`No card found. With one, the device keeps each photo, and a table of the readings for years.`}</p>
      <ol class="how">
        <li>{t`Take any card, even a used one.`}</li>
        <li>{t`Switch off the device, and put the card in its slot.`}</li>
        <li>{t`Switch it on again. If the card has another format, the device offers to format it here.`}</li>
      </ol>
    </section> : !card.ready ? <section>
      <p class="message"><strong>{t`The device cannot read this card`}</strong>{t`It is in another format, or damaged. Formatting makes it ready, and erases all that is on it.`}</p>
      <Format size={card.size} main />
    </section> : <><section><form class="stack" onSubmit={e => e.preventDefault()}>
      <div>
        <Row label={t`Free`}>{t`${gigabytes(card.free)} of ${gigabytes(card.size)}`}</Row>
        {archive.state === 'failed' && <Row label={t`State`}><strong class="bad">{t`Not saved: ${archive.detail}`}</strong></Row>}
        <WhichPhotos label={t`Keep the photos`} value={form.photos} set={photos => change({ photos })} />
        {form.photos !== 'never' && days('photo_days')}
        <Toggle label={t`Keep a table of the readings`} value={form.readings} set={readings => change({ readings })} />
        {form.readings && days('reading_days')}
      </div>
        <SaveBar {...bar} save={() => saveSettings({ archive: form })} />
      </form></section>
      <section><More title={t`Format the card`}>
        <p class="soft">{t`To start again with an empty card, or when it often fails.`}</p>
        <Format size={card.size} />
      </More></section></>}
  </>;
}

function Format({ size, main }: { size: number; main?: boolean }) {
  const [asking, setAsking] = useState(false);
  const format = async () => {
    await post('card/format');
    await refresh();
    setAsking(false);
    tell(t`The card is ready`);
  };
  return <>
    <div class="actions"><Button kind={main ? 'main' : 'danger'} act={() => setAsking(true)}>{t`Format the card`}…</Button></div>
    {asking && <Dialog close={() => setAsking(false)}>
      <h2>{t`Erase this card of ${gigabytes(size)}?`}</h2>
      <p>{t`All its photos, tables and other files are deleted for good. The history and the settings of the device stay.`}</p>
      <div class="actions">
        <Button act={() => setAsking(false)}>{t`Cancel`}</Button>
        <Button kind="danger" act={format}>{t`Erase and format`}</Button>
      </div>
    </Dialog>}
  </>;
}
