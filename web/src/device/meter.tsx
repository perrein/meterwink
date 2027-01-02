// The meter: what the camera sees of it, what it counts, and how its number is made.

import { useLayoutEffect, useRef, useState } from 'preact/hooks';
import { HEIGHT, WIDTH, type Config, type Night, type State } from '../base/api';
import { hourText, number, t } from '../base/i18n';
import { COLOURS, drawTurned, outline, wholes } from '../base/photos';
import { chosen, config, loadReference, photo, shown, state, step } from '../base/store';
import { When } from '../pages/meter';
import { Counter, IN_SETUP, Problem, Unread } from '../parts/counter';
import { Written, change, changeValue, readWithThem } from '../parts/form';
import { Line, Lines, Rest, type PartProps } from '../parts/lines';
import { Button, Choice, Field, Row, Stepper } from '../parts/ui';
import { ValueTabs } from '../parts/values';
import { KINDS } from '../setup/first';
import { hasPlaces } from '../setup/work';

/** The reference photo, with the frames of all values. */
function Reference({ mark, settings }: { mark: number; settings: Config }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [reference, setReference] = useState<ImageBitmap | null>(null);
  // Before the page is painted: a photo that is already here must not blink.
  useLayoutEffect(() => { loadReference().then(setReference, () => {}); }, [mark, state.value?.demo, photo.value]);
  useLayoutEffect(() => {
    if (!reference) return;
    const context = canvas.current!.getContext('2d')!;
    drawTurned(context, reference, settings.rotation);
    for (const value of settings.values) {
      value.digits.forEach((area, i) => outline(context, area, i < wholes(value) ? COLOURS.digit : COLOURS.fraction, 2));
      value.needles.forEach(area => outline(context, area, COLOURS.needle, 2, true));
    }
  }, [reference, settings]);
  // It has its place from the start, so that nothing moves when the photo comes.
  return <canvas ref={canvas} class="photo" width={WIDTH} height={HEIGHT} role="img" aria-label={t`The reference photo, with its frames`} />;
}

/** What someone has to look at in the photo or its frames, after the last reading. */
export const unseen = ({ last }: State) => last.find(({ status }) => IN_SETUP.includes(status));

const places = (values: Config['values']) => {
  const of = (what: 'digits' | 'needles') => values.reduce((sum, value) => sum + value[what].length, 0);
  const digits = of('digits'), needles = of('needles');
  const names = [digits && (digits > 1 ? t`${digits} digits` : t`1 digit`), needles && (needles > 1 ? t`${needles} needles` : t`1 needle`)];
  return names.filter(Boolean).join(', ') || t`to do`;
};

/** The hours of a day, with those of the night. */
function Hours({ night: { from, to }, set }: { night: Night; set: (night: Night) => void }) {
  const isNight = (hour: number) => from < to ? hour >= from && hour < to : hour >= from || hour < to;
  const text = (hour: number) => hourText(new Date(2020, 0, 1, hour).getTime());
  const choose = (label: string, key: 'from' | 'to', other: number) => <Field label={label}>
    <select value={key === 'from' ? from : to} onChange={e => set({ from, to, [key]: Number(e.currentTarget.value) })}>
      {Array.from({ length: 24 }, (_, hour) => <option key={hour} value={hour} disabled={hour === other}>{text(hour)}</option>)}
    </select>
  </Field>;
  return <>
    <div class="clock" aria-hidden="true">
      <div>{Array.from({ length: 24 }, (_, hour) => <i key={hour} class={isNight(hour) ? 'on' : undefined} />)}</div>
      <p>{[0, 6, 12, 18].map(hour => <span key={hour}>{text(hour)}</span>)}</p>
    </div>
    <div class="pair">{choose(t`Start of the night`, 'from', to)}{choose(t`End of the night`, 'to', from)}</div>
  </>;
}

export const nightText = ({ from, to }: Night) => {
  const text = (hour: number) => hourText(new Date(2020, 0, 1, hour).getTime());
  return t`from ${text(from)} to ${text(to)}`;
};

export function MeterPart({ device, settings }: PartProps) {
  // The photo, its frames and its value are those of a demonstration. What is set is always the real meter.
  const seen = shown.value!, used = chosen.value!, value = settings.values.find(({ id }) => id === used.id) ?? settings.values[0]!;
  const ready = hasPlaces(seen), last = device.last.find(({ id }) => id === used.id), { meter, unit, kind } = value, units = KINDS[kind][1];
  const set = (part: Partial<typeof meter>) => changeValue(value.id, ({ meter }) => ({ meter: { ...meter, ...part } }));
  const shift = meter.decimal_shift, names = { extra: t`One digit more`, point: t`Decimal point`, turn: t`Turn of the last drum`, blank: t`Blank places before the number` };
  return <>
    <ValueTabs />
    <div class="hero">
      {device.reference !== null && <Reference mark={device.reference} settings={seen} />}
      <div class="stack">
        {ready ? <>
          {last?.raw ? <div class="stack tight"><Counter value={last.raw} config={used} photo={photo.value} last={last} /><Unread config={used} last={last} /></div> : !last && <p>{t`First reading to come`}</p>}
          {last && <Problem last={last} quiet />}
          <p class="soft"><When /></p>
          <div class="actions">
            <Button kind="main" disabled={step.value !== null} act={readWithThem}>{t`Read now`}</Button>
            <a class="button" href="#setup">{t`Change the frames`}</a>
            <a class="button" href="#setup/photo">{t`Take the photo again`}</a>
          </div>
        </> : <>
          <p>{t`Show it your meter in three steps.`}</p>
          <div class="actions"><a class="button main" href="#setup/first">{t`Start the setup`}</a></div>
        </>}
      </div>
    </div>
    <Lines>
      <Line id="frames" name={t`Photo and frames`} value={places(seen.values)} warns={!ready || !!unseen(device)}
        help={seen.markers.length ? t`With ${seen.markers.length} markers, the device finds the meter again if it moves a little.` : t`Without markers, the device must not move at all.`}>
        {seen.values.length > 1 && <div>{seen.values.map(one => <Row key={one.id} label={one.name}>{places([one])}</Row>)}</div>}
        <div class="actions">
          <a class="button" href={ready ? '#setup' : '#setup/first'}>{ready ? t`Change the frames` : t`Start the setup`}</a>
          {ready && <a class="button" href="#setup">{t`The meter shows another number`}</a>}
        </div>
      </Line>
      <Line id="kind" name={t`What it counts`} value={`${KINDS[kind][0]}, ${unit}`} help={t`The name and the unit that all pages show.`}>
        <Choice label={t`The meter counts`} value={kind} names={(Object.keys(KINDS) as (typeof kind)[]).map(kind => [kind, KINDS[kind][0]])}
          set={kind => changeValue(value.id, ({ unit }) => {
            const units = KINDS[kind][1];
            // One that suits the other kind too stays.
            return { kind, unit: units.length && !units.includes(unit) ? units[0]! : unit };
          })} />
        {units.length > 0 && <Choice label={t`Unit`} value={unit} names={units.map(unit => [unit, unit])} set={unit => changeValue(value.id, () => ({ unit }))} />}
        <Field label={units.length ? t`Another unit` : t`Unit`}>
          <Written value={units.includes(unit) ? '' : unit} maxLength={6} set={unit => { if (unit) changeValue(value.id, () => ({ unit })); }} />
        </Field>
      </Line>
      <Line id="night" name={t`Search for leaks`} value={nightText(settings.night)} help={t`Hours when nobody uses anything. If the meter still turns in each of them, there is a leak.`}>
        <Hours night={settings.night} set={night => change({ night })} />
      </Line>
      <Rest names={names}>
        <Line id="extra" name={names.extra} on={meter.extended_resolution} set={extended_resolution => set({ extended_resolution })} help={t`Adds the position of the last drum or needle.`} />
        <Line id="point" name={names.point} value={!shift ? t`not moved` : shift > 0 ? t`${shift} to the right` : t`${-shift} to the left`} help={t`To go from litres to m³, for example.`}>
          <Stepper label={t`Move the decimal point to the right by`} value={shift} least={-9} most={9} set={decimal_shift => set({ decimal_shift })} />
        </Line>
        <Line id="turn" name={names.turn} value={number(meter.drum_change_start / 10, 1)} help={t`The last drum starts to turn when the needle is past this point.`}>
          <Field label={t`From 0 to 9.9`}><Written value={meter.drum_change_start / 10} number={[0, 9.9]} inputMode="decimal"
            set={text => { if (text) set({ drum_change_start: Math.round(Number(text) * 10) }); }} /></Field>
        </Line>
        <Line id="blank" name={names.blank} on={meter.ignore_leading_unreadable} set={ignore_leading_unreadable => set({ ignore_leading_unreadable })}
          help={t`For a display that does not show the first zeros. These places do not count as unreadable digits.`} />
      </Rest>
    </Lines>
  </>;
}
/** What the menu says of it. */
export const meterState = () => { const value = config.value!.values; return value.length > 1 ? t`${value.length} values` : `${KINDS[value[0]!.kind][0]}, ${value[0]!.unit}`; };
