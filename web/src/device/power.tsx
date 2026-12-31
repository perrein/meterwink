// How fast the chip works, how hot it is, and how much power the device takes.

import { useState } from 'preact/hooks';
import type { Config, State } from '../base/api';
import { average, boardOf, type Energy, range, yearly } from '../base/energy';
import { number, t } from '../base/i18n';
import { config, state } from '../base/store';
import { SaveBar, saveSettings, useForm } from '../parts/form';
import { Button, Dialog, Field, Row, Segments, Toggle } from '../parts/ui';

type Speed = '80' | '160' | '240';
const SPEEDS: Record<Speed, string> = { 80: '80 MHz', 160: '160 MHz', 240: '240 MHz' };
const EFFECTS: Record<Speed, string> = {
  80: t`Readings take up to three times as long as at 240 MHz. For a board that gets too hot.`,
  160: t`Readings take up to half as long again as at 240 MHz. Good for a weak power supply.`,
  240: t`The shortest readings.`,
};
/** In degrees Celsius. The memory of these boards is made for less heat than their chip. */
const HOT = 75;

export const isHot = ({ device }: State) => device.temperature !== null && device.temperature >= HOT;
export const temperatureOf = ({ device: { temperature } }: State) => temperature === null ? null : `${number(temperature, 0)}\u00a0°C`;

const PARTS: [Exclude<keyof Energy, 'total'>, string][] = [
  ['wifi', t`Wi-Fi`], ['chip', t`Chip`], ['camera', t`Camera and lamp`], ['others', t`Rest of the board`],
];
/** An estimate does not tell more than this. A measure does. */
const step = () => config.value?.power.board ? .01 : .05;
const rounded = (watts: number) => number(Math.round(watts / step()) * step(), 2);
export const inWatts = (watts: number) => t`${rounded(watts)} W`;

/** In watts: less is not possible with the Wi-Fi, more is another device. */
const LEAST = .1, MOST = 3;

function Measure({ set, close }: { set: (board: number) => void; close: () => void }) {
  const [text, setText] = useState(''), shown = parseFloat(text.replace(',', '.'));
  return <Dialog close={close}>
    <h2>{t`Correct it with a USB meter`}</h2>
    <form class="stack" onSubmit={e => e.preventDefault()}>
      <p>{t`Put the meter between the power adapter and the device. Then close all the pages of the device, wait for a minute, and note the power that it shows between two readings.`}</p>
      <Field label={t`Power shown, in watts`}>
        <input inputMode="decimal" autocomplete="off" value={text} placeholder={t`such as ${number(.25, 2)}`} onInput={e => setText(e.currentTarget.value)} />
      </Field>
      <div class="actions">
        <Button act={close}>{t`Cancel`}</Button>
        {/* What was measured is the device with the settings in use, not those of the form. */}
        <Button kind="main" type="submit" disabled={!(shown >= LEAST && shown <= MOST)} act={() => { set(boardOf(state.value!, config.value!.power, shown)); close(); }}>{t`Use it`}</Button>
      </div>
    </form>
  </Dialog>;
}

/** With the settings of the form, even before they are saved. */
function EnergyUse({ power, changed, set }: { power: Config['power']; changed: boolean; set: (board: number) => void }) {
  const [measuring, setMeasuring] = useState(false);
  const settings = config.value!, energy = average(state.value!, settings, power), [least, most] = range(energy.total, power);
  const more = energy.total - average(state.value!, settings).total;
  return <><div class="aside energy">
    <h2>{t`Energy use`}</h2>
    <p><strong>{t`about ${inWatts(energy.total)}`}</strong> <span>{t`from ${rounded(least)} to ${inWatts(most)}`}</span> <span>{t`around ${number(yearly(energy.total), 0)} kWh per year`}</span></p>
    {changed && <p class="more">{Math.abs(more) < step() / 2 ? t`No real difference with now` : more < 0 ? t`${inWatts(-more)} less than now` : t`${inWatts(more)} more than now`}</p>}
    <ul>{PARTS.map(([part, name]) => <li key={part}>
      <span>{name}</span><span class="track"><i style={{ width: `${100 * energy[part] / energy.total}%` }} /></span><span>{Math.round(100 * energy[part] / energy.total)} %</span>
    </li>)}</ul>
    <p class="soft">{power.board ? t`Worked out from what your USB meter showed. The power adapter and added lamps come on top.`
      : t`An estimate, from the datasheets of the parts and from what others measured on such boards: this one cannot measure itself. The power adapter and added lamps come on top.`}</p>
    <div class="actions">
      <Button act={() => setMeasuring(true)}>{power.board ? t`Measure again` : t`Correct it with a USB meter`}</Button>
      {power.board > 0 && <Button act={() => set(0)}>{t`Forget the measure`}</Button>}
    </div>
  </div>{measuring && <Measure close={() => setMeasuring(false)} set={set} />}</>;
}

export function PowerSection({ settings }: { settings: Config['power'] }) {
  const { form, change, changed, undo } = useForm(settings);
  const all = state.value!, { device, steps } = all, speed = String(form.speed) as Speed;
  const took = steps.reduce((sum, [, time]) => sum + time, 0), temperature = temperatureOf(all);
  return <section class="beside"><div>
    {device.speed < settings.speed && <p class="message">{t`The power supply was too weak: the board stays at ${device.speed} MHz until its next start.`}</p>}
    <div class="stack tight">
      <Segments label={t`Speed of the chip`} names={SPEEDS} value={speed} set={speed => change({ speed: Number(speed) })} />
      <p class="soft">{EFFECTS[speed]} {speed === '240' && device.chip === 'esp32' && t`Many ESP32-CAM boards restart at this speed: they need a good power supply.`}</p>
    </div>
    <div>
      <Toggle label={t`Slow down at rest`} text={t`80 MHz between two readings, and full speed as soon as there is work.`} value={form.rest} set={rest => change({ rest })} />
      <Toggle label={t`Let the Wi-Fi rest too`} text={device.wifi.restless ? t`Not with your router, which does not bear it: the device noticed, and keeps the Wi-Fi awake.` : t`While nobody looks at these pages: the biggest saving.`} value={form.wifi_rest} set={wifi_rest => change({ wifi_rest })} />
      {temperature && <Row label={t`Temperature of the chip`} text={isHot(all) ? t`Too hot: give it some air, or a lower speed.` : t`Always warmer than the air around it.`}>{temperature}</Row>}
      {took > 0 && <Row label={t`Last reading`}>{t`${number(took / 1000, 1)} s`}</Row>}
    </div>
    <SaveBar changed={changed} undo={undo} save={() => saveSettings({ power: form })} />
  </div><EnergyUse power={form} changed={changed} set={board => change({ board })} /></section>;
}
