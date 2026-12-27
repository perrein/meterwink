// Today: what was used since midnight, and the value of the meter.

import { Fragment } from 'preact';
import { useMemo, useState } from 'preact/hooks';
import type { Last, ValueConfig } from '../base/api';
import { Counter, Problem, Unread } from '../parts/counter';
import { Bend, Stream, Tank, Thread, span } from '../parts/flow';
import { amountText, duration, large, largeUnit, number, t } from '../base/i18n';
import { age, chosen, failure, history, now, photo, readNow, remaining, shown, state, step, wide } from '../base/store';
import { Readings } from '../parts/readings';
import { Button, Count, Icon, Loading, Words } from '../parts/ui';
import { ALIKE, dayOf, hourly, usual, type Hours } from '../base/usage';
import { ValueTabs } from '../parts/values';
import { Week } from './week';

/** When the meter was read, and will be again. */
export function When() {
  if (step.value) return <>{step.value === 'photo' ? t`Taking a photo…` : t`Reading the meter…`}</>;
  const read = age.value === null ? '' : age.value < 5 ? t`Read just now` : t`Read ${duration(age.value)} ago`;
  if (remaining.value === null) return <>{read}</>;
  return <>{read ? t`${read}, again in ${duration(remaining.value)}` : t`Next reading in ${duration(remaining.value)}.`}</>;
}

export const ReadNow = () => <Button kind="light" disabled={step.value !== null || failure.value !== null} act={readNow}><Icon name="photo" />{t`Read`}</Button>;

function Stage({ value, hours }: { value: ValueConfig; hours: Hours }) {
  const [picked, pick] = useState<number | null>(null);
  const minute = Math.floor(now.value / 60000);
  const { today, typical, most, before } = useMemo(() => {
    const usage = hourly(hours), week = Array.from({ length: 7 }, (_, i) => dayOf(usage, i));
    // Compared to the whole week: a quiet day must look quiet.
    return { today: week[0]!, before: week[1]!.total, typical: usual(usage), most: Math.max(...week.flatMap(day => day.hours.map(hour => hour ?? 0))) };
  }, [hours, minute]);
  const elapsed = (minute * 60000 - today.from) / 3600000, count = Math.ceil(Math.max(.5, elapsed));
  const used = today.total, peak = Math.max(...today.hours.map(hour => hour ?? 0)), at = today.hours.indexOf(peak);
  const more = used !== null && typical ? used - typical.soFar : 0;
  const compared = used === null || !typical ? t`since midnight`
    : Math.abs(more) < typical.day * ALIKE ? t`As usual at this time`
    : more > 0 ? t`${amountText(more, value)} more than usual` : t`${amountText(-more, value)} less than usual`;
  const hour = picked === null ? null : today.hours[picked] ?? null;
  const words = (amount: number) => `${large(amount, value)} ${largeUnit(amount, value)}`;
  const sentence = picked !== null ? `${hour === null ? t`No reading` : hour > 0 ? words(hour) : t`Nothing`} ${span(today.from, picked, count)}`
    : peak > 0 ? t`Most: ${words(peak)} ${span(today.from, at, count)}` : used === null ? ''
    : before ? t`Nothing since midnight, ${words(before)} yesterday` : t`Nothing since midnight`;
  return <section class="stage">
    <div class="day">
      <header>
        <div>
          <h1>{t`Today`}</h1>
          <p aria-live="polite">{picked !== null || wide.value ? sentence : <When />}</p>
        </div>
        {!wide.value && <ReadNow />}
        <ValueTabs />
      </header>
      <Stream from={today.from} hours={today.hours} now={elapsed} most={most} dry={!used} of={value} picked={picked} pick={pick} />
    </div>
    <Tank part={used ? typical ? used / typical.day : .6 : 0} dry={!used} mark={typical && { text: amountText(typical.day, value), name: wide.value ? t`a usual day` : t`a day` }}>
      {used === null ? <h2>{t`The total of the day comes after two hours of readings.`}</h2> : <>
        <p class="figure"><b><Count value={used} format={used => large(used, value)} /></b> {largeUnit(used, value)}</p>
        <p>{compared}</p>
      </>}
    </Tank>
    {wide.value && !!used && <Bend />}
  </section>;
}

/** The flow since the reading before, in a sentence. */
function flow(reading: Last | undefined, { unit, kind }: ValueConfig) {
  if (reading?.status !== 'valid') return null;
  const rate = reading.rate_per_minute;
  if (rate === 0) return t`Nothing since the reading before.`;
  const last = (flow: string) => t`Last flow: ${flow}.`;
  if (unit !== 'm³' || kind !== 'water') return last(t`${number(rate * 60, 2)} ${unit} per hour`);
  // A tap that drips is nothing in a minute.
  return last(rate > 0 && rate < .001 ? t`${number(rate * 60000, 1)} L per hour` : t`${number(rate * 1000, 1)} L per minute`);
}

export function MeterPage() {
  const device = state.value, settings = shown.value;
  if (!device || !settings) return <Loading />;
  if (!device.configured) return <Welcome />;
  const { values } = settings, value = chosen.value!;
  const last = (value: ValueConfig) => device.last.find(last => last.id === value.id);
  // One failure of the photo concerns all values.
  const common = device.last.length > 1 && !device.last[0]!.seen ? device.last[0] : null;
  const hours = history.value?.values.find(past => past.id === value.id)?.hours ?? [];
  const rate = flow(last(value), value);
  return <>
    <Stage value={value} hours={hours} />
    {common ? <Problem last={common} photo /> : device.last.map(last => <Problem key={last.id} last={last} photo />)}
    <div class="blocks">
      <section>
        <div class="between"><h2>{t`Value of the meter`}</h2>{!wide.value && <a href="#reading">{t`See the photo`}</a>}</div>
        {values.map(value => {
          const reading = last(value), known = device.previous[value.id];
          // After a restart, the device still knows the last one.
          const shown = reading?.value ?? (known === undefined ? reading?.raw : String(known));
          return <Fragment key={value.id}>
            {values.length > 1 && <h3>{value.name}</h3>}
            {shown ? <>
              <Counter value={shown} config={value} last={reading} photo={wide.value ? photo.value : null} busy={step.value === 'read'} />
              <Unread config={value} last={reading} />
            </>
              : <p>{reading ? t`No value` : t`First reading to come`}</p>}
          </Fragment>;
        })}
        <p class="soft">{wide.value && !device.demo && last(value)?.seen && t`Above, what the camera sees; below, what is read.`} {rate}</p>
        {wide.value && <a href="#reading">{t`Open the photo`}</a>}
      </section>
      <section>
        <Week value={value} hours={hours} />
      </section>
      <section>
        <h2>{t`Last readings`}</h2>
        <Readings value={value} most={5} />
      </section>
    </div>
  </>;
}

/** What is done once, before the first reading. */
export const STEPS: [string, string][] = [
  [t`The photo`, t`Turn the device and its lens until the digits are sharp.`],
  [t`The frames`, t`Drag a frame around the digits, and one around each needle.`],
  [t`The check`, t`The device reads the meter, and you confirm the value.`],
];

function Welcome() {
  return <section class="stage first">
    <div class="day">
      <div class="says-first"><h1><Words text={t`Show it your meter`} /></h1><p>{t`Place the device in front of the meter. A few minutes are enough.`}</p></div>
      <Thread />
    </div>
    <div class="pool">
      <ol class="todo">{STEPS.map(([name, text]) => <li key={name}><h2>{name}</h2><p>{text}</p></li>)}</ol>
      <a class="button main" href="#setup/first">{state.value?.reference == null ? t`Start the setup` : t`Go on with the setup`}</a>
    </div>
    <Bend />
  </section>;
}
