// How busy the device is: its cores, its memory, its tasks, and the steps of the last reading.

import { signal } from '@preact/signals';
import { useEffect, useState } from 'preact/hooks';
import type { Memory, Monitor, Space, State } from '../base/api';
import { present } from '../base/energy';
import { LANGUAGE, duration, number, t } from '../base/i18n';
import { config, readNow, remaining, step } from '../base/store';
import type { PartProps } from '../parts/lines';
import { strength } from '../parts/reach';
import { Button, Segments, Wait, download } from '../parts/ui';
import { LastLines } from './log';
import { APART, add, follow, lasted, latest, runs, samples, table, type Load, type Sample } from './measures';
import { inWatts } from './power';

/** What each task does. The others are of the system. */
const ROLES: Record<string, string> = {
  main: t`Readings and settings`, helper: t`Helps to read`, httpd: t`Web pages`, live: t`Live events and this page`,
  inputs: t`Buttons and status light`, sending: t`InfluxDB and webhook`, mqtt_task: t`Home Assistant`, wifi: t`Wi-Fi`,
  tiT: t`Network (TCP/IP)`, mdns: t`Name on the network`, cam_task: t`Camera`, sys_evt: t`System events`, esp_timer: t`Timers`,
  'Tmr Svc': t`Timers`, ipc0: t`Between the cores`, ipc1: t`Between the cores`, ping: t`Checks the router`,
};
/** Those that people know. The others are of the system. */
const MAIN = ['main', 'helper', 'wifi', 'httpd', 'mqtt_task', 'cam_task'];
/** What it is called, and how it works. */
const STEPS: Record<string, [name: string, how: string]> = {
  photo: [t`Photo`, t`capture`], prepare: [t`Load the models`, t`.tflite files`], decode: [t`Open the photo`, t`JPEG decoding`], align: [t`Find the meter`, t`markers`],
  digits: [t`Digits`, t`inference`], needles: [t`Needles`, t`inference`], send: [t`Save and send`, t`storage and network`],
};
const STATES: Record<string, string> = { running: t`working`, ready: t`ready`, waiting: t`waiting` };
const EVERY = 1000;
/** Below this, a task may run out of stack, in bytes. */
const LITTLE_STACK = 500;
/** Below this part of it, the fast memory may run out. */
const LITTLE_MEMORY = .06;
/** How many points a curve has at most. */
const POINTS = 150;

const paused = signal(false);
/** In seconds. */
const span = signal<'60' | '300' | '900'>('60');
/** At the top of the curves of the cores, in percent. */
const scale = signal<'100' | '10'>('100');

/** Small ones with one decimal: a device at rest is nearly always under 1 %. */
function percent(part: number) {
  const value = part * 100, digits = value >= .05 && value < 9.95 ? 1 : 0;
  return value.toLocaleString(LANGUAGE, { minimumFractionDigits: digits, maximumFractionDigits: digits });
}
const percents = (part: number) => `${percent(part)}\u00a0%`;
const size = (bytes: number) => bytes >= 2 ** 20 ? t`${number(bytes / 2 ** 20, 1)} MB` : t`${number(bytes / 1024, bytes < 10240 ? 1 : 0)} KB`;
const milliseconds = (time: number) => time < 10 ? '<\u00a010\u00a0ms' : `${number(time, 0)}\u00a0ms`;
const usedOf = ({ free, size }: { free: number; size: number }) => 1 - free / size;

/** A curve on 1000 by 100. Where there are more measures than points, each point is the highest: no peak is lost. */
function curve(found: Sample[], get: (sample: Sample) => number, top: number, start: number, long: number) {
  const pieces: [x: number, y: number][][] = [], wide = long / POINTS;
  let before = -Infinity, group = -1, high = 0;
  for (const sample of found) {
    const { at } = sample, apart = at - before > APART, value = get(sample), now = long > 60 ? Math.floor(at / wide) : at;
    if (apart) pieces.push([]);
    const piece = pieces.at(-1)!, x = (at - start) / long * 1000;
    if (!apart && now === group) { high = Math.max(high, value); piece.pop(); } else high = value;
    piece.push([x, 100 - Math.min(1, high / top) * 100]);
    before = at; group = now;
  }
  const write = (piece: [number, number][]) => piece.map(([x, y], i) => `${i ? 'L' : 'M'}${x.toFixed(1)} ${y.toFixed(1)}`).join('');
  return { line: pieces.map(write).join(''), area: pieces.map(piece => `${write(piece)}L${piece.at(-1)![0].toFixed(1)} 100L${piece[0]![0].toFixed(1)} 100Z`).join('') };
}

/** The device itself, for those who know what these figures mean too. */
function Facts({ all }: { all: State }) {
  const { device, version, update } = all, cores = samples.value.at(-1)?.cores, temperature = latest.value?.monitor.temperature ?? device.temperature;
  const facts: [name: string, value: string, note?: string][] = [[t`Chip`, device.chip.toUpperCase().replace(/^ESP32(?=.)/, 'ESP32-'), `${device.speed} MHz`]];
  if (temperature !== null) facts.push([t`Temperature`, `${number(temperature, 0)}\u00a0°C`, t`inside the chip`]);
  if (cores && config.value) facts.push([t`Consumption`, inWatts(present(all, config.value, cores.reduce((sum, core) => sum + core, 0) / cores.length).total), t`estimated`]);
  if (device.network) facts.push([t`Wi-Fi`, `${number(device.network.signal, 0)}\u00a0dBm`, strength(device.network.signal)]);
  facts.push([t`Switched on for`, duration(device.uptime), all.time ? t`since ${new Date((all.time - device.uptime) * 1000).toLocaleString(LANGUAGE, { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' })}` : undefined]);
  facts.push([t`Version`, version, update.found ? t`${update.found} available` : update.looked !== null ? t`up to date` : undefined]);
  return <dl class="figures">{facts.map(([name, value, note]) => <div key={name}><dt>{name}</dt><dd>{value}{note && <small>{note}</small>}</dd></div>)}</dl>;
}

interface LaneProps { name: string; code: string; get: (sample: Sample) => number; here: Sample; foot: string; found: Sample[]; start: number; long: number; top?: number; mark?: number; low?: boolean }
function Lane({ name, code, get, here, foot, found, start, long, top = 1, mark, low }: LaneProps) {
  const { line, area } = curve(found, get, top, start, long), now = percent(get(here));
  return <div class="lane">
    <div class="graph">
      <span>{top * 100}{'\u00a0'}%</span><span>{top * 50}{'\u00a0'}%</span>
      <svg viewBox="0 0 1000 100" preserveAspectRatio="none" role="img" aria-label={`${name}, ${now} %`}>
        <path class="grid" d="M0 0H1000M0 50H1000M0 100H1000" /><path class="area" d={area} /><path class="curve" d={line} />
      </svg>
      {mark !== undefined && <i style={{ top: `${100 - mark * 100}%` }}><em>{t`highest since the start`}</em></i>}
    </div>
    <div class="reads"><h3>{name}<small>{code}</small></h3><p class={low ? 'low' : undefined}><b>{now}</b>{'\u00a0'}%</p><p>{foot}</p></div>
  </div>;
}

/** How long ago, to the second. */
const ago = (seconds: number) => seconds < 1 ? t`now` : t`${seconds < 60 ? `${Math.round(seconds)} s` : `${Math.floor(seconds / 60)} min ${String(Math.floor(seconds % 60)).padStart(2, '0')} s`} ago`;

/** The cores and the fast memory on the same time. `at`: where someone points, as a part of the time shown. */
function Scope({ monitor, tasks, at, point }: { monitor: Monitor; tasks: Load[]; at: number | null; point: (at: number | null) => void }) {
  const all = samples.value, long = Number(span.value), end = all.at(-1)!.at, start = end - long;
  const found = all.filter(one => one.at >= start - 1), here = sampleAt(at), top = Number(scale.value) / 100;
  const mean = (get: (sample: Sample) => number) => found.reduce((sum, one) => sum + get(one), 0) / found.length;
  const peak = (get: (sample: Sample) => number) => Math.max(...found.map(get));
  const busiest = tasks.map(({ id, name }) => [ROLES[name] ?? name, here.loads.get(id) ?? 0] as const).sort((a, b) => b[1] - a[1]).slice(0, 2).filter(([, load]) => load >= .001);
  const { internal } = monitor, times = { 60: [60, 45, 30, 15], 300: [300, 225, 150, 75], 900: [900, 675, 450, 225] }[span.value];
  const shown = { found, start, long, here }, position = at === null ? 1 : Math.min(1, Math.max(0, (here.at - start) / long));
  const move = (e: PointerEvent & { currentTarget: HTMLElement }) => {
    const box = e.currentTarget.getBoundingClientRect();
    point(Math.min(1, Math.max(0, (e.clientX - box.left) / box.width)));
  };
  const keys = (e: KeyboardEvent) => {
    const way = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (way) { e.preventDefault(); point(Math.min(1, Math.max(0, position + way * Math.max(1, long / POINTS) / long))); } else if (e.key === 'Escape') point(null);
  };
  const title = at !== null ? ago(end - here.at) : long === 60 ? t`The last minute` : t`The last ${long / 60} minutes`;
  return <section class="stage scope">
    <header>
      <div><h2>{title[0]!.toUpperCase() + title.slice(1)}</h2><p>{busiest.map(([name, load]) => `${name} ${percents(load)}`).join(', ')}</p></div>
      <div class="picks">
        <Segments label={t`Scale of the cores`} names={{ 100: '0–100\u00a0%', 10: '0–10\u00a0%' }} value={scale.value} set={value => { scale.value = value; }} />
        <Segments label={t`Time shown`} names={{ 60: '1\u00a0min', 300: '5\u00a0min', 900: '15\u00a0min' }} value={span.value} set={value => { span.value = value; }} />
      </div>
    </header>
    <div class="lanes">
      {here.cores.map((_, core) => {
        const get = (sample: Sample) => sample.cores[core]!;
        return <Lane key={core} {...shown} name={t`Core ${core + 1}`} code={`CPU${core}`} get={get} top={top} foot={t`mean ${percents(mean(get))}, peak ${percents(peak(get))}`} />;
      })}
      <Lane {...shown} name={t`Fast memory`} code="SRAM" get={usedOf} mark={usedOf({ free: internal.lowest, size: internal.size })} low={isLow()} foot={t`${size(here.free)} free of ${size(here.size)}`} />
      <div class="pointer" role="slider" tabIndex={0} aria-label={t`Go through the curves`} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(position * 100)} aria-valuetext={title}
        onPointerMove={move} onPointerDown={move} onPointerLeave={() => point(null)} onKeyDown={keys} onBlur={() => point(null)}>
        {runs.value.map(({ from, to }) => {
          const left = Math.max(0, (from - start) / long), right = Math.min(1, ((to ?? end) - start) / long);
          // On a long time, a reading is thin, but never gone.
          return right > 0 && right > left && <i key={from} style={{ left: `${100 * left}%`, width: `${Math.max(.3, 100 * (right - left))}%` }}><em class={left < .2 ? 'after' : undefined}>{to === null ? t`Reading` : t`Reading, ${number(to - from, 1)} s`}</em></i>;
        })}
        {at !== null && <b style={{ left: `${100 * position}%` }} />}
      </div>
    </div>
    <div class="times" aria-hidden="true">{times.map(time => <span key={time}>{time < 90 ? `${time} s` : `${number(time / 60, 2)} min`}</span>)}<b>{t`now`}</b></div>
    {long > 60 && all[0]!.at > start + APART && <p class="soft">{t`The curves grow for as long as this page is open.`}</p>}
  </section>;
}

/** The measure that is nearest to where someone points, or the last one. */
function sampleAt(at: number | null): Sample {
  const all = samples.value, last = all.at(-1)!;
  if (at === null) return last;
  const wanted = last.at - Number(span.value) * (1 - at);
  return all.reduce((best, one) => Math.abs(one.at - wanted) < Math.abs(best.at - wanted) ? one : best, last);
}

/** A reading takes all the fast memory that is left, and gives it back: only what stays is a problem. */
const isLow = () => {
  const last = samples.value.slice(-5);
  return step.value === null && last.length === 5 && last.every(({ free, size }) => free < size * LITTLE_MEMORY);
};

type Column = 'name' | 'core' | 'priority' | 'load' | 'peak' | 'stack';
/** In which order they are at first: those with the least come first for a few. */
const RISING: Column[] = ['name', 'core', 'stack'];
const shownTasks = signal<'main' | 'all'>('main');
/** The peaks change less often than the loads: the lines stay where they are. */
const sorted = signal<{ by: Column; back: boolean }>({ by: 'peak', back: false });

function Title({ of, children, right }: { of: Column; children: string; right?: boolean }) {
  const { by, back } = sorted.value, on = by === of, up = RISING.includes(of) !== back;
  return <th scope="col" class={right ? 'end' : undefined} aria-sort={on ? up ? 'ascending' : 'descending' : 'none'}>
    <button type="button" onClick={() => { sorted.value = { by: of, back: on && !back }; }}>{children}{on && (up ? ' ↑' : ' ↓')}</button>
  </th>;
}

function Tasks({ tasks, here }: { tasks: Load[]; here: Sample }) {
  const long = Number(span.value), start = samples.value.at(-1)!.at - long, found = samples.value.filter(one => one.at >= start - 1);
  const { by, back } = sorted.value, way = RISING.includes(by) !== back ? 1 : -1;
  const rows = tasks.filter(({ name }) => shownTasks.value === 'all' || MAIN.includes(name)).map(task => {
    const get = (sample: Sample) => sample.loads.get(task.id) ?? 0, peak = Math.max(...found.map(get));
    return { ...task, role: ROLES[task.name] ?? task.name, load: get(here), peak, line: curve(found, get, Math.max(.02, peak), start, long).line };
  });
  const keys: Record<Column, (row: typeof rows[number]) => number> = { name: () => 0, core: ({ core }) => core ?? 9, priority: row => row.priority, load: row => row.load, peak: row => Math.round(row.peak * 200), stack: row => row.stack };
  rows.sort((a, b) => way * (keys[by](a) - keys[by](b)) || (by === 'name' ? way : 1) * a.role.localeCompare(b.role) || a.id - b.id);
  return <section>
    <div class="between"><h2>{t`What keeps the board busy`}</h2><Segments label={t`Tasks to show`} names={{ main: t`Main ones`, all: t`All, ${tasks.length}` }} value={shownTasks.value} set={value => { shownTasks.value = value; }} /></div>
    <table class="tasks">
      <thead><tr>
        <Title of="name">{t`Task`}</Title><Title of="core">{t`Core`}</Title><Title of="priority" right>{t`Priority`}</Title><th scope="col">{t`State`}</th>
        <Title of="load">{t`Load`}</Title><th scope="col">{t`Trend`}</th><Title of="peak" right>{t`Peak`}</Title><Title of="stack" right>{t`Free stack`}</Title>
      </tr></thead>
      <tbody>{rows.map(({ id, name, role, core, priority, state, load, peak, stack, line }) => <tr key={id}>
        <th scope="row">{role}{role !== name && <small>{name}</small>}
          <small class="brief">{core === null ? t`both cores, priority ${priority}` : t`core ${core + 1}, priority ${priority}`}<br />{t`stack ${size(stack)}, peak ${percents(peak)}`}</small></th>
        <td>{core === null ? t`both` : core + 1}</td><td class="end">{priority}</td><td>{STATES[state] ?? state}</td>
        <td class="part"><div><span class="track"><i style={{ width: `${Math.max(load * 100, load >= .0005 ? 1 : 0)}%` }} /></span><b>{percents(load)}</b></div></td>
        <td class="trend"><svg viewBox="0 0 1000 100" preserveAspectRatio="none" aria-hidden="true"><path d={line} /></svg></td>
        <td class="end">{percents(peak)}</td><td class={stack < LITTLE_STACK ? 'end low' : 'end'}>{size(stack)}</td>
      </tr>)}</tbody>
    </table>
  </section>;
}

/** One kind of memory. Only those that programs borrow from and give back to have a `memory`. */
function Kept({ name, code, space, memory }: { name: string; code: string; space: Space; memory?: Memory }) {
  const part = space.used / space.size, low = memory ? memory.free < memory.size * LITTLE_MEMORY && step.value === null : part > .95;
  return <tr class={memory ? undefined : 'plain'}>
    <th scope="row">{name}<small>{code}, {size(space.size)}</small></th>
    <td class="part"><div><span class={low ? 'track low' : 'track'}><i style={{ width: `${100 * part}%` }} />{memory && <u style={{ left: `${100 * usedOf({ free: memory.lowest, size: memory.size })}%` }} />}</span><b>{Math.round(part * 100)}{'\u00a0'}%</b></div></td>
    <td class="end" data-name={t`Free`}>{size(space.size - space.used)}</td>
    <td class="end" data-name={t`Least free`}>{memory ? size(memory.lowest) : '–'}</td>
    <td class="end" data-name={t`Largest block`}>{memory ? size(memory.largest) : '–'}</td>
    <td class="end" data-name={t`Fragmentation`}>{memory ? `${Math.round(100 * (1 - memory.largest / Math.max(1, memory.free)))}\u00a0%` : '–'}</td>
  </tr>;
}
const borrowed = (memory: Memory) => ({ memory, space: { size: memory.size, used: memory.size - memory.free } });

const Memories = ({ monitor: { internal, external, storage, firmware } }: { monitor: Monitor }) => <section>
  <h2>{t`Memory and storage`}</h2>
  <table class="memories">
    <thead><tr><th scope="col">{t`Where`}</th><th scope="col">{t`Used`}</th>{[t`Free`, t`Least free`, t`Largest block`, t`Fragmentation`].map(name => <th key={name} scope="col" class="end">{name}</th>)}</tr></thead>
    <tbody>
      <Kept name={t`Fast memory`} code="SRAM" {...borrowed(internal)} />
      {external.size > 0 && <Kept name={t`Large memory`} code="PSRAM" {...borrowed(external)} />}
      <Kept name={t`Storage`} code="LittleFS" space={storage} />
      <Kept name={t`Firmware`} code="OTA" space={firmware} />
    </tbody>
  </table>
  <p class="soft">{t`The line on a bar marks the highest since the start.`}</p>
</section>;

function Steps({ steps }: { steps: State['steps'] }) {
  const all = lasted(steps);
  if (!steps.length) return <section><h2>{t`Last reading`}</h2><p class="soft">{t`None since the device started.`}</p></section>;
  let start = 0;
  return <section>
    <h2>{t`Last reading, ${milliseconds(all)}`}</h2>
    <ul class="timeline">{steps.map(([name, time], i) => {
      const left = start, [words, how] = STEPS[name] ?? [name];
      start += time;
      // Several photos may have been needed.
      return <li key={i}>
        <span>{words}{how && <small>{how}</small>}</span>
        <span class="track"><i style={{ marginLeft: `${100 * left / all}%`, width: `${100 * time / all}%` }} /></span>
        <b>{milliseconds(time)}</b><em>{time >= 10 && `${Math.round(100 * time / all)}\u00a0%`}</em>
      </li>;
    })}</ul>
  </section>;
}

export function ActivityPart({ device }: PartProps) {
  const [failed, setFailed] = useState(false), [at, point] = useState<number | null>(null);
  const key = device.live, reads = step.value !== null;
  useEffect(() => {
    if (paused.value || !key) return;
    let before: Monitor | null = null, running = true;
    const look = async () => {
      while (running) {
        const start = Date.now();
        if (!document.hidden) {
          try {
            const answer = await fetch(`http://${location.hostname}:81/monitor?${key}`, { cache: 'no-store', signal: AbortSignal.timeout(4000) });
            const now = await answer.json() as Monitor, last = before;
            if (!running) return;
            before = now;
            setFailed(false);
            if (last) add(last, now);
          } catch { if (running) setFailed(true); before = null; }
        } else before = null;
        // A load takes two measures: the second one comes soon when there is nothing to show yet.
        await new Promise(done => setTimeout(done, samples.peek().length ? Math.max(200, EVERY - (Date.now() - start)) : 200));
      }
    };
    void look();
    return () => { running = false; };
  }, [paused.value, key]);
  const last = latest.value, measured = last !== null;
  useEffect(() => reads && !paused.value ? follow() : undefined, [reads, measured, paused.value]);

  const trouble = !key ? t`The device cannot be followed at the moment. Restart it.` : failed ? t`The device does not answer. Check that it is on and on the same network.` : null;
  return <>
    <div class="between now">
      <p class="soft"><b>{reads ? t`Reading the meter` : t`At rest`}</b>{!reads && remaining.value !== null && `, ${t`next reading in ${duration(remaining.value)}`}`}</p>
      <div class="actions">
        <Button kind="main" disabled={reads} act={readNow}>{t`Read now`}</Button>
        <Button aria-pressed={paused.value} act={() => { paused.value = !paused.value; }}>{paused.value ? t`Go on` : t`Pause`}</Button>
        <Button disabled={!measured} act={() => download('activity.csv', 'text/csv', table())}>{t`Save as CSV`}</Button>
      </div>
    </div>
    {trouble ? <p class="message">{trouble}</p> : !last && <Wait />}
    {last && isLow() && <div class="message"><h2>{t`The fast memory is nearly full`}</h2><p>{t`The device may restart by itself. Restart it now, then see here whether the curve rises again.`}</p><div class="actions"><a class="button" href="#device/board">{t`Device`}</a></div></div>}
    <Facts all={device} />
    {last && <>
      <Scope {...last} at={at} point={point} />
      <Tasks tasks={last.tasks} here={sampleAt(at)} />
      <Memories monitor={last.monitor} />
    </>}
    <div class="halves">
      <Steps steps={device.steps} />
      <section><LastLines many={6} /></section>
    </div>
  </>;
}
