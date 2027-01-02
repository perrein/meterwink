// How the meter is read: how often, with which light, and what is accepted.

import { useLayoutEffect, useRef, useState } from 'preact/hooks';
import { HEIGHT, WIDTH, image, type Config, type ValueConfig } from '../base/api';
import { atWork, average } from '../base/energy';
import { duration, number, t, written } from '../base/i18n';
import { drawTurned } from '../base/photos';
import { age, chosen, loadReference, remaining, shown, state, step } from '../base/store';
import { Written, change, changeValue, readWithThem } from '../parts/form';
import { Glance, Line, Lines, Rest, type PartProps } from '../parts/lines';
import { Button, Choice, Field, Range, Row, Stepper, Toggle } from '../parts/ui';
import { ValueTabs } from '../parts/values';
import { ModelChoice, UNREADABLE, isUnusual, limitOf, type Rule } from './options';
import { inWatts } from './power';

// --- Pace ---

const PACES = [1, 5, 15, 60];
export const every = (minutes: number) =>
  !minutes ? t`on demand` : minutes === 1 ? t`every minute` : minutes === 60 ? t`every hour` : t`every ${minutes} min`;

/** So that a pace is not chosen blindly. */
function Paces({ device, settings }: PartProps) {
  const all = [...new Set([...PACES, settings.interval])].filter(Boolean).sort((a, b) => a - b);
  return <div>
    <table class="changes">
      <thead><tr><th>{t`Pace`}</th><th>{t`At work each day`}</th><th>{t`Energy use`}</th></tr></thead>
      <tbody>{all.map(interval => {
        const config = { ...settings, interval };
        return <tr key={interval} aria-current={interval === settings.interval ? 'true' : undefined}>
          <th>{duration(interval * 60)}</th><td>{duration(atWork(device, config) * 86400)}</td><td>{inWatts(average(device, config).total)}</td>
        </tr>;
      })}</tbody>
    </table>
    <p class="soft">{t`Meanwhile the camera and the lamp work too.`}</p>
  </div>;
}

/** Any number of minutes that the buttons do not offer. */
const OTHER = -1;

function PaceLine({ device, settings }: PartProps) {
  const { interval } = settings, [other, setOther] = useState(interval > 0 && !PACES.includes(interval));
  return <Line id="pace" name={t`Pace`} value={every(interval)}
    help={<>{interval ? t`One reading ${every(interval)}: ${Math.round(1440 / interval)} per day.` : t`The device only reads when you ask for it.`} {t`Every 5 minutes suits nearly all meters.`}</>}>
    <Choice label={t`Time between two readings`} value={other ? OTHER : interval} names={[...PACES.map(minutes => [minutes, duration(minutes * 60)] as [number, string]), [0, t`On demand`], [OTHER, t`Another`]]}
      set={minutes => { setOther(minutes === OTHER); if (minutes !== OTHER) change({ interval: minutes }); }} />
    {other && <Field label={t`Another pace, in minutes`}>
      <Written value={interval || ''} number={[1, 1440]} inputMode="numeric" placeholder={t`such as 30`} set={text => { if (text) change({ interval: Math.round(Number(text)) }); }} />
    </Field>}
    <Paces device={device} settings={settings} />
  </Line>;
}

// --- Lamp ---

const lampOf = ({ pins }: Config) => pins.find(pin => ['lamp', 'switched_lamp', 'strip'].includes(pin.role));
/** How many times a mechanical relay switches before it wears out. */
const SWITCHES = 100000;

function LampLine({ device: { device, test_photo, demo }, settings }: PartProps) {
  const { camera, interval } = settings, pin = lampOf(settings), own = device.lamp, any = own || !!pin;
  const canvas = useRef<HTMLCanvasElement>(null);
  const [picture, setPicture] = useState<ImageBitmap | null>(null);
  useLayoutEffect(() => { if (picture && canvas.current) drawTurned(canvas.current.getContext('2d')!, picture, shown.peek()!.rotation); });
  const set = (part: Partial<Config['camera']>) => change({ camera: { ...camera, ...part } });
  const relay = pin?.role === 'switched_lamp', lasts = interval * 60 * SWITCHES;
  return <Line id="lamp" name={t`Lamp`} value={!any ? t`none` : relay ? t`on a relay` : camera.lamp ? `${camera.lamp} %` : t`off`}
    help={any ? t`It is on during each photo. The digits must be clear, without a reflection.` : t`This board has no lamp. In a dark place, connect one to a free pin.`}>
    {any && <>
      <Range label={own && relay ? t`Lamp of the board` : t`Brightness`} value={camera.lamp} min={0} max={100} step={5} set={lamp => set({ lamp })} format={v => v ? `${v} %` : t`off`} />
      <Range label={t`Lit before the photo`} value={camera.warm_up / 10} min={1.5} max={10} step={.5} set={seconds => set({ warm_up: Math.round(seconds * 10) })} format={v => t`${number(v, 1)} s`} />
      {camera.warm_up > 15 && <p class="soft">{t`For a lamp that takes time to reach its full brightness. Each reading is longer.`}</p>}
      {picture && <canvas ref={canvas} class="photo" width={WIDTH} height={HEIGHT} role="img" aria-label={t`What the camera sees now`} />}
      {(test_photo || demo) && <p class="soft">{t`A test photo replaces the camera: the lamp changes nothing to it.`}</p>}
    </>}
    {pin && <div>
      {own && <Toggle label={t`Use the lamp of the board too`} value={camera.board_lamp} set={board_lamp => set({ board_lamp })} />}
      <Row label={pin.name}>{`GPIO ${pin.number}`}</Row>
    </div>}
    {relay && lasts > 0 && lasts < 2 * 365 * 86400 && <p class="soft">{t`At this pace, a mechanical relay wears out in about ${duration(lasts)}. An electronic one does not.`}</p>}
    <div class="actions">
      {any && <Button kind="main" act={async () => { setPicture(state.peek()?.demo ? await loadReference() : await image('POST', 'photo', camera)); }}>{t`Take a test photo`}</Button>}
      <a class="button" href="#device/board/pins">{pin ? t`Change the other lamp` : t`Connect another lamp`}</a>
    </div>
  </Line>;
}

// --- What is accepted ---

type Rules = Pick<ValueConfig['meter'], 'unreadable' | 'use_previous' | 'allow_decrease' | 'repair_doubtful' | 'check_digit_changes'>;
const NORMAL: Rules = { unreadable: 'replace_start', use_previous: true, allow_decrease: false, repair_doubtful: true, check_digit_changes: false };
const LEVELS: Record<'normal' | 'strict', Rules> = { normal: NORMAL, strict: { ...NORMAL, unreadable: 'refuse', repair_doubtful: false } };
type Level = keyof typeof LEVELS | 'own';
const TEXTS: Record<Level, [name: string, value: string, help: string]> = {
  normal: [t`Normal`, t`normal`, t`An impossible value is refused, and the last one stays.`],
  strict: [t`Strict`, t`strict`, t`The reading is also refused as soon as a single digit cannot be read.`],
  own: [t`My own rules`, t`your own rules`, t`You choose each rule.`],
};
const levelOf = (meter: Rules): Level =>
  (Object.keys(LEVELS) as (keyof typeof LEVELS)[]).find(level => (Object.keys(NORMAL) as (keyof Rules)[]).every(key => meter[key] === LEVELS[level][key])) ?? 'own';

function RulesLine({ value }: { value: ValueConfig }) {
  const { meter } = value, [own, setOwn] = useState(false), level = own ? 'own' : levelOf(meter);
  const set = (part: Partial<Rules>) => changeValue(value.id, ({ meter }) => ({ meter: { ...meter, ...part } }));
  const flag = (label: string, text: string | undefined, key: Exclude<keyof Rules, 'unreadable'>) => <Toggle label={label} text={text} value={meter[key]} set={value => set({ [key]: value })} />;
  return <Line id="rules" name={t`What is accepted`} value={TEXTS[levelOf(meter)][1]} help={TEXTS[level][2]}>
    <Choice label={t`What is accepted`} hidden value={level} names={(Object.keys(TEXTS) as Level[]).map(level => [level, TEXTS[level][0]])}
      set={level => { setOwn(level === 'own'); if (level !== 'own') set(LEVELS[level]); }} />
    {level === 'own' && <div>
      <Row label={t`If a digit cannot be read`} text={UNREADABLE[meter.unreadable][1]} control wide>
        <select value={meter.unreadable} onChange={e => set({ unreadable: e.currentTarget.value as Rule })}>
          {Object.entries(UNREADABLE).map(([rule, [name]]) => <option key={rule} value={rule}>{name}</option>)}
        </select>
      </Row>
      {flag(t`Compare with the value before`, t`An impossible value is refused, and the last one stays.`, 'use_previous')}
      {meter.use_previous && flag(t`Accept that the value decreases`, t`For a meter that can turn backwards`, 'allow_decrease')}
      {meter.use_previous && flag(t`Correct doubtful digits`, t`If the value is impossible, the last digits known replace those that the models hesitate on.`, 'repair_doubtful')}
      {flag(t`Correct inconsistent changes of digits`, undefined, 'check_digit_changes')}
    </div>}
  </Line>;
}

function FlowLine({ value }: { value: ValueConfig }) {
  const { meter, unit } = value, limit = limitOf(value);
  /** Kept here while there is no limit. */
  const [hourly, setHourly] = useState(limit?.hourly ?? true), name = t`Highest flow`;
  const set = (most: number, hourly: boolean) => {
    setHourly(hourly);
    changeValue(value.id, ({ meter }) => ({ meter: { ...meter, rate_limit: !(most > 0) ? 'off' : hourly ? { per_minute: most / 60 } : { per_reading: most } } }));
  };
  if (!meter.use_previous) return <Line id="flow" name={name} value={t`not compared`} help={t`The value is not compared with the one before.`} />;
  return <Line id="flow" name={name} value={!limit ? t`no limit` : limit.hourly ? t`${number(limit.most)} ${unit} per hour` : t`${number(limit.most)} ${unit} per reading`}
    help={t`Above, the reading is refused. Leave it empty for no limit.`}>
    <Field label={t`Highest flow, in ${unit}`}><Written value={limit?.most ?? ''} number={[0, 1e9]} inputMode="decimal" placeholder={t`no limit`} set={text => set(Number(text), hourly)} /></Field>
    <Choice label={t`Counted`} value={hourly ? 'hour' : 'reading'} names={[['hour', t`per hour`], ['reading', t`per reading`]]} set={by => set(limit?.most ?? 0, by === 'hour')} />
  </Line>;
}

export function ReadingPart({ device, settings }: PartProps) {
  const used = chosen.value!, value = settings.values.find(({ id }) => id === used.id) ?? settings.values[0]!;
  const last = device.last.find(({ id }) => id === used.id), took = device.steps.reduce((sum, [, time]) => sum + time, 0);
  const models = [settings.digit_model, settings.second_digit_model, settings.third_digit_model].filter(Boolean).length;
  const names = { photos: t`Photos for one reading`, models: t`Models` };
  return <>
    <ValueTabs />
    <Glance facts={[
      [last?.value ? `${written(last.value)} ${used.unit}` : '–', age.value === null ? t`last value` : age.value < 5 ? t`read just now` : t`read ${duration(age.value)} ago`],
      [remaining.value === null ? '–' : duration(remaining.value), remaining.value === null ? t`only read on demand` : t`until the next reading`],
      [took ? t`${number(took / 1000, 1)} s` : '–', t`for one reading`],
    ]}>
      <Button disabled={step.value !== null} act={readWithThem}>{t`Read now`}</Button>
      <a class="button" href="#device/reading/lamp">{t`Try the lamp`}</a>
      <a class="button" href="#reading">{t`See the readings`}</a>
    </Glance>
    <Lines>
      <PaceLine device={device} settings={settings} />
      <LampLine device={device} settings={settings} />
      <RulesLine key={`rules ${value.id}`} value={value} />
      <FlowLine key={`flow ${value.id}`} value={value} />
      <Rest names={names}>
        <Line id="photos" name={names.photos} value={t`${settings.attempts} at most`} help={t`Another one is taken at once when a reading is refused.`}>
          <Stepper label={t`Photos at most for one reading`} value={settings.attempts} least={1} most={5} set={attempts => change({ attempts })} />
        </Line>
        <Line id="models" name={names.models} value={isUnusual(settings) ? t`chosen by you` : t`our own`}
          help={models > 1 ? t`${models} models vote on each digit. If they do not agree, the device takes another photo.` : t`If a digit is not sure, the device takes another photo.`}>
          <ModelChoice chosen={settings} set={change} />
        </Line>
      </Rest>
    </Lines>
  </>;
}
