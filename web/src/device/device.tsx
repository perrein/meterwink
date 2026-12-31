// The settings: a menu, and what it opens. On a wide screen both are side by side.

import type { ComponentChildren } from 'preact';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';
import { HEIGHT, WIDTH, call, image, post, put, type Config, type State } from '../base/api';
import { CardSection } from '../parts/archive';
import { BackupSection, NameSection } from './care';
import { Counter, IN_SETUP, PROBLEMS, Problem, Unread } from '../parts/counter';
import { atWork, average } from '../base/energy';
import { CODE, LANGUAGE, LANGUAGES, duration, inside, number, t } from '../base/i18n';
import { LanguageSection } from '../parts/language';
import { DemoPane } from './demo';
import { SaveBar, saveSettings, useForm } from '../parts/form';
import { Log } from './log';
import { NightRow, Options, UNREADABLE, limitOf } from './options';
import { COLOURS, drawTurned, outline, wholes } from '../base/photos';
import { PinSection } from './pins';
import { PowerSection, inWatts, isHot, temperatureOf } from './power';
import { InfluxSection, LINKS, MqttSection, WebhookSection } from './services';
import { config, loadReference, part, photo, readNow, refresh, shown, state, step, wide } from '../base/store';
import { Brand, Button, Dialog, Field, Head, Icon, Loading, More, Range, Row, Toggle, TopBar, tell } from '../parts/ui';
import { UpdateSection } from './update';
import { WifiPane, loadWifi } from './wifi';
import { strength } from '../parts/reach';
import { hasPlaces, save, type Work } from '../setup/work';

interface PaneProps { device: State; settings: Config }
interface Item {
  name: string;
  /** What the menu says of it. */
  about: (all: PaneProps) => string;
  /** Whether someone should look at it. */
  warns?: (all: PaneProps) => boolean;
  intro?: (all: PaneProps) => string;
  Content: (all: PaneProps) => ComponentChildren;
}

// --- What it reads ---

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
const unseen = ({ last }: State) => last.find(({ status }) => IN_SETUP.includes(status));

const count = ({ values }: Config) => {
  const of = (what: 'digits' | 'needles') => values.reduce((sum, value) => sum + value[what].length, 0);
  const digits = of('digits'), needles = of('needles');
  const names = [digits && (digits > 1 ? t`${digits} digits` : t`1 digit`), needles && (needles > 1 ? t`${needles} needles` : t`1 needle`)];
  return names.filter(Boolean).join(', ') || t`to do`;
};

function PhotoPane({ device, settings }: PaneProps) {
  const ready = hasPlaces(settings), alone = settings.values.length === 1 ? settings.values[0]! : null, limit = alone && limitOf(alone);
  const models = [settings.digit_model, settings.second_digit_model, settings.third_digit_model].filter(Boolean).length;
  return <>
    <div class="reference">
      {device.reference != null && <Reference mark={device.reference} settings={settings} />}
      <div class="stack tight">
        <a class="button main" href={ready ? '#setup' : '#setup/first'}>{ready ? t`Change the frames` : t`Start the setup`}</a>
        {ready && <a class="button" href="#setup/photo">{t`Take the photo again`}</a>}
        {ready && <p class="soft">{models > 1 ? t`${models} models vote on each digit. If they do not agree, the device takes another photo.` : t`If a digit is not sure, the device takes another photo.`}</p>}
        {ready && <a href="#device/reading/models">{t`Choose the models`}</a>}
      </div>
    </div>
    {ready && alone && <div>
      <Row label={t`What is accepted`} text={<>
        {t`If a digit cannot be read: ${UNREADABLE[alone.meter.unreadable][0]}.`}{' '}
        {!alone.meter.use_previous ? t`The value is not compared with the one before.` : <>
          {alone.meter.allow_decrease ? t`The value may decrease.` : t`A value that decreases is refused.`}{' '}
          {limit && (limit.hourly ? t`At most ${number(limit.most, 3)} ${alone.unit} per hour.` : t`At most ${number(limit.most, 3)} ${alone.unit} per reading.`)}
        </>}
      </>}>
        <a class="button" href="#device/reading">{t`Change`}</a>
      </Row>
    </div>}
  </>;
}

function ReadingPane({ settings }: PaneProps) {
  const fresh = (current = 0): Work => ({ draft: structuredClone(config.peek() ?? settings), reference: null, current, automatic: false });
  const [work, setWork] = useState(fresh);
  const [, change] = useState({});
  const undo = () => setWork(({ current }) => fresh(current));
  const store = async () => { await save(work); undo(); await refresh(); tell(t`Settings saved`); };
  const value = work.draft.values[work.current]!, last = state.value?.last.find(last => last.id === value.id);
  /** That of the last reading. */
  const used = shown.value!.values.find(({ id }) => id === value.id) ?? value;
  return <section class="beside">
    <div>
      <Options work={work} change={() => change({})}>
        <h3>{t`History`}</h3>
        <NightRow night={work.draft.night} set={night => { work.draft.night = night; change({}); }} />
      </Options>
      <SaveBar changed={JSON.stringify(work.draft) !== JSON.stringify(settings)} save={store} undo={undo} />
    </div>
    {hasPlaces(settings) && <div class="aside">
      <h2>{t`What it gives`}</h2>
      {last?.raw ? <><Counter value={last.raw} config={used} photo={photo.value} last={last} /><Unread config={used} last={last} /><Problem last={last} quiet /></>
        : <p>{t`First reading to come`}</p>}
      <div><Button disabled={step.value !== null} act={async () => { await store(); await readNow(); }}>{t`Save and read again`}</Button></div>
    </div>}
  </section>;
}

const PACES: [minutes: number, large: string, small: string][] =
  [[1, '1', t`minute`], [5, '5', t`minutes`], [15, '15', t`minutes`], [60, '1', t`hour`], [0, t`Read`, t`on demand`]];
const every = (minutes: number) =>
  !minutes ? t`on demand` : minutes === 1 ? t`every minute` : minutes === 60 ? t`every hour` : t`every ${minutes} min`;

/** So that a pace is not chosen blindly. */
function Paces({ device, settings }: PaneProps) {
  const all = [...new Set([...PACES.map(([minutes]) => minutes), settings.interval])].filter(Boolean).sort((a, b) => a - b);
  return <div class="aside">
    <h2>{t`What it changes`}</h2>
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

function PacePane({ device, settings }: PaneProps) {
  const { interval } = settings;
  // Only what the buttons do not offer.
  const [other, setOther] = useState(PACES.some(([minutes]) => minutes === interval) ? '' : String(interval));
  const wanted = Math.round(Number(other));
  return <section class="beside"><div>
    <div class="paces" role="group" aria-label={t`Time between two readings`}>{PACES.map(([minutes, large, small]) =>
      <Button key={minutes} aria-pressed={minutes === interval} act={async () => { await saveSettings({ interval: minutes }); setOther(''); }}><strong>{large}</strong><span>{small}</span></Button>)}
    </div>
    <p class="soft">{t`Every 5 minutes suits nearly all meters.`}</p>
    <form class="inline" onSubmit={e => e.preventDefault()}>
      <Field label={t`Another pace, in minutes`}><input type="number" min={1} max={1440} value={other} placeholder={t`such as 30`} onInput={e => setOther(e.currentTarget.value)} /></Field>
      <Button type="submit" disabled={!(wanted >= 1 && wanted <= 1440) || wanted === interval} act={() => saveSettings({ interval: wanted })}>{t`Save`}</Button>
    </form>
  </div><Paces device={device} settings={settings} /></section>;
}

const lampOf = ({ pins }: Config) => pins.find(pin => ['lamp', 'switched_lamp', 'strip'].includes(pin.role));
/** How many times a mechanical relay switches before it wears out. */
const SWITCHES = 100000;

/** A photo with these settings, without storing them. */
function Preview({ camera, testing }: { camera: Config['camera']; testing: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [picture, setPicture] = useState<ImageBitmap | null>(null);
  useLayoutEffect(() => { if (picture) drawTurned(canvas.current!.getContext('2d')!, picture, shown.peek()!.rotation); }, [picture]);
  return <div class="aside">
    <h2>{t`See the effect`}</h2>
    {picture && <canvas ref={canvas} class="photo" width={WIDTH} height={HEIGHT} role="img" aria-label={t`What the camera sees now`} />}
    <p class="soft">{testing ? t`A test photo replaces the camera: the lamp changes nothing to it.` : t`Takes a photo with this brightness, before you save it. The digits must be clear, without a reflection.`}</p>
    <div><Button act={async () => { setPicture(state.peek()?.demo ? await loadReference() : await image('POST', 'photo', camera)); }}>{t`Take a photo`}</Button></div>
  </div>;
}

function LampPane({ device, settings }: PaneProps) {
  const { form: camera, change, changed, undo } = useForm(settings.camera), pin = lampOf(settings);
  const own = device.device.lamp, relay = own && pin?.role === 'switched_lamp', lasts = settings.interval * 60 * SWITCHES;
  return <section class="beside">
    <div>
    {(own || pin) && <>
    <Range label={relay ? t`Lamp of the board` : t`Brightness`} value={camera.lamp} min={0} max={100} step={5} set={lamp => change({ lamp })} format={v => v ? `${v} %` : t`off`} />
    <Range label={t`Lit before the photo`} value={camera.warm_up / 10} min={1.5} max={10} step={.5} set={seconds => change({ warm_up: Math.round(seconds * 10) })} format={v => t`${number(v, 1)} s`} />
    {camera.warm_up > 15 && <p class="soft">{t`For a lamp that takes time to reach its full brightness. Each reading is longer.`}</p>}
    </>}
    <div>
      {pin && own && <Toggle label={t`Use the lamp of the board too`} value={camera.board_lamp} set={board_lamp => change({ board_lamp })} />}
      <Row label={pin ? pin.name : t`Another lamp, or one on a relay`} text={pin ? `GPIO ${pin.number}` : t`on a free pin of the board`}>
        <a class="button" href="#device/pins">{pin ? t`Change` : t`Add`}</a>
      </Row>
    </div>
    {pin?.role === 'switched_lamp' && lasts > 0 && lasts < 2 * 365 * 86400 && <p class="soft">{t`At this pace, a mechanical relay wears out in about ${duration(lasts)}. An electronic one does not.`}</p>}
    <SaveBar changed={changed} undo={undo} save={() => saveSettings({ camera })} />
    </div>
    {(own || pin) && <Preview camera={camera} testing={device.test_photo || device.demo} />}
  </section>;
}

// --- The board ---

/** Why it stopped, for those that have a remedy. The others are for experts. */
const REASONS: Record<string, string> = {
  Brownout: t`Its power supply was too weak. Use one of 5 V and 2 A, with a short cable.`,
  'the main thread was stuck': t`It did not answer any more for 5 minutes.`,
};

/** The log, only asked for once it is opened. */
function Opened() {
  const [opened, setOpened] = useState(false);
  return <More title={t`Log`} open={setOpened}>{opened && <Log />}</More>;
}

/** The pins of the camera, of the lamp and of the card are not the same on all boards. */
function ChooseBoard({ device: { boards, device }, close }: { device: State; close: () => void }) {
  const now = device.board_chosen ? device.board : '', [name, setName] = useState(now);
  return <Dialog close={close}>
    <h2>{t`Which board is it?`}</h2>
    <form class="stack" onSubmit={e => e.preventDefault()}>
      <p>{t`The device finds it by itself with its camera. Only choose one if the camera or the lamp does not work.`}</p>
      <Field label={t`Board`}>
        <select value={name} onChange={e => setName(e.currentTarget.value)}>
          <option value="">{t`The one it finds`}</option>
          {boards.map(board => <option key={board}>{board}</option>)}
        </select>
      </Field>
      <p class="soft">{t`The device restarts. What you connected to its pins must suit this board.`}</p>
      <div class="actions">
        <Button act={close}>{t`Cancel`}</Button>
        <Button kind="main" type="submit" disabled={device.board_chosen && name === now} act={async () => { await put('board', name || null); close(); tell(t`The device is restarting.`); }}>{t`Save and restart`}</Button>
      </div>
    </form>
  </Dialog>;
}

function BoardPane({ device: all }: PaneProps) {
  const [asking, setAsking] = useState(false), [changing, setChanging] = useState(false);
  const { device } = all;
  return <section class={wide.value ? 'beside' : undefined}>
    <div class="stack">
    {!device.camera && <div class="message">
      <h2>{t`The camera does not answer`}</h2>
      <p>{t`Unplug the device, and push the ribbon of the camera all the way in. If the board is not the one shown here, choose it.`}</p>
    </div>}
    {device.crash && <div class="message">
      <h2>{t`The device stopped by itself, then restarted.`}</h2>
      <p>{REASONS[device.crash.reason] ?? device.crash.reason}</p>
      <div class="actions">
        {device.crash.report && <a class="button strong" href="/api/crash" download="crash.elf">{t`Technical report`}</a>}
        <Button act={async () => { await call('DELETE', 'crash'); await refresh(); }}>{t`Seen`}</Button>
      </div>
    </div>}
    <div>
      <Row label={t`Board`} text={device.board_chosen ? t`${device.board}, chosen by you` : device.board}><Button act={() => setChanging(true)} aria-label={t`Change the board`}>{t`Change`}</Button></Row>
      <Row label={t`Camera`}>{device.camera ?? t`not found`}</Row>
      <Row label={t`Version`}>{all.version}</Row>
      <Row label={t`Licences`}><a href="/licences.txt" target="_blank">{t`See the list`}</a></Row>
      <Row label={t`On for`}>{duration(device.uptime)}</Row>
      {temperatureOf(all) && <Row label={t`Temperature`}>{temperatureOf(all)}</Row>}
      <Row label={t`Free memory`}>{t`${Math.round(device.free_memory / 1024)} KB`}</Row>
      <Row label={t`Time`}>{all.time ? new Date(all.time * 1000).toLocaleString(LANGUAGE) : t`not set yet`}</Row>
    </div>
    {!wide.value && <Opened />}
    <div class="actions">
      <a class="button" href="#monitor">{t`See its activity`}</a>
      <Button kind="danger" act={() => setAsking(true)}>{t`Restart`}</Button>
    </div>
    </div>
    {wide.value && <div class="aside"><h2>{t`Log`}</h2><Log /></div>}
    {changing && <ChooseBoard device={all} close={() => setChanging(false)} />}
    {asking && <Dialog close={() => setAsking(false)}>
      <h2>{t`Restart the device?`}</h2>
      <p class="soft">{t`The settings and the value are kept.`}</p>
      <div class="actions">
        <Button act={() => setAsking(false)}>{t`Cancel`}</Button>
        <Button kind="danger" act={async () => { await post('restart'); setAsking(false); tell(t`The device is restarting.`); }}>{t`Restart`}</Button>
      </div>
    </Dialog>}
  </section>;
}

const NOWHERE = t`Without a network, nothing can be sent.`;

const MENU: [string, Record<string, Item>][] = [
  [t`What it reads`, {
    photo: {
      name: t`Photo and frames`,
      about: ({ device, settings }) => { const wrong = hasPlaces(settings) && unseen(device); return wrong ? inside(PROBLEMS[wrong.status]![0]) : count(settings); },
      warns: ({ device, settings }) => !hasPlaces(settings) || !!unseen(device),
      intro: ({ settings }) => !hasPlaces(settings) ? t`Show it your meter in three steps.`
        : settings.markers.length ? t`${count(settings)}, found again with ${settings.markers.length} markers if the device moves a little.` : t`${count(settings)}. Without markers, the device must not move at all.`,
      Content: PhotoPane,
    },
    reading: {
      name: t`Meter and values`, about: ({ settings: { values } }) => values.length > 1 ? t`${values.length} values` : t`in ${values[0]!.unit}`,
      intro: () => t`What the meter counts, and how its digits are read.`,
      Content: ReadingPane,
    },
    pace: {
      name: t`Pace`, about: ({ settings }) => every(settings.interval),
      intro: ({ settings: { interval } }) => interval ? t`One reading ${every(interval)}: ${Math.round(1440 / interval)} per day.` : t`The device only reads when you ask for it.`,
      Content: PacePane,
    },
    lamp: {
      name: t`Lamp`, about: ({ device: { device }, settings }) => !device.lamp && !lampOf(settings) ? t`none` : lampOf(settings)?.role === 'switched_lamp' ? t`on a relay` : settings.camera.lamp ? `${settings.camera.lamp} %` : t`off`,
      intro: ({ device: { device }, settings }) => device.lamp || lampOf(settings) ? t`It is on during each photo.` : t`This board has no lamp. In a dark place, connect one to a free pin.`,
      Content: LampPane,
    },
  }],
  [t`Where the values go`, {
    wifi: {
      name: t`Wi-Fi`,
      about: ({ device: { device } }) => device.wifi.refused ? t`password refused` : device.network ? `${device.network.name}, ${strength(device.network.signal)}` : t`without a router`,
      warns: ({ device: { device } }) => !!device.wifi.refused || (!!device.network && !device.wifi.chosen),
      intro: ({ device: { device } }) => device.wifi.alone ? t`The device only keeps its own network.`
        : t`The device tries these networks in their order. When one is missing or refuses the password, it goes on to the next one, and comes back as soon as it can.`,
      Content: ({ device }) => <WifiPane device={device.device} />,
    },
    mqtt: {
      name: t`Home Assistant`, about: ({ device }) => inside(LINKS[device.mqtt][0]), warns: ({ device }) => device.mqtt === 'refused' || device.mqtt === 'unreachable',
      intro: ({ device }) => device.device.network ? t`Each value is sent through MQTT.` : NOWHERE,
      Content: ({ device, settings }) => <MqttSection settings={settings.mqtt} link={device.mqtt} />,
    },
    others: {
      name: t`InfluxDB and webhook`, about: ({ device }) => device.influx.state === 'off' && device.webhook.state === 'off' ? t`not used` : t`used`,
      warns: ({ device }) => device.influx.state === 'failed' || device.webhook.state === 'failed',
      intro: ({ device }) => device.device.network ? t`Sends each reading to your database, or to your own server.` : NOWHERE,
      Content: ({ device, settings }) => <>
        <InfluxSection settings={settings.influx} link={device.influx} />
        <WebhookSection settings={settings.webhook} link={device.webhook} />
      </>,
    },
    card: {
      name: t`Memory card`, about: ({ device: { card } }) => !card ? t`absent` : card.ready ? t`${number(card.free / 2 ** 30, 1)} GB free` : t`to format`,
      warns: ({ device }) => device.archive.state === 'failed' || device.card?.ready === false,
      Content: ({ device, settings }) => <CardSection settings={settings.archive} state={device} />,
    },
  }],
  [t`The board`, {
    pins: {
      name: t`Connections`, about: ({ settings: { pins } }) => pins.length ? String(pins.length) : t`none`, warns: ({ device }) => device.pins.some(pin => pin.failure),
      intro: () => t`Connect a lamp, a button, a relay or a contact to a free pin of the board.`,
      Content: ({ device, settings }) => <PinSection pins={settings.pins} state={device} />,
    },
    power: {
      name: t`Speed and energy`, about: ({ device, settings }) => `${device.device.speed}\u00a0MHz, ${inWatts(average(device, settings).total)}`, warns: ({ device, settings }) => isHot(device) || device.device.speed < settings.power.speed,
      intro: () => t`A fast chip reads sooner, a slow one stays cooler.`,
      Content: ({ settings }) => <PowerSection settings={settings.power} />,
    },
    name: {
      name: t`Name and password`, about: ({ settings: { access } }) => access.enabled ? t`protected` : t`not protected`, warns: ({ settings }) => !settings.access.enabled,
      intro: ({ settings }) => settings.access.enabled ? t`These pages ask for a password.` : t`Everyone on your network can open these pages.`,
      Content: ({ settings }) => <NameSection settings={settings} />,
    },
    language: {
      name: t`Language`, about: ({ settings: { language } }) => language ? LANGUAGES[CODE] : t`automatic`,
      intro: () => t`Of these pages, for everyone who opens them.`,
      Content: ({ settings }) => <LanguageSection settings={settings} />,
    },
    update: {
      name: t`Update`, about: ({ device }) => device.update.found ? t`${device.update.found} available` : t`version ${device.version}`,
      warns: ({ device }) => !!device.update.found,
      intro: ({ device }) => t`Version ${device.version} is installed. The settings and the value are kept.`,
      Content: ({ device, settings }) => <UpdateSection state={device} settings={settings} />,
    },
    backup: {
      name: t`Backup and reset`, about: () => '',
      intro: () => t`The settings, the value, the history and the reference photo in one file. Passwords are left out.`,
      Content: ({ device, settings }) => <BackupSection state={device} name={settings.name} />,
    },
    demo: {
      name: t`Demonstration`, about: ({ device }) => device.demo ? t`running` : inside(t`Off`), warns: ({ device }) => device.demo,
      intro: () => t`Shows the pages as they are after a month of readings.`,
      Content: DemoPane,
    },
    board: {
      name: t`State of the board`, about: ({ device: { device } }) => !device.camera ? t`no camera` : device.crash ? t`it stopped` : t`on for ${duration(device.uptime)}`, warns: ({ device: { device } }) => !device.camera || !!device.crash,
      Content: BoardPane,
    },
  }],
];
const ITEMS: Record<string, Item> = Object.assign({}, ...MENU.map(([, items]) => items));

function Menu({ all, on }: { all: PaneProps; on: string | null }) {
  return <nav class="menu" aria-label={t`Settings`}>
    {MENU.map(([title, items], i) => <div key={title}>
      <h2>{title}</h2>
      {Object.entries(items).map(([id, { name, about, warns }]) => <a key={id} href={`#device/${id}`} aria-current={id === on ? 'page' : undefined}>
        <strong>{name}</strong><span class={warns?.(all) ? 'tag' : undefined}>{about(all)}</span><Icon name="next" />
      </a>)}
      {i === MENU.length - 1 && <a href="#monitor"><strong>{t`Activity`}</strong><span>{t`to see live`}</span><Icon name="next" /></a>}
    </div>)}
  </nav>;
}

export function DevicePage() {
  // The only settings that are asked for apart: in advance, so that their page is complete at once.
  useEffect(() => { if (part.peek() !== 'wifi') void loadWifi().catch(() => {}); }, []);
  const device = state.value, settings = config.value;
  if (!device || !settings) return <Loading />;
  const on = part.value in ITEMS ? part.value : wide.value ? 'photo' : null;
  // The photo and its frames are those of the demonstration. All other settings are the real ones.
  const all = { device, settings: on === 'photo' ? shown.value! : settings };
  const item = on === null ? null : ITEMS[on]!, intro = item?.intro?.(all);
  // Having no password, or a demonstration, is a choice, and a new version is no problem.
  const wrong = Object.entries(ITEMS).filter(([id, item]) => !['name', 'demo', 'update'].includes(id) && item.warns?.(all));
  return <div class="split">
    {(wide.value || !item) && <div class="menu-side">
      {!wide.value && <header class="head"><div>
        <h1>{t`Device`}</h1>
        <p class="soft">{wrong.length ? t`To check: ${wrong.map(([, item]) => item.name).join(', ')}` : t`Everything works, on for ${duration(device.device.uptime)}`}</p>
      </div><Brand /></header>}
      <Menu all={{ device, settings: shown.value! }} on={on} />
    </div>}
    {item && <div class="setting" key={on}>
      {wide.value ? <Head title={item.name} text={intro} /> : <>
        <TopBar back="#device" label={t`Back to the settings`} title={item.name} />
        {intro && <p class="soft">{intro}</p>}
      </>}
      <item.Content {...all} />
    </div>}
  </div>;
}
