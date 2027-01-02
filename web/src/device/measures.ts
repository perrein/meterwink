// What the device measures of itself, kept for as long as a page is open: nobody measures in the meantime.

import { signal } from '@preact/signals';
import type { Monitor, State } from '../base/api';
import { state } from '../base/store';

export interface Load { id: number; name: string; core: number | null; priority: number; state: string; stack: number; load: number }
/** All between two measures, as parts of 1. `at`: in seconds since the device started. */
export interface Sample { at: number; cores: number[]; free: number; size: number; large: number; temperature: number | null; loads: Map<number, number> }
/** When the meter was read, in the same seconds. The one that goes on has no end. */
interface Run { from: number; to: number | null }

/** In seconds. */
export const KEPT = 900;
/** Two measures that are further apart do not belong together. */
export const APART = 5;

/** The oldest first. */
export const samples = signal<Sample[]>([]);
export const runs = signal<Run[]>([]);
/** The last one, in full. */
export const latest = signal<{ monitor: Monitor; tasks: Load[] } | null>(null);
/** When it came, in milliseconds here. */
let came = 0;

/** The counters start again from 0 after 2^32 microseconds. */
function compare(before: Monitor, after: Monitor): [Sample, Load[]] {
  const time = after.time - before.time, old = new Map(before.tasks.map(task => [task.id, task.busy]));
  const tasks = after.tasks.map(({ busy, ...task }): Load => ({ ...task, load: Math.min(1, (busy - (old.get(task.id) ?? busy) >>> 0) / time) }));
  const idle = (core: number) => tasks.find(task => task.name === `IDLE${core}`)?.load ?? 1, { internal, external, temperature } = after;
  return [{
    at: after.time / 1e6, free: internal.free, size: internal.size, large: external.free, temperature,
    cores: Array.from({ length: after.cores }, (_, core) => Math.max(0, 1 - idle(core))),
    loads: new Map(tasks.map(task => [task.id, task.load])),
  }, tasks.filter(task => !task.name.startsWith('IDLE'))];
}

/** Adds what the device did between two measures. */
export function add(before: Monitor, after: Monitor) {
  if (after.time <= before.time) return;
  const [sample, tasks] = compare(before, after), { at } = sample, known = samples.peek();
  // Its time starts again when it restarts.
  const same = !known.length || known.at(-1)!.at < at;
  samples.value = [...same ? known.filter(one => one.at > at - KEPT - APART) : [], sample];
  runs.value = same ? runs.peek().filter(({ to }) => to === null || to > at - KEPT) : [];
  latest.value = { monitor: after, tasks };
  came = Date.now();
}

/** The time of the device now. */
const present = () => latest.peek() ? latest.peek()!.monitor.time / 1e6 + (Date.now() - came) / 1000 : null;
export const lasted = (steps: State['steps']) => steps.reduce((sum, [, time]) => sum + time, 0);

/** Follows a reading. It gives back what to do at its end. */
export function follow() {
  const from = present();
  if (from === null) return;
  runs.value = [...runs.peek(), { from, to: null }];
  return () => {
    const to = Math.max(from, present() ?? from), told = lasted(state.peek()?.steps ?? []) / 1000;
    // The device knows better how long it took.
    const start = Math.abs(to - from - told) < 3 ? to - told : from;
    runs.value = runs.peek().map(run => run.to === null ? { from: start, to } : run);
  };
}

/** A table of them, for other programs. */
export function table() {
  const { monitor, tasks } = latest.peek()!, start = came - monitor.time / 1000, part = (load = 0) => (load * 100).toFixed(2);
  const names = ['time', 'uptime_s', ...samples.peek()[0]!.cores.map((_, core) => `core_${core + 1}_percent`), 'fast_memory_free_bytes', 'large_memory_free_bytes', 'temperature_c', ...tasks.map(({ name }) => `${name.replace(/\W/g, '_')}_percent`)];
  const lines = samples.peek().map(({ at, cores, free, large, temperature, loads }) =>
    [new Date(start + at * 1000).toISOString(), at.toFixed(1), ...cores.map(part), free, large, temperature ?? '', ...tasks.map(({ id }) => part(loads.get(id)))].join(','));
  return [names.join(','), ...lines, ''].join('\n');
}
