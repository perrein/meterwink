// How busy the device is: its cores, its memory, its tasks, and the steps of the last reading.

import { signal } from '@preact/signals';
import { useEffect, useRef, useState } from 'preact/hooks';
import { type Memory, type Monitor, type Space, type State } from '../base/api';
import { shape } from '../parts/flow';
import { present } from '../base/energy';
import { duration, number, t } from '../base/i18n';
import { LastLines } from '../device/log';
import { inWatts } from '../device/power';
import { config, readNow, state, step, wide } from '../base/store';
import { Button, Loading, More, TopBar, Wait } from '../parts/ui';

/** What each task does. The others are of the system. */
const ROLES: Record<string, string> = {
  main: t`Readings and settings`, helper: t`Helps to read`, httpd: t`Web pages`, live: t`Live events and this page`,
  inputs: t`Buttons and status light`, sending: t`InfluxDB and webhook`, mqtt_task: t`Home Assistant`, wifi: t`Wi-Fi`,
  tiT: t`Network (TCP/IP)`, mdns: t`Name on the network`, cam_task: t`Camera`, sys_evt: t`System events`, esp_timer: t`Timers`,
  'Tmr Svc': t`Timers`, ipc0: t`Between the cores`, ipc1: t`Between the cores`,
};
const STEPS: Record<string, string> = {
  photo: t`Photo`, prepare: t`Load the models`, decode: t`Open the photo`, align: t`Find the meter`, digits: t`Digits`, needles: t`Needles`, send: t`Save and send`,
};
const EVERY = 1000;
const KEPT = 60;
/** Below this, a task may run out of stack, in bytes. */
const LITTLE_STACK = 500;

interface Load { id: number; name: string; core: number | null; priority: number; stack: number; load: number }
interface Sample { cores: number[]; free: number; tasks: Load[]; monitor: Monitor }

/** The load between two measures. The counters start again from 0 after 2^32 microseconds. */
function compare(before: Monitor, after: Monitor): Sample {
  const time = after.time - before.time;
  const old = new Map(before.tasks.map(task => [task.id, task.busy]));
  const loads = after.tasks.map(({ id, name, core, priority, stack, busy }): Load =>
    ({ id, name, core, priority, stack, load: Math.min(1, (busy - (old.get(id) ?? busy) >>> 0) / time) }));
  const idle = (core: number) => loads.find(task => task.name === `IDLE${core}`)?.load ?? 1;
  return {
    cores: Array.from({ length: after.cores }, (_, core) => Math.max(0, 1 - idle(core))),
    free: after.internal.free,
    tasks: loads.filter(task => !task.name.startsWith('IDLE')).sort((a, b) => b.load - a.load || a.name.localeCompare(b.name)),
    monitor: after,
  };
}

const percent = (part: number) => `${number(part * 100, part < .1 ? 1 : 0)} %`;
const size = (bytes: number) => bytes >= 2 ** 20 ? t`${number(bytes / 2 ** 20, 1)} MB` : t`${number(bytes / 1024, bytes < 10240 ? 1 : 0)} KB`;

/** The last minute as a stream, wide when the core was busy. Pointing at it shows the load of that time. */
function Core({ name, values }: { name: string; values: number[] }) {
  const [at, setAt] = useState<number | null>(null);
  const area = useRef<HTMLDivElement>(null);
  // Fills the width from the start, and only then moves on.
  const x = (i: number) => 1000 * i / Math.max(1, values.length - 1);
  const point = at !== null && values[at] !== undefined ? at : null, shown = values[point ?? values.length - 1];
  const move = (e: PointerEvent) => {
    const box = area.current!.getBoundingClientRect();
    const i = Math.round((e.clientX - box.left) / box.width * (values.length - 1));
    setAt(Math.min(values.length - 1, Math.max(0, i)));
  };
  return <div class="core">
    <div ref={area} class="plot" onPointerMove={move} onPointerDown={move} onPointerLeave={() => setAt(null)}>
      <svg viewBox="0 0 1000 128" preserveAspectRatio="none" aria-hidden="true">
        {values.length > 1 && <path d={shape(values.map((value, i) => [x(i), Math.max(1.5, value * 60)]), 64)} />}
      </svg>
      {point !== null && <i style={{ left: `${x(point) / 10}%` }} />}
    </div>
    <p><b>{shown === undefined ? '–' : Math.round(shown * 100)}<small>%</small></b>{point === null ? name : t`${values.length - 1 - point} s ago`}</p>
  </div>;
}

/** Above this level, its number is under the surface instead of above it. */
const FULL = .8;
/** How much of something is taken. */
const Vat = ({ name, part, text, low }: { name: string; part: number; text: string; low?: boolean }) => <div class={low ? 'vat low' : 'vat'}>
  <div><i style={{ height: `${100 * Math.min(1, part)}%` }} /><b class={part < FULL ? 'above' : undefined} style={{ bottom: `${100 * Math.min(1, part)}%` }}>{Math.round(part * 100)} %</b></div>
  <strong>{name}</strong><span>{text}</span>
</div>;

/** A reading takes all the fast memory that is left, and gives it back. */
const Used = ({ name, memory }: { name: string; memory: Memory }) =>
  <Vat name={name} part={1 - memory.free / memory.size} text={t`${size(memory.free)} free`} low={memory.free < memory.size * .06 && !state.value?.reading && !step.value} />;
const Filled = ({ name, space }: { name: string; space: Space }) =>
  <Vat name={name} part={space.used / space.size} text={t`${size(space.used)} of ${size(space.size)}`} low={space.used > space.size * .95} />;

const seconds = (time: number) => time < 10 ? '<\u00a0' + t`${number(.01, 2)} s` : t`${number(time / 1000, time < 95 ? 2 : 1)} s`;

/** The steps of the last reading, one after the other in time. */
function Steps({ steps }: { steps: State['steps'] }) {
  const all = steps.reduce((sum, [, time]) => sum + time, 0);
  if (!steps.length) return <><h2>{t`Last reading`}</h2><p class="soft">{t`None since the device started.`}</p></>;
  let start = 0;
  return <>
    <h2>{t`Last reading, ${seconds(all)}`}</h2>
    <ul class="timeline">{steps.map(([name, time], i) => {
      const left = start;
      start += time;
      // Several photos may have been needed.
      return <li key={i}>
        <span>{STEPS[name] ?? name}</span>
        <span class="track"><i style={{ marginLeft: `${100 * left / all}%`, width: `${100 * time / all}%` }} /></span>
        <span>{seconds(time)}</span>
      </li>;
    })}</ul>
  </>;
}

const paused = signal(false);
const temperature = signal<number | null>(null);
/** What was measured lately, the newest last. */
const samples = signal<Sample[]>([]);
/** What the device takes now, from how busy it was in the last second. */
function takes() {
  const cores = samples.value.at(-1)?.cores;
  if (!cores || !state.value || !config.value) return null;
  const load = cores.reduce((sum, core) => sum + core, 0) / cores.length;
  return inWatts(present(state.value, config.value, load).total);
}
const Facts = () => <>{[
  temperature.value !== null && `${number(temperature.value, 0)}\u00a0°C`, takes() && t`about ${takes()} now`, t`on for ${duration(state.value?.device.uptime ?? 0)}`,
].filter(Boolean).join(', ')}</>;
const Pause = () => <Button kind="light" aria-pressed={paused.value} act={() => { paused.value = !paused.value; }}>{paused.value ? t`Go on` : t`Pause`}</Button>;

/** What the bar shows on this page. */
export const MonitorNews = () => <><p><Facts /></p><Button kind="light" disabled={step.value !== null} act={readNow}>{t`Read`}</Button><Pause /></>;

/** Those that people know. The others are of the system. */
const MAIN = ['main', 'helper', 'wifi', 'httpd', 'mqtt_task', 'cam_task'];

const Tasks = ({ tasks }: { tasks: Load[] }) => <table class="tasks">
  <thead><tr><th>{t`Task`}</th><th>{t`Core`}</th><th>{t`Load`}</th><th>{t`Reserve`}</th></tr></thead>
  <tbody>{tasks.map(task => <tr key={task.id} title={task.name}>
    <th>{ROLES[task.name] ?? task.name}</th>
    <td>{task.core === null ? t`both` : task.core + 1}</td>
    <td><div><span class="track"><i style={{ width: `${Math.max(task.load * 100, task.load > .001 ? 1 : 0)}%` }} /></span><span>{percent(task.load)}</span></div></td>
    <td class={task.stack < LITTLE_STACK ? 'bad' : undefined}>{size(task.stack)}</td>
  </tr>)}</tbody>
</table>;

export function MonitorPage() {
  const [failed, setFailed] = useState(false);
  const device = state.value, key = device?.live;
  useEffect(() => {
    if (paused.value || !key) return;
    // Nobody measured while the page was closed. The last one stays until the next.
    samples.value = samples.peek().slice(-1);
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
            temperature.value = now.temperature;
            if (last && now.time > last.time) samples.value = [...samples.peek().slice(1 - KEPT), compare(last, now)];
          } catch { if (running) setFailed(true); before = null; }
        }
        // A load takes two measures: the second one comes soon when there is nothing to show yet.
        await new Promise(done => setTimeout(done, samples.peek().length ? Math.max(200, EVERY - (Date.now() - start)) : 200));
      }
    };
    void look();
    return () => { running = false; };
  }, [paused.value, key]);

  if (!device) return <Loading />;
  const last = samples.value.at(-1), monitor = last?.monitor;
  const trouble = !key ? t`The device cannot be followed at the moment. Restart it.` : failed ? t`The device does not answer. Check that it is on and on the same network.` : null;
  const cores = last?.cores ?? [];
  const main = MAIN.map(name => last?.tasks.find(task => task.name === name)).filter(task => task !== undefined);
  return <>
    <section class="stage activity">
      {wide.value ? <header><h1>{t`Activity`}</h1><p>{t`The last minute, until now`}</p></header>
        : <TopBar back="#device" label={t`Back to the settings`} title={t`Activity`}>
          <span>{[takes(), temperature.value !== null && `${number(temperature.value, 0)}\u00a0°C`].filter(Boolean).join(', ')}</span>
        </TopBar>}
      {trouble ? <p class="message">{trouble}</p> : !last && <Wait />}
      {wide.value && <div class="cores">
        {cores.map((_, core) => <Core key={core} name={t`Core ${core + 1}`} values={samples.value.map(sample => sample.cores[core]!)} />)}
      </div>}
      {monitor && <div class="vats">
        {!wide.value && cores.map((load, core) => <Vat key={core} name={t`Core ${core + 1}`} part={load} text={t`busy`} />)}
        <Used name={t`Fast memory`} memory={monitor.internal} />
        {wide.value && <Used name={t`Large memory`} memory={monitor.external} />}
        <Filled name={t`Storage`} space={monitor.storage} />
        {wide.value && <Filled name={t`Firmware`} space={monitor.firmware} />}
      </div>}
    </section>
    <div class="blocks half">
      <section>
        <h2>{t`What keeps the board busy`}</h2>
        {last && monitor && <>
          <Tasks tasks={main} />
          <More title={t`The other tasks`}>
            <Tasks tasks={last.tasks.filter(task => !MAIN.includes(task.name)).sort((a, b) => a.name.localeCompare(b.name))} />
            <p class="soft">{t`Fast memory: at least ${size(monitor.internal.lowest)} free since the start, ${size(monitor.internal.largest)} in one piece.`}</p>
          </More>
        </>}
      </section>
      <section>
        <Steps steps={device.steps} />
        <LastLines />
      </section>
    </div>
  </>;
}
