// What was used before, day by day and hour by hour.

import { useMemo, useRef, useState } from 'preact/hooks';
import type { ValueConfig } from '../base/api';
import { Photos } from '../parts/archive';
import { Bars } from '../parts/bars';
import { shape, stream } from '../parts/flow';
import { LANGUAGE, amountText, clock, hourText, large, largeUnit, t, weekday } from '../base/i18n';
import { Readings } from '../parts/readings';
import { chosen, config, history, now, part, state, wide } from '../base/store';
import { Button, Icon, Loading, Segments, download } from '../parts/ui';
import { ALIKE, dayOf, hourly, nights, partsOf, startOfDay, usual, type Day, type Hours, type Usage } from '../base/usage';
import { ValueTabs } from '../parts/values';

type Period = 'week' | 'month';
const COUNT: Record<Period, number> = { week: 7, month: 30 };

const format = (options: Intl.DateTimeFormatOptions) => {
  const formatter = new Intl.DateTimeFormat(LANGUAGE, options);
  return (time: number) => formatter.format(time);
};
const longDay = format({ weekday: 'long', day: 'numeric', month: 'long' });
const shortDay = format({ day: 'numeric', month: 'short' });
const date = format({ day: 'numeric' });

/** How long the day of a stream is, in hours: today ends now. */
const lengthOf = ({ from }: Day) => Math.min(24, (now.value - from) / 3600000);

interface DaysProps { days: Day[]; value: ValueConfig; typical: number | null; on: number; pick: (day: number) => void }

const isToday = (day: Day) => day.from === startOfDay();
const nameOf = (day: Day) => isToday(day) ? t`Today` : longDay(day.from);
const label = (day: Day, value: ValueConfig) => `${nameOf(day)}, ${day.total === null ? t`no reading` : amountText(day.total, value)}`;

/** One stream for each day, and what it used. */
function Streams({ days, value, typical, on, pick }: DaysProps) {
  const most = Math.max(...days.flatMap(day => day.hours.map(hour => hour ?? 0)));
  const longest = Math.max(typical ?? 0, ...days.map(day => day.total ?? 0));
  const share = (part: number) => `${longest ? 88 * part / longest : 0}%`;
  const [pointed, setPointed] = useState<{ day: number; hour: number } | null>(null);
  const parts = partsOf(config.value!.night);
  const quiet = days.flatMap(day => parts.flatMap(part => day.hours.slice(...part))).filter(hour => hour !== null);
  /** It is written on the longest part. */
  const named = parts.toSorted(([a, b], [c, d]) => d - c - (b - a))[0];
  return <div class="streams">
    <div class="behind" aria-hidden="true">
      {parts.map(part => <span key={part[0]} class="night" style={{ '--from': part[0] / 24, '--part': (part[1] - part[0]) / 24 }}>
        {part === named && (quiet.length ? t`At night: ${amountText(quiet.reduce((sum, one) => sum + one, 0), value)}` : t`Night`)}</span>)}
      {[0, 6, 12, 18, 24].map(hour => <span key={hour} class={hour === 24 ? 'hour end' : 'hour'} style={{ '--at': hour / 24 }}>
        {hour === 12 ? t`noon` : hour === 24 ? t`midnight` : hourText(new Date(2020, 0, 1, hour).getTime())}</span>)}
      {typical !== null && <span class="typical" style={{ '--share': share(typical) }}><b>{t`A usual day: ${amountText(typical, value)}`}</b></span>}
    </div>
    <div role="group" aria-label={t`Choose a day`}>{days.map((day, i) => {
      const length = Math.max(.5, lengthOf(day));
      return <button key={day.from} type="button" aria-pressed={i === on} aria-label={label(day, value)} onClick={() => pick(i)}>
        <span>{nameOf(day)}</span>
        <span class="flow" onPointerLeave={() => setPointed(null)} onPointerMove={e => {
          const box = e.currentTarget.getBoundingClientRect();
          setPointed({ day: i, hour: Math.min(23, Math.floor((e.clientX - box.left) / box.width * 24)) });
        }}><svg viewBox="0 0 1000 58" preserveAspectRatio="none" aria-hidden="true">
          {day.total !== null && <path d={shape(stream(day.hours, length, most, 26, 1).map(([along, half]) => [along * length / 24, half]), 29)} />}
        </svg>
          {pointed?.day === i && day.hours[pointed.hour] != null && <em style={{ left: `${(pointed.hour + .5) / 24 * 100}%` }}>
            {hourText(day.from + pointed.hour * 3600000)}{t`: `}{amountText(day.hours[pointed.hour]!, value)}</em>}
        </span>
        <span class="sum"><i style={{ width: share(day.total ?? 0) }} /><b>{day.total === null ? '–' : amountText(day.total, value)}</b></span>
      </button>;
    })}</div>
  </div>;
}

/** A column for each day. */
function Columns({ days, value, typical, on, pick }: DaysProps) {
  const most = Math.max(typical ?? 0, ...days.map(day => day.total ?? 0)), few = days.length < 10;
  const share = (part: number) => `${most ? 100 * part / most : 0}%`;
  return <div class={few ? 'days few' : 'days'}>
    {typical !== null && <div class="usual" style={{ '--share': most ? typical / most : 0 }} aria-hidden="true" />}
    <div role="group" aria-label={t`Choose a day`}>{days.map((day, i) => <button key={day.from} type="button" class={day.total ? undefined : 'nothing'} aria-pressed={i === on} aria-label={label(day, value)} onClick={() => pick(i)}>
      <span class="column"><i style={{ height: share(day.total ?? 0) }}><b>{day.total !== null && (few || (wide.value && i === on)) ? large(day.total, value) : ''}</b></i></span>
      <span class="name">{few ? isToday(day) ? t`today` : weekday(day.from) : wide.value || i % 7 === 1 ? date(day.from) : ''}</span>
    </button>)}</div>
  </div>;
}

/** The day that was chosen. `bars` shows its hours, where the streams do not. */
function Chosen({ day, usage, value, typical, bars }: { day: Day; usage: Usage; value: ValueConfig; typical: { day: number; soFar: number } | null; bars: boolean }) {
  const more = day.total !== null && typical !== null ? day.total - (isToday(day) ? typical.soFar : typical.day) : null;
  const same = more !== null && Math.abs(more) < typical!.day * ALIKE;
  const compared = more === null ? '' : same ? isToday(day) ? t`As usual at this time.` : t`As much as a usual day.`
    : isToday(day) ? more > 0 ? t`${amountText(more, value)} more than usual at this time.` : t`${amountText(-more, value)} less than usual at this time.`
    : more > 0 ? t`${amountText(more, value)} more than a usual day.` : t`${amountText(-more, value)} less than a usual day.`;
  const peak = Math.max(...day.hours.map(hour => hour ?? 0)), at = day.from + day.hours.indexOf(peak) * 3600000;
  if (bars) return <section>
    <Bars key={day.from} usage={usage} title={nameOf(day)} of={value} bars={day.hours.map((_, i) => {
      const from = day.from + i * 3600000;
      return { from, to: from + 3600000, label: i % 6 ? '' : hourText(from), name: `${clock(from)} – ${clock(from + 3600000)}` };
    })} />
    {compared && <p class="soft">{compared}</p>}
  </section>;
  return <section aria-live="polite">
    <h2 class="name-of-day">{nameOf(day)}</h2>
    <p class="figure"><b>{day.total === null ? '–' : large(day.total, value)}</b> {largeUnit(day.total ?? 0, value)}</p>
    <p class="soft">{compared} {peak > 0 && t`Most: ${amountText(peak, value)} between ${hourText(at)} and ${hourText(at + 3600000)}.`}</p>
  </section>;
}

/** Water or gas that never stops at night leaks somewhere. */
function Night({ hours, value }: { hours: Hours; value: ValueConfig }) {
  const { from, to } = config.value!.night, { count, endless, used } = nights(hours, { from, to }, now.value);
  if (!count) return null;
  const each = amountText(used / count, value), change = <a href="#device/meter/night">{t`Change the hours of the night`}</a>;
  if (value.kind !== 'water' && value.kind !== 'gas') return <section><h2>{t`At night`}</h2><p class="soft">{t`${each} on average between ${from} and ${to} o’clock.`}</p>{change}</section>;
  if (count >= 3 && endless === count) return <section class="message">
    <h2>{t`It never stops at night`}</h2>
    <p>{t`Between ${from} and ${to} o’clock, the meter turned every hour, ${count} nights in a row: ${each} per night. Look for a leak.`}</p>
    {change}
  </section>;
  return <section>
    <h2>{used === 0 ? t`Nothing is used at night` : t`It stops at night`}</h2>
    <p class="soft">{t`Between ${from} and ${to} o’clock, the meter stands still. If it turned every hour of every night, there would be a leak.`}</p>
    {change}
  </section>;
}

function save(id: string, hours: Hours) {
  const lines = hours.map(([hour, value]) => `${new Date(hour * 3600000).toISOString()},${value}`);
  download(`${id}.csv`, 'text/csv', ['hour,value', ...lines, ''].join('\n'));
}

export function HistoryPage() {
  const [period, setPeriod] = useState<Period>('week');
  const [back, setBack] = useState(0);
  // The address may tell the day, as it does from the page of today.
  const [on, pick] = useState(() => {
    const ago = Math.round((startOfDay() - Number(part.peek())) / 86400000);
    return part.peek() && ago >= 0 && ago < COUNT.week ? COUNT.week - 1 - ago : COUNT.week - 1;
  });
  /** Where a finger touched the chart: a swipe goes to the days before or after. */
  const finger = useRef<[number, number]>([0, 0]);
  const value = chosen.value, hours = value && history.value?.values.find(past => past.id === value.id)?.hours;
  const { usage, typicalDay } = useMemo(() => { const usage = hourly(hours ?? []); return { usage, typicalDay: usual(usage) }; }, [hours]);
  if (!history.value || !value) return <Loading />;
  const typical = typicalDay?.day ?? null, streams = period === 'week' && wide.value;
  const count = COUNT[period], go = (period: Period, back: number) => { setPeriod(period); setBack(back); pick(COUNT[period] - 1); };
  const days = Array.from({ length: count }, (_, i) => dayOf(usage, (back + 1) * count - 1 - i));
  const known = days.map(day => day.total).filter(total => total !== null), sum = known.reduce((sum, one) => sum + one, 0);
  const Days = streams ? Streams : Columns, older = usage.length > 0 && days[0]!.from > usage[0]![0];
  return <>
    <section class="stage past" onTouchStart={e => { finger.current = [e.touches[0]!.clientX, e.touches[0]!.clientY]; }} onTouchEnd={e => {
      const x = e.changedTouches[0]!.clientX - finger.current[0], y = e.changedTouches[0]!.clientY - finger.current[1];
      if (Math.abs(x) < 60 || Math.abs(x) < 2 * Math.abs(y)) return;
      if (x > 0 ? older : back > 0) go(period, back + Math.sign(x));
    }}>
      <header>
        <div>
          <h1>{back ? `${shortDay(days[0]!.from)} – ${shortDay(days.at(-1)!.from)}` : period === 'week' ? t`These 7 days` : t`These 30 days`}</h1>
          <p>{known.length ? t`${`${large(sum, value)} ${largeUnit(sum, value)}`}, ${amountText(sum / known.length, value)} per day` : t`No reading in this period.`}</p>
          {!wide.value && typical !== null && <p class="key">{t`A usual day: ${amountText(typical, value)}`}</p>}
        </div>
        <ValueTabs />
        <div class="actions">
          <Button kind="round" aria-label={t`Before`} disabled={!older} act={() => go(period, back + 1)}><Icon name="back" /></Button>
          <Button kind="round" aria-label={t`After`} disabled={back === 0} act={() => go(period, back - 1)}><Icon name="next" /></Button>
          <Segments label={t`Period`} names={{ week: t`7 days`, month: t`30 days` }} value={period} set={period => go(period, 0)} />
        </div>
      </header>
      {usage.length ? <Days days={days} value={value} typical={typical} on={on} pick={pick} /> : <p class="empty">{t`Nothing yet. The use appears after two hours of readings.`}</p>}
    </section>
    <div class="blocks">
      {usage.length > 0 && <Chosen day={days[on]!} usage={usage} value={value} typical={typicalDay} bars={!streams} />}
      <Night hours={hours ?? []} value={value} />
      {!wide.value && <section>
        <h2>{t`Last readings`}</h2>
        <Readings value={value} most={3} />
        <a href="#reading">{t`See them all`}</a>
      </section>}
      <section>
        <h2>{t`Keep these figures`}</h2>
        <p class="soft">{t`A table hour by hour of the last five weeks, to open in a spreadsheet.`}</p>
        <div><Button disabled={!hours?.length} act={() => save(value.id, hours!)}>{t`Export the table`}</Button></div>
      </section>
    </div>
    {state.value?.card?.ready && <Photos />}
  </>;
}
