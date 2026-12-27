// The use of a day as a stream: it flows from midnight to now, wider where more was used, and
// fills a tank with the use of the day.

import type { ComponentChildren } from 'preact';
import type { ValueConfig } from '../base/api';
import { amountText, hourText, number, t } from '../base/i18n';
import { wide } from '../base/store';

type Point = [along: number, half: number];

/** A shape that is as wide on both sides of a line, which goes to the right, or down. */
export function shape(points: Point[], middle: number, down = false) {
  const at = (along: number, side: number) => {
    const a = along.toFixed(1), b = (middle + side).toFixed(1);
    return down ? `${b} ${a}` : `${a} ${b}`;
  };
  const side = (points: Point[], sign: number) => points.slice(1).map(([to, half], i) => {
    const [from, before] = points[i]!, between = (from + to) / 2;
    return `C${at(between, sign * before)} ${at(between, sign * half)} ${at(to, sign * half)}`;
  }).join('');
  const back = points.toReversed();
  return `M${at(points[0]![0], -points[0]![1])}${side(points, -1)}L${at(back[0]![0], back[0]![1])}${side(back, 1)}Z`;
}

/** The hours of a day, on a length of 1000. `last` is the time of the end of the stream, in hours. */
export function stream(hours: (number | null)[], last: number, most: number, half: number, thin: number, end = thin): Point[] {
  const points: Point[] = [[0, thin]];
  for (let i = 0; i < last; i++) {
    const part = Math.min(1, last - i);
    // Too short to be seen: the hour before runs into the end.
    if (part < .5 && i > 1) break;
    // The hour that goes on is halfway between the one before and the end: closer, the edge would be steep.
    const at = part < 1 && i > 1 ? (i - .5 + last) / 2 : i + part / 2;
    // It never gets thinner than the end.
    points.push([at / last * 1000, Math.max(i + 1 >= last ? end : thin, most ? (hours[i] ?? 0) / most * half : 0)]);
  }
  points.push([1000, end]);
  return points;
}

/** The hours worth a label: the largest ones, not next to each other when `apart`. Hours in a row with about the
 *  same use share one, in their middle. */
function peaks(hours: (number | null)[], least: number, apart: boolean) {
  const chosen: number[] = [];
  const runs: { value: number; from: number; to: number }[] = [];
  hours.forEach((hour, i) => {
    const value = hour ?? 0, run = runs.at(-1);
    if (value < least) return;
    if (run?.to === i - 1 && Math.abs(value - run.value) <= run.value * .03) run.to = i;
    else runs.push({ value, from: i, to: i });
  });
  const sorted = runs.sort((a, b) => b.value - a.value).map(({ from, to }) => from + to >> 1);
  for (const i of sorted) if (!apart || chosen.every(other => Math.abs(other - i) > 2)) chosen.push(i);
  return chosen;
}

/** The stream of today. Pointing at an hour tells `pick` about it. */
export function Stream({ from, hours, now, most, dry, of, picked, pick }: {
  from: number; hours: (number | null)[]; now: number; most: number; dry: boolean; of: ValueConfig; picked: number | null; pick: (hour: number | null) => void;
}) {
  const across = wide.value;
  // In pixels of the drawing, which is stretched along the stream only. On a wide screen the middle is `--middle`
  // of the styles, and the widest hour stays under the title.
  const [size, half] = across ? [440, 100] : [390, 80], end = dry ? 1.5 : 9, middle = across ? 205 : size / 2;
  const last = Math.max(.5, now), count = Math.ceil(last), every = count <= 6 ? 1 : across ? 2 : 3;
  // On a wide screen the labels are inside of the stream, where there is room. On a phone they are beside it.
  // The hour that goes on is too short for one.
  const labels = most ? peaks(across ? hours.slice(0, count - 1) : hours, most * (across ? 60 / half : .3), !across) : [];
  return <div class={across ? 'stream across' : 'stream'}>
    <svg viewBox={across ? `0 0 1000 ${size}` : `0 0 ${size} 1000`} preserveAspectRatio="none" aria-hidden="true">
      <path d={shape(stream(hours, last, most, half, 1.5, end), middle, !across)} />
    </svg>
    <div class="hours" role="group" aria-label={t`Hour by hour`} onPointerLeave={() => pick(null)}>
      {Array.from({ length: count }, (_, i) => {
        const value = hours[i] ?? null, width = value !== null && most ? Math.max(end, value / most * half) : end;
        const show = () => pick(i), inside = across && labels.includes(i);
        // On a phone, the usual day is written at the end, on the right.
        const left = !across && i / last > .75;
        return <button key={i} type="button" style={{ flexGrow: Math.min(1, last - i), '--half': across ? `${width / 16}rem` : `${width / size * 100}%` }}
          class={i === picked ? 'on' : undefined} onPointerEnter={show} onFocus={show} onBlur={() => pick(null)} onClick={show}
          aria-label={`${span(from, i, count)}: ${value === null ? t`no reading` : amountText(value, of)}`}>
          {value !== null && (i === picked || labels.includes(i)) &&
            <b class={inside ? 'inside' : left ? 'left' : undefined}>{i === picked || of.kind === 'water' ? amountText(value, of) : number(value, 2)}</b>}
          {/* The hour that just began has no room for its name. */}
          {i % every === 0 && (!across || i === 0 || (last - i) / last > .05) && <span>{hourText(from + i * 3600000)}</span>}
        </button>;
      })}
    </div>
  </div>;
}

/** An hour of today, in words. */
export const span = (from: number, hour: number, count: number) => hour === count - 1
  ? t`since ${hourText(from + hour * 3600000)}` : t`between ${hourText(from + hour * 3600000)} and ${hourText(from + (hour + 1) * 3600000)}`;

/** The stream before anything was read, on a wide screen. */
export const Thread = () => <svg class="thread" viewBox="0 0 1000 40" preserveAspectRatio="none" aria-hidden="true"><path d={shape([[0, 2], [930, 2], [1000, 9]], 20)} /></svg>;

/** Where the stream turns down into the tank, on a wide screen. */
export const Bend = () => <svg class="bend" viewBox="0 0 96 72" aria-hidden="true">
  <path d="M0 6C52 6 80 23 80 72H62C62 41 44 24 0 24Z" />
</svg>;

/** How high the tank is filled: what is written at its bottom always stays under water. `part` is 1 for a usual day. */
const height = (part: number) => `calc(var(--floor) + ${Math.min(2.4, Math.max(0, part)).toFixed(3)} * var(--usual))`;

export function Tank({ part, dry, mark, children }: { part: number; dry: boolean; mark: { text: string; name: string } | null; children: ComponentChildren }) {
  return <div class="tank" style={{ '--level': height(part) }}>
    {!dry && <i class="fall" />}
    {mark && <div class="mark" style={{ bottom: height(1) }}><p><strong>{mark.text}</strong>{mark.name}</p></div>}
    <div class="water">{children}</div>
  </div>;
}
