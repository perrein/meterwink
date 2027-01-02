// One reading: its photo, and each digit as it was seen and read.

import { useEffect, useState } from 'preact/hooks';
import type { ValueConfig } from '../base/api';
import { photosAround, type Shot } from '../parts/archive';
import { Correct } from '../parts/correct';
import { Counter, Crops, Dials, Framed, IN_SETUP, PROBLEMS, Problem, Unread } from '../parts/counter';
import { clock, number, t, written } from '../base/i18n';
import { changeOf, failureOf, readingsOf, type Reading } from '../parts/readings';
import { chosen, part, photo, readNow, shown as settingsShown, state, step as doing, wide } from '../base/store';
import { When } from './meter';
import { Button, Head, Icon, Loading, More, TopBar, Wait } from '../parts/ui';
import { ValueTabs } from '../parts/values';

/** An older photo, if the memory card has it. Made-up readings have none: a real one of that time would not be theirs. */
function Older({ reading, real }: { reading: Reading; real: boolean }) {
  const [shot, setShot] = useState<Shot | null | undefined>(undefined);
  useEffect(() => {
    let current = true;
    setShot(undefined);
    (real ? photosAround(reading.time) : Promise.resolve(null)).then(shot => { if (current) setShot(shot); }, () => { if (current) setShot(null); });
    return () => { current = false; };
  }, [reading.time, real]);
  if (shot === undefined) return <Wait />;
  if (shot) return <img class="photo" src={shot.url} alt="" width={640} height={480} />;
  return <div class="note">
    <h2>{t`This photo is not kept`}</h2>
    <p>{t`The device only keeps the last one. With a memory card, each reading can keep its own.`}</p>
    <a href="#device/sending/card">{t`Memory card`}</a>
  </div>;
}

/** How many a phone shows before someone asks for more. */
const FEW = 6;
/** On a wide screen, as many as the window has room for: a line is 2.5rem high, the rest of the column 13.75rem. */
const room = () => Math.max(FEW, Math.floor((innerHeight / parseFloat(getComputedStyle(document.documentElement).fontSize) - 13.75) / 2.5));

function List({ readings: all, value, on }: { readings: Reading[]; value: ValueConfig; on: Reading | undefined }) {
  const [whole, setWhole] = useState(false);
  // The one that is shown is always in the list.
  const readings = whole ? all : all.slice(0, Math.max(wide.value ? room() : FEW, on ? all.indexOf(on) + 1 : 0));
  /** The arrows go from one to the next, as in any list. */
  const key = (e: KeyboardEvent) => {
    const by = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0, links = [...(e.currentTarget as HTMLElement).querySelectorAll('a')];
    const to = links[links.indexOf(document.activeElement as HTMLAnchorElement) + by];
    if (!by || !to) return;
    e.preventDefault();
    to.focus();
    location.replace(to.href);
  };
  return <nav class="menu readings-list" aria-label={t`Last readings`} onKeyDown={key}>
    <h2>{t`Last readings`}</h2>
    {!readings.length && <p class="soft">{t`None since the device started.`}</p>}
    {readings.map((reading, i) => <a key={reading.time ?? `n${i}`} href={`#reading/${reading.time ?? ''}`} aria-current={reading === on ? 'true' : undefined}>
      <span>{reading.time ? clock(reading.time * 1000) : '–'}</span>
      {reading.status === 'valid' ? <><strong>{reading.value ? written(reading.value) : '–'}</strong><span>{changeOf(reading, value)}</span></>
        : <strong><i class="dot warning" />{failureOf(reading)}</strong>}
    </a>)}
    {readings.length < all.length && <Button act={() => setWhole(true)}>{t`Show the ${all.length - readings.length} others`}</Button>}
  </nav>;
}

export function ReadingPage() {
  const [correcting, setCorrecting] = useState(false);
  const [picked, pick] = useState<number | null>(null);
  const device = state.value, settings = settingsShown.value, value = chosen.value;
  if (!device || !settings || !value) return <Loading />;
  const readings = readingsOf(value.id), last = device.last.find(last => last.id === value.id);
  const reading = readings.find(({ time }) => String(time) === part.value) ?? readings[0];
  const latest = !reading || reading === readings[0], shown = latest ? last ?? reading : reading;
  const took = device.steps.reduce((sum, [, time]) => sum + time, 0);
  // What was refused, and not the value kept, is below the photo.
  const seen = !latest || !last ? null : last.status === 'valid' ? last.value : last.raw || null;
  const list = <List readings={readings} value={value} on={reading} />;
  const at = reading ? readings.indexOf(reading) : -1;
  /** A button to an older or newer reading. */
  const step = (by: number, label: string, icon: 'up' | 'down') => {
    const other = readings[at + by];
    return <Button kind="round" aria-label={label} disabled={!other} act={() => location.replace(`#reading/${other!.time ?? ''}`)}><Icon name={icon} /></Button>;
  };
  const title = shown?.time ? t`Reading of ${clock(shown.time * 1000)}` : t`Last reading`;
  return <div class="split">
    {wide.value ? list : <TopBar back="#meter" label={t`Back to the day`} title={title}>
      {/* As in the list below: the newest is above. */}
      {step(-1, t`The reading after`, 'up')}{step(1, t`The reading before`, 'down')}
    </TopBar>}
    {!shown ? <section class="setting">
      <Head title={t`First reading to come`} text={<When />} />
      <div class="actions">
        <Button kind="main" disabled={doing.value !== null} act={readNow}>{t`Read`}</Button>
        <a class="button" href="#setup">{t`Change the frames`}</a>
      </div>
    </section> : <div class="pane">
      <div class="photo-side">
        <ValueTabs />
        {!latest ? <Older reading={reading!} real={!device.demo || value !== settings.values[0]} />
          : photo.value ? <Framed photo={photo.value} last={device.last[0]} config={settings} of={value} picked={picked} />
          : <div class="note"><h2>{t`No photo`}</h2><p>{t`The device has not kept one since it started. The next reading brings one.`}</p></div>}
        {seen && last && <Counter value={seen} config={value} photo={photo.value} last={last} picked={picked} pick={pick} />}
        {seen && <Unread config={value} last={last} />}
      </div>
      <div class="facts">
        {wide.value && <Head title={title} />}
        {latest && last ? <Problem last={last} /> : shown.status !== 'valid' &&
          <div class="message problem"><h2>{PROBLEMS[shown.status]?.[0] ?? shown.status}</h2><p>{t`The value before was kept.`}</p></div>}
        {/* On a phone the drums, just above, already show it. */}
        {shown.value && (wide.value || !seen || last?.status !== 'valid') && <div>
          {shown.status !== 'valid' && <small>{t`Value kept`}</small>}
          <p class="figure"><b>{written(shown.value)}</b> {value.unit}</p>
        </div>}
        <dl>
          <div><dt>{t`Since the previous reading`}</dt><dd>{shown.status === 'valid' ? changeOf(shown as Reading, value) : '–'}</dd></div>
          {latest && took > 0 && <div><dt>{t`Duration`}</dt><dd>{t`${number(took / 1000, 1)} s`}</dd></div>}
          {latest && last?.seen?.needles.length === 1 && last.seen.needles[0] != null && <div><dt>{t`Needle`}</dt><dd>{number(last.seen.needles[0] / 10, 1)}</dd></div>}
        </dl>
        <div class="actions">
          <Button kind={shown.status === 'valid' && !last?.guessed ? undefined : 'main'} act={() => setCorrecting(true)}>{t`Correct`}</Button>
          {/* The message above already leads there. */}
          {!(latest && last && IN_SETUP.includes(last.status)) && <a class="button" href="#setup">{t`Change the frames`}</a>}
        </div>
        {wide.value && seen && photo.value && <p class="soft">{t`Point at a digit to find it on the photo.`}</p>}
        {latest && last?.seen && last.seen.needles.length > 1 && <Dials last={last} config={value} />}
        {latest && last?.seen && photo.value && <More title={t`Positions of the drums`}>
          <p class="soft">{t`A drum that turns is between two digits.`}</p>
          <Crops photo={photo.value} last={last} config={value} />
        </More>}
      </div>
    </div>}
    {!wide.value && list}
    {correcting && <Correct config={value} value={device.previous[value.id] ?? null} close={() => setCorrecting(false)} />}
  </div>;
}
