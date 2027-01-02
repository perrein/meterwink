// The value as on the meter: drums, dials, and what the camera saw of them.

import { useLayoutEffect, useRef } from 'preact/hooks';
import { HEIGHT, WIDTH, put, type Config, type Last, type Rect, type ValueConfig } from '../base/api';
import { inside, number, t, written } from '../base/i18n';
import { COLOURS, align, drawTurned, outline, wholes } from '../base/photos';
import { config as settings, readNow, state, step } from '../base/store';
import { Button } from './ui';

const TURNS = [...'01234567890123456789'];

function Drum({ digit, fraction, unread }: { digit: string; fraction: boolean; unread: boolean }) {
  const strip = useRef<HTMLSpanElement>(null);
  /** Null until something is shown: a drum only rolls from one digit to another. */
  const at = useRef<number | null>(null);
  useLayoutEffect(() => {
    const element = strip.current;
    if (!element) return;
    // Always forward, as a real drum: from 9 to 0 through the second turn.
    const from = (at.current ?? Number(digit)) % 10, to = Number(digit) < from ? Number(digit) + 10 : Number(digit);
    element.style.transition = 'none';
    element.style.setProperty('--at', String(from));
    // Makes the browser take this position before leaving it.
    void element.offsetHeight;
    element.style.transition = '';
    element.style.setProperty('--at', String(to));
    at.current = to;
  }, [digit]);
  return <span class={unread ? 'drum unread' : fraction ? 'drum fraction' : 'drum'}>
    <span class="digits" ref={strip}>{TURNS.map((turn, i) => <span key={i}>{turn}</span>)}</span>
  </span>;
}

/** The settings may have changed since the reading. */
const matches = (config: ValueConfig, last: Last) =>
  last.seen?.digits.length === config.digits.length && last.seen.needles.length === config.needles.length;

/** The digits, then the needles, that the photo of this reading did not show. */
function unreadOf(config: ValueConfig, last: Last | undefined): number[] {
  if (!last || !matches(config, last)) return [];
  const { digits, needles } = last.seen!, all = [...digits, ...needles];
  // Some displays have nothing before the number.
  const first = config.meter.ignore_leading_unreadable ? all.findIndex(tenths => tenths !== null) : 0;
  return all.flatMap((tenths, i) => tenths === null && i >= first ? [i] : []);
}

/** Says what stands for the digits that were not read. */
export function Unread({ config, last }: { config: ValueConfig; last: Last | undefined }) {
  if (!unreadOf(config, last).length) return null;
  return <p class="soft">{last!.status !== 'valid' ? t`In white: not read on this photo.` : last!.guessed ? t`In white: never read yet, 0 stands for it.` : t`In white: not read on this photo, the last known digit stays.`}</p>;
}

/** A place that was read, cut out of the photo. */
function Cut({ photo, transform, area, round, large }: { photo: ImageBitmap; transform: number[]; area: Rect; round?: boolean; large?: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => {
    const context = canvas.current!.getContext('2d')!;
    context.setTransform(2, 0, 0, 2, 0, 0);
    context.translate(-area.x, -area.y);
    align(context, transform);
    context.drawImage(photo, 0, 0);
  }, [photo, transform, area]);
  return <canvas ref={canvas} class={large ? 'cut face large' : round ? 'cut face' : 'cut'} width={area.width * 2} height={area.height * 2} aria-hidden="true" />;
}

interface CounterProps {
  value: string;
  config: ValueConfig;
  /** Shows what the camera saw above each drum. */
  photo?: ImageBitmap | null;
  last?: Last;
  picked?: number | null;
  pick?: (place: number | null) => void;
  /** They are being read: they appear again one after the other. */
  busy?: boolean;
}

/** Black drums for whole units and red ones for the rest. */
export function Counter({ value, config, photo, last, picked, pick, busy }: CounterProps) {
  const [start = '', rest = ''] = value.split('.');
  const whole = start.padStart(wholes(config), '0'), digits = [...whole, ...rest];
  const { digits: areas, needles } = config, shift = config.meter.decimal_shift, unread = unreadOf(config, last);
  // With zeros added at the end, the drums are not those of the meter any more.
  const above = photo && last && matches(config, last) && shift <= 0 ? { photo, transform: last.seen!.transform } : null;
  const cut = (i: number) => {
    const round = i >= areas.length, area = round ? needles[i - areas.length] : areas[i];
    // The last needle has the room of the digit that it adds.
    const large = round && i === areas.length + needles.length - 1 && i < digits.length - 1;
    return area ? <Cut {...above!} area={area} round={round} large={large} /> : <span class="cut" />;
  };
  return <div class={busy ? 'counter busy' : 'counter'} role="img" aria-label={`${written(value)} ${config.unit}`} style={{ '--drums': digits.length }}>
    {digits.map((digit, i) => {
      // Counted from the point, so that a longer value does not move the other drums.
      const place = i - whole.length;
      return <span key={place} class={i === picked ? 'place on' : 'place'} style={{ '--place': i }}
        onPointerEnter={pick && (() => pick(i))} onPointerLeave={pick && (() => pick(null))}>
        {above && cut(i)}
        <Drum digit={digit} fraction={place >= 0} unread={unread.includes(i)} />
      </span>;
    })}
    <span class="unit">{config.unit}</span>
  </div>;
}

const MARKS = Array.from({ length: 10 }, (_, digit) => {
  const angle = digit * Math.PI / 5;
  const at = (radius: number) => [50 + radius * Math.sin(angle), 50 - radius * Math.cos(angle)];
  return { digit, line: `M${at(46)}L${at(41)}`, x: at(32)[0], y: at(32)[1] };
});

function Dial({ tenths, reversed }: { tenths: number | null; reversed: boolean }) {
  const turn = useRef(0);
  if (tenths !== null) {
    // The shortest way from where the hand is.
    const by = (tenths * 3.6 * (reversed ? -1 : 1) - turn.current) % 360;
    turn.current += by > 180 ? by - 360 : by < -180 ? by + 360 : by;
  }
  return <svg class="dial" viewBox="0 0 100 100" role="img" aria-label={tenths === null ? t`unreadable` : number(tenths / 10, 1)}>
    <circle cx="50" cy="50" r="48" />
    {MARKS.map(({ digit, line, x, y }) => <g key={digit}>
      <path d={line} /><text x={reversed ? 100 - x! : x} y={y}>{digit}</text>
    </g>)}
    {tenths !== null && <path class="hand" style={{ transform: `rotate(${turn.current}deg)` }} d="M50 12 55 50 50 60 45 50Z" />}
  </svg>;
}

export function Dials({ last, config }: { last: Last; config: ValueConfig }) {
  if (!last.seen?.needles.length) return null;
  return <div class="dials">{last.seen.needles.map((tenths, i) => <div key={i}>
    <Dial tenths={tenths} reversed={config.needles[i]?.reversed ?? false} />
    <strong>{tenths === null ? '?' : number(tenths / 10, 1)}</strong>
    {config.digits.length > 0 && <span>×{number(10 ** (config.meter.decimal_shift - i - 1), 12)}</span>}
  </div>)}</div>;
}

// --- What the camera saw ---

/** Each place that was read, with the position found: a drum that turns is between two digits. */
export function Crops({ photo, last, config }: { photo: ImageBitmap; last: Last; config: ValueConfig }) {
  if (!last.seen || !matches(config, last)) return null;
  const { digits, needles, transform } = last.seen;
  const crop = (area: Rect, tenths: number | null, round: boolean, i: number) => <div key={`${round}${i}`} class={tenths === null ? 'crop unknown' : 'crop'}>
    <Cut photo={photo} transform={transform} area={area} round={round} />
    <span>{tenths === null ? '?' : number(tenths / 10, 1)}</span>
  </div>;
  return <div class="crops">
    {config.digits.map((area, i) => crop(area, digits[i]!, false, i))}
    {config.needles.map((area, i) => crop(area, needles[i]!, true, i))}
  </div>;
}

/** The photo with the places of all values. `picked` is a place of the value `of`. */
export function Framed({ photo, last, config, of, picked }: { photo: ImageBitmap; last: Last | undefined; config: Config; of?: ValueConfig; picked?: number | null }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => {
    const context = canvas.current!.getContext('2d')!;
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.clearRect(0, 0, WIDTH, HEIGHT);
    // Where the meter was not found, only the rotation of the settings is known.
    if (!last?.seen) return drawTurned(context, photo, config.rotation);
    align(context, last.seen.transform);
    context.drawImage(photo, 0, 0);
    context.setTransform(1, 0, 0, 1, 0, 0);
    for (const value of config.values) {
      const on = (i: number) => value === of && i === picked, { digits, needles } = value;
      digits.forEach((area, i) => outline(context, area, on(i) ? COLOURS.needle : i < wholes(value) ? COLOURS.digit : COLOURS.fraction, on(i) ? 5 : 2));
      needles.forEach((area, i) => outline(context, area, COLOURS.needle, on(digits.length + i) ? 5 : 2, true));
    }
  }, [photo, last, config, of, picked]);
  return <canvas ref={canvas} class="photo" width={WIDTH} height={HEIGHT} role="img" aria-label={t`Last photo, with the places that were read`} />;
}

// --- Problems ---

export const PROBLEMS: Record<string, [string, string]> = {
  empty: [t`Nothing to read`, t`Place the digits and needles under “Photo and frames”.`],
  unreadable: [t`Unreadable digits`, t`Check the focus, the light and the frames of the digits.`],
  decreased: [t`Value lower than the previous one`, ''],
  decreased_too_fast: [t`Large decrease`, ''],
  increased_too_fast: [t`Increase too fast`, t`It is above the highest flow.`],
  too_long: [t`Too many digits`, t`Remove some digits under “Photo and frames”.`],
  photo: [t`No photo`, t`The camera did not answer. Check its ribbon cable, then restart the device.`],
  alignment: [t`Meter not found`, t`The photo is too dark, or the device moved too far. Take the photo again, or enlarge the search area of the markers.`],
  model: [t`Reading impossible`, t`The chosen model does not fit.`],
};

/** What is corrected there. */
export const IN_SETUP = ['empty', 'unreadable', 'too_long', 'model'];

/** Every digit was read, but the value makes no sense after the one before. */
const REFUSED = ['decreased', 'decreased_too_fast', 'increased_too_fast'];

/** Why a reading failed, and what to do. `photo`: shows the way to the photo. */
export function Problem({ last, photo, quiet }: { last: Last; photo?: boolean; quiet?: boolean }) {
  if (last.status === 'valid') return null;
  const [title, advice] = PROBLEMS[last.status] ?? [last.status, ''];
  const values = settings.value?.values ?? [], name = values.length > 1 && last.raw ? values.find(({ id }) => id === last.id)?.name : '';
  const before = state.value?.previous[last.id], refused = REFUSED.includes(last.status) && !last.seen?.digits.includes(null) && before !== undefined;
  const places = last.seen ? [...last.seen.digits, ...last.seen.needles] : [], lost = places.filter(tenths => tenths === null).length;
  const read = last.raw.replace(/^0+(?=\d)/, '');
  const accept = async () => { await put('value', { id: last.id, value: Number(read) }); await readNow(); };
  return <div class="message problem">
    <h2>{name ? t`${name}: ${inside(title)}` : title}</h2>
    <p>{advice}{advice && last.raw && ' '}{refused ? t`The photo shows ${written(read)}. The value before, ${number(before, 5)}, is kept.`
      : last.status === 'unreadable' ? t`Digits not read: ${lost} of ${places.length}.`
      : last.raw && t`Read on the photo: ${written(last.raw)}.`}</p>
    {!quiet && <div class="actions">
      {photo && last.seen && <a class="button strong" href="#reading">{t`See the photo`}</a>}
      {/* The frames are on the photo that the meter is not like any more. */}
      {(!photo || !last.seen) && (last.status === 'alignment' ? <a class="button strong" href="#setup/photo">{t`Take the photo again`}</a>
        : IN_SETUP.includes(last.status) && <a class="button strong" href="#setup">{t`Change the frames`}</a>)}
      {last.status === 'unreadable' && lost * 2 <= places.length && <a class="button" href="#device/reading/rules">{t`Choose what is accepted`}</a>}
      {refused && <Button disabled={step.value !== null} act={accept}>{t`Accept ${written(read)}`}</Button>}
      <Button disabled={step.value !== null} act={readNow}>{t`Read again`}</Button>
    </div>}
  </div>;
}
