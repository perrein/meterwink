// What is connected to the free pins of the board: lamps, buttons, relays, contacts.

import { useEffect, useState } from 'preact/hooks';
import { put, type Pin, type PinRole, type State } from '../base/api';
import { saveSettings } from '../parts/form';
import { plain, t } from '../base/i18n';
import { Line } from '../parts/lines';
import { Button, Dialog, Field, Range, Row, Toggle } from '../parts/ui';

const ROLES: Record<PinRole, [string, string]> = {
  lamp: [t`Lamp`, t`Lights the meter during the photos. Its brightness is set under “Lamp”.`],
  switched_lamp: [t`Lamp on a relay`, t`On during the photos, without dimming. It stays off if the brightness is at 0 under “Lamp”.`],
  strip: [t`Strip of lights (WS2812)`, t`Lights the meter during the photos. Its brightness is set under “Lamp”.`],
  status: [t`Status light`, t`On during a reading. Blinks slowly when something is wrong, and fast without a network.`],
  button: [t`Button`, t`Reads the meter when pressed.`],
  input: [t`Contact`, t`Its state is shown here and in Home Assistant.`],
  switch: [t`Relay`, t`Turned on and off here and in Home Assistant. It is off when the device starts.`],
  dimmer: [t`Dimmer`, t`Set from 0 to 100 % here and in Home Assistant. It is off when the device starts.`],
};
const isInput = (role: PinRole) => role === 'button' || role === 'input';

const hex = (color: Pin['color']) => '#' + color.map(part => part.toString(16).padStart(2, '0')).join('');
const parts = (text: string) => [1, 3, 5].map(at => parseInt(text.slice(at, at + 2), 16)) as Pin['color'];

/** Follows the finger, but only sends the last value of a movement. */
function Dimmer({ name, level }: { name: string; level: number }) {
  const [shown, setShown] = useState<number | null>(null);
  useEffect(() => {
    if (shown === null) return;
    const timer = setTimeout(() => { void put(`pin/${name}`, { level: shown }).catch(() => {}).finally(() => setShown(null)); }, 200);
    return () => clearTimeout(timer);
  }, [shown]);
  return <Range label={t`Brightness`} value={shown ?? level} min={0} max={100} step={1} set={setShown} format={v => `${v} %`} />;
}

function Edit({ pin, others, state, close }: { pin: Pin; others: Pin[]; state: State; close: () => void }) {
  const [form, setForm] = useState(pin);
  const change = (part: Partial<Pin>) => setForm(form => ({ ...form, ...part }));
  const places = state.free_pins.filter(place => !others.some(other => other.number === place.number));
  const inputOnly = places.find(place => place.number === form.number)?.input_only ?? false;
  const roles = (Object.keys(ROLES) as PinRole[]).filter(role => !inputOnly || isInput(role));
  const place = (number: number) => {
    const { input_only, on_board } = places.find(place => place.number === number)!;
    change({ number, ...input_only && !isInput(form.role) ? { role: 'button' as const, inverted: true } : on_board === 'low_light' ? { inverted: true } : {} });
  };
  const save = async (pins: Pin[]) => { await saveSettings({ pins }); close(); };
  const finish = () => {
    const name = plain(form.name);
    if (!name) throw new Error(t`Give it a name.`);
    if (others.some(other => other.name === name)) throw new Error(t`Another pin has this name.`);
    return save([...others, { ...form, name }].sort((a, b) => a.number - b.number));
  };
  return <Dialog close={close}>
    <h2>{pin.name || t`New connection`}</h2>
    <form class="stack" onSubmit={e => e.preventDefault()}>
      <Field label={t`What is it?`}>
        <select value={form.role} onChange={e => {
          const role = e.currentTarget.value as PinRole;
          // A button or a contact usually closes to the ground, and most relay modules are on when the pin is low.
          change({ role, inverted: isInput(role) || role === 'switched_lamp', pull: 'up' });
        }}>{roles.map(role => <option key={role} value={role}>{ROLES[role][0]}</option>)}</select>
      </Field>
      <p class="soft">{ROLES[form.role][1]}</p>
      <Field label={t`Pin`}>
        <select value={form.number} onChange={e => place(Number(e.currentTarget.value))}>
          {places.map(({ number, on_board }) => <option key={number} value={number}>
            GPIO {number}{on_board === 'button' ? ` (${t`the BOOT button of the board`})` : on_board && ` (${t`a small light of the board`})`}
          </option>)}
        </select>
      </Field>
      <Field label={t`Name`}><input value={form.name} maxLength={24} autocomplete="off" onInput={e => change({ name: e.currentTarget.value })} /></Field>
      <div>
        {form.role === 'strip' ? <>
          <Row label={t`Number of lights`} control>
            <input type="number" min={1} max={64} value={form.lights} onInput={e => change({ lights: Number(e.currentTarget.value) })} />
          </Row>
          <Row label={t`Color`} control><input type="color" value={hex(form.color)} onInput={e => change({ color: parts(e.currentTarget.value) })} /></Row>
        </> : <Toggle label={isInput(form.role) ? t`Connected to the ground (GND)` : t`On when the pin is low, as with many relays`}
          value={form.inverted} set={inverted => change({ inverted, pull: inverted ? 'up' : 'down' })} />}
      </div>
      <div class="actions">
        {pin.name && <Button kind="danger" act={() => save(others)}>{t`Remove`}</Button>}
        <Button kind="main" type="submit" act={finish}>{t`Save`}</Button>
      </div>
    </form>
  </Dialog>;
}

export function PinLine({ pins, state }: { pins: Pin[]; state: State }) {
  const [edited, setEdited] = useState<Pin | null>(null);
  const free = state.free_pins.filter(place => !pins.some(pin => pin.number === place.number));
  const outputs = free.some(place => !place.input_only);
  const roles = (Object.keys(ROLES) as PinRole[]).filter(role => free.length && (outputs || isInput(role)));
  const add = (role: PinRole) => {
    // The pins that can do everything are left to those who need them.
    const place = free.find(place => place.input_only === isInput(role)) ?? free[0]!;
    setEdited({ number: place.number, name: '', role, inverted: isInput(role) || role === 'switched_lamp', pull: 'up', lights: 1, color: [255, 255, 255] });
  };
  const broken = state.pins.some(pin => pin.failure);
  return <Line id="pins" name={t`Connections`} warns={broken} value={broken ? t`one does not work` : pins.map(pin => pin.name).join(', ') || t`none`}
    help={t`Connect a lamp, a button, a relay or a contact to a free pin of the board.`}>
    {pins.length > 0 && <ul class="list">{pins.map(pin => {
      const now = state.pins.find(other => other.name === pin.name);
      const level = now?.level ?? 0, failure = now?.failure;
      return <li key={pin.name}>
        <div class="row">
          <span class="grow"><strong>{pin.name}</strong><small>{ROLES[pin.role][0]}, GPIO {pin.number}</small></span>
          {!failure && pin.role === 'switch' && <input type="checkbox" class="switch" aria-label={pin.name} checked={level > 0}
            onChange={e => { void put(`pin/${pin.name}`, { level: e.currentTarget.checked ? 100 : 0 }).catch(() => {}); }} />}
          {!failure && pin.role === 'input' && <strong class={level ? 'good' : 'soft'}>{level ? t`On` : t`Off`}</strong>}
          <Button act={() => setEdited(pin)} aria-label={t`Change ${pin.name}`}>{t`Change`}</Button>
        </div>
        {failure ? <p class="message">{t`Does not work: ${failure}`}</p>
          : pin.role === 'dimmer' && <Dimmer name={pin.name} level={level} />}
      </li>;
    })}</ul>}
    {roles.length > 0 && <>
      <h3>{pins.length ? t`Add another one` : t`What do you want to connect?`}</h3>
      <div class="choices">{roles.map(role => <Button key={role} act={() => add(role)}><strong>{ROLES[role][0]}</strong><small>{ROLES[role][1]}</small></Button>)}</div>
    </>}
    <p class="soft">{free.length ? t`Free pins: ${free.map(place => place.number).join(', ')}` : t`All the free pins of the board are used.`}</p>
    {edited && <Edit pin={edited} others={pins.filter(pin => pin !== edited)} state={state} close={() => setEdited(null)} />}
  </Line>;
}
