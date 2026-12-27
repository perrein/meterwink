// What was used, from the value at the end of each hour.

import type { Night } from './api';

const HOUR = 3600000;

/** Start of an hour in milliseconds, and what was used in it. */
export type Usage = [number, number][];
export type Hours = [number, number][];

export function hourly(hours: Hours): Usage {
  const usage: Usage = [];
  for (let i = 1; i < hours.length; i++) {
    const [from, before] = hours[i - 1]!, [to, value] = hours[i]!;
    // Without readings for a while, the use is spread evenly. A decrease is a correction.
    const each = Math.max(0, value - before) / (to - from);
    for (let hour = from + 1; hour <= to; hour++) usage.push([hour * HOUR, each]);
  }
  return usage;
}

export const startOfDay = (days = 0, date = new Date()) =>
  new Date(date.getFullYear(), date.getMonth(), date.getDate() + days).getTime();

export interface Day {
  from: number;
  /** What was used in each hour, or null where nothing is known. */
  hours: (number | null)[];
  total: number | null;
  /** Known from its first to its last hour. */
  whole: boolean;
}

/** One day, `back` days ago. */
export function dayOf(usage: Usage, back: number): Day {
  const from = startOfDay(-back), to = startOfDay(1 - back), first = usage[0]?.[0] ?? Infinity;
  // 23 or 25 hours when the clocks change.
  const hours: Day['hours'] = Array(Math.round((to - from) / HOUR)).fill(null);
  let total: number | null = null;
  // Both start with a whole hour, and `usage` has no gaps.
  for (let i = Math.max(0, Math.round((from - first) / HOUR)); i < usage.length && usage[i]![0] < to; i++) {
    const [time, value] = usage[i]!;
    hours[Math.round((time - from) / HOUR)] = value;
    total = (total ?? 0) + value;
  }
  return { from, hours, total, whole: back > 0 && hours.every(hour => hour !== null) };
}

const middle = (values: number[]) => values.sort((a, b) => a - b)[values.length >> 1]!;

/** Two days that differ by less than this share are alike. */
export const ALIKE = .03;

/** What a day usually uses, and what it usually has used at this hour. Null before a few whole days. */
export function usual(usage: Usage, now = Date.now()): { day: number; soFar: number } | null {
  const days = Array.from({ length: 34 }, (_, i) => dayOf(usage, i + 1)).filter(day => day.whole);
  if (days.length < 3) return null;
  const hour = (now - startOfDay(0, new Date(now))) / HOUR;
  const soFar = ({ hours }: Day) => hours.reduce<number>((sum, value, i) => sum + value! * Math.min(1, Math.max(0, hour - i)), 0);
  const day = middle(days.map(day => day.total!));
  return day > 0 ? { day, soFar: middle(days.map(soFar)) } : null;
}

/** The parts of a day that are in the night, each until before its last hour: two when it goes past midnight. */
export const partsOf = ({ from, to }: Night): [number, number][] =>
  from < to ? [[from, to]] : to ? [[from, 24], [0, to]] : [[from, 24]];

/** The last seven nights that were followed hour by hour: how many, how many never stopped, and what they used. */
export function nights(hours: Hours, { from, to }: Night, now = Date.now()) {
  const known = new Map(hours), length = (to - from + 24) % 24;
  let count = 0, endless = 0, used = 0;
  for (let back = 0; back < 7; back++) {
    // Each one is of the day it ends in.
    const start = Math.floor(startOfDay(-back, new Date(now)) / HOUR) + to - length;
    // The use of an hour is only known once it is over.
    if ((start + length) * HOUR > now) continue;
    const values = Array.from({ length: length + 1 }, (_, i) => known.get(start - 1 + i));
    if (values.includes(undefined)) continue;
    const parts = values.slice(1).map((value, i) => Math.max(0, value! - values[i]!));
    count++;
    used += parts.reduce((sum, part) => sum + part, 0);
    // An open tap or a leak leaves no hour without any use.
    if (parts.every(part => part > 0)) endless++;
  }
  return { count, endless, used };
}
