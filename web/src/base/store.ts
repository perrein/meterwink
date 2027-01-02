// What the pages show. It is kept from one page and one visit to the next, so that they appear
// at once, and follows the device as it changes.

import { computed, effect, signal } from '@preact/signals';
import type { Config, History, State } from './api';
import { get, image, post, put } from './api';
import { demoConfig, loadDemo, onDemo } from './demo';
import { keepLanguage } from './i18n';

const PAGES = ['meter', 'reading', 'history', 'device', 'setup', 'start'] as const;
export type Page = typeof PAGES[number];

/** Changes with what is kept: a page must not find what an older one left. */
const KEPT = 'meter 6';
const kept = (() => {
  try { return JSON.parse(localStorage.getItem(KEPT) ?? '{}'); } catch { return {}; }
})() as { state?: State; config?: Config; history?: History };

/** What the device says of itself. */
const told = signal<State | null>(kept.state ?? null);
export const config = signal<Config | null>(kept.config ?? null);
/** The settings that go with what the pages show: a demonstration has its own meter. */
export const shown = computed(() => config.value && told.value?.demo ? demoConfig(config.value, told.value.demo_places ?? undefined) : config.value);
/** In a demonstration, the first value is the one of its photo. */
export const state = computed(() => {
  const latest = told.value, first = shown.value?.values[0];
  if (!latest?.demo || !first) return latest;
  // Until the device reads again, the last of the made-up readings is the one to show.
  const made = history.value?.values.find(({ id }) => id === first.id)?.readings.findLast(({ value }) => value !== null);
  const last = latest.last.some(({ id }) => id === first.id) || !made ? latest.last
    : [{ ...made, id: first.id, raw: made.value!, guessed: false, rate_per_minute: 0, seen: null }, ...latest.last];
  return { ...latest, last: last.map((one, i) => i || latest.demo_places ? one : onDemo(one, first)) };
});
export const history = signal<History | null>(kept.history ?? null);
/** The value whose details are shown, when there are several. */
const wanted = signal('');
export const chosen = computed(() => shown.value?.values.find(value => value.id === wanted.value) ?? shown.value?.values[0]);
export const choose = (id: string) => { wanted.value = id; };
/** What the camera saw at the last reading. */
const taken = signal<ImageBitmap | null>(null);
/** The meter of the demonstration, once it is loaded. */
const meter = signal<ImageBitmap | null>(null);
/** The photo of the last reading. */
export const photo = computed(() => !state.value?.demo ? taken.value : state.value.last.length ? meter.value : null);
/** What the device is doing now. */
export const step = signal<'photo' | 'read' | null>(null);
/** Whether the device is expected not to answer for now. */
export const away = signal(false);
/** Why there is no news of the device. */
export const failure = signal<string | null>(null);
export const now = signal(Date.now());
/** When `state` was received: its durations count from then. */
export const received = signal(Date.now());

// The first page only stays for as long as it is needed.
if (location.hash === '#start') window.history.replaceState(null, '', '#');
/** The addresses of before version 0.2, which people may have kept. */
const MOVED: Record<string, string> = {
  monitor: 'device/activity', 'device/photo': 'device/meter', 'device/pace': 'device/reading/pace', 'device/lamp': 'device/reading/lamp',
  'device/wifi': 'device/network/wifi', 'device/name': 'device/network/name', 'device/mqtt': 'device/sending/mqtt', 'device/others': 'device/sending/influx',
  'device/card': 'device/sending/card', 'device/pins': 'device/board/pins', 'device/power': 'device/board/power', 'device/language': 'device/board/language',
  'device/update': 'device/board/update', 'device/backup': 'device/board/backup', 'device/demo': 'device/board/demo',
};
/** What the address asks for, after its `#`. */
function asked() {
  const name = location.hash.slice(1), moved = MOVED[name];
  if (moved) window.history.replaceState(null, '', `#${moved}`);
  return moved ?? name;
}
const hash = signal(asked());
/** The part of the page, after a slash, such as `network` in `#device/network`. */
export const part = computed(() => hash.value.split('/')[1] ?? '');
/** What to show in this part, such as `wifi` in `#device/network/wifi`. */
export const detail = computed(() => hash.value.split('/')[2] ?? '');
/** Opens one of the lines of this part, or closes the one that is open. The way back still leads out of the part. */
export function open(line: string) {
  const to = [page.peek(), part.peek(), line].filter(Boolean).join('/');
  if (unsaved.peek().length) { leaving.value = to; return; }
  window.history.replaceState(null, '', `#${to}`);
  hash.value = to;
}
export const page = computed<Page>(() => {
  const name = hash.value.split('/')[0], found = PAGES.find(page => page === name);
  // A device that has not joined a network can only be used once this is done.
  return found ?? (state.value && !state.value.device.network && !state.value.device.wifi.alone ? 'start' : 'meter');
});

/** Wide screens show the stream from left to right, and the settings beside their menu. */
const query = matchMedia('(min-width: 60rem)');
export const wide = signal(query.matches);
query.addEventListener('change', () => { wide.value = query.matches; });

const elapsed = computed(() => (now.value - received.value) / 1000);
/** Seconds until the next reading, if it is planned. */
export const remaining = computed(() => {
  const next = state.value?.next_reading ?? null;
  return next === null ? null : Math.max(0, next - elapsed.value);
});
/** Seconds since the last reading, if known. */
export const age = computed(() => {
  const { last, time } = state.value ?? {}, read = last?.[0]?.time;
  return read && time ? time - read + elapsed.value : null;
});

function setState(latest: State) {
  const before = told.peek()?.last;
  received.value = now.value = Date.now();
  told.value = latest;
  failure.value = null;
  if (latest.demo && !latest.locked && !meter.peek()) void showDemo().catch(() => {});
  if (latest.reading) step.value ??= 'read';
  else if (!over) step.value = null;
  if (!latest.device.network && !(Math.abs((latest.time ?? 0) - now.value / 1000) < 60)) giveTime();
  // Nor for a page that opened behind another one: it follows once it is seen.
  if (latest.live !== followed && !document.hidden) follow(latest.live);
  // A locked device only says how it is.
  if (!latest.locked && (JSON.stringify(before) !== JSON.stringify(latest.last) || !photo.peek())) void loadReading(latest);
}

let timeGiven = 0;
/** Without a network, the device only knows the time from those who open its pages. */
function giveTime() {
  if (Date.now() - timeGiven < 60000) return;
  timeGiven = Date.now();
  void put('time', { time: Math.round(timeGiven / 1000) }).catch(() => {});
}

const showDemo = async () => meter.value ??= await loadDemo();

/** What comes with a new reading. */
async function loadReading({ last, demo }: State) {
  const [past, picture] = await Promise.all([
    get<History>('history').catch(() => null),
    !demo && (last[0]?.seen || last[0]?.status === 'alignment') ? image('GET', 'last.jpg').catch(() => null) : null,
  ]);
  if (past) history.value = past;
  taken.value = picture;
}

export const loadConfig = async () => {
  const settings = await get<Config>('config');
  keepLanguage(settings.language);
  config.value = { ...settings, ...changing };
};
/** What was changed here and is on its way to the device: it must not come back as it was in the meantime. */
let changing: Partial<Config> = {};
export function setChanging(part: Partial<Config>) {
  changing = part;
  if (config.peek()) config.value = { ...config.peek()!, ...part };
}
export const refresh = async () => setState(await get<State>('state'));

/** A locked device keeps its settings: that is not a failure. */
async function both() {
  const news = refresh();
  await Promise.all([news, loadConfig().catch(error => news.then(() => { if (!told.peek()?.locked) throw error; }))]);
}

let loading: Promise<void> | null = null;
/** Whether `state` and `config` come from the device, and not from an earlier visit. */
let current = false;
function load() {
  return loading ??= both().then(
    () => { current = true; },
    error => { current = false; failure.value = error.message; },
  ).finally(() => { loading = null; });
}

/** Resolves once `state` and `config` are those of the device: at once, except when a page has just opened. */
export async function settled() {
  if (!current) await load();
  if (!current) throw new Error(failure.peek() ?? '');
}

/** The reference photo, kept until the device has another one. */
let reference: { mark: number; photo: Promise<ImageBitmap> } | null = null;

/** The photo on which the frames are placed, or null when there is none yet. */
export async function loadReference() {
  await settled();
  if (state.peek()!.demo) return showDemo();
  const { reference: mark } = state.peek()!;
  if (mark === null) return null;
  if (reference?.mark !== mark) {
    const photo = image('GET', `reference.jpg?${mark}`, undefined, 'default');
    reference = { mark, photo };
    photo.catch(() => { if (reference?.photo === photo) reference = null; });
  }
  return reference.photo;
}

/** Replaces it by what the camera sees now, except by the photo of a demonstration. */
export async function takeReference() {
  if (state.peek()?.demo) return showDemo();
  const photo = await image('POST', 'reference');
  await refresh();
  const { reference: mark } = state.peek()!;
  if (mark !== null) reference = { mark, photo: Promise.resolve(photo) };
  return photo;
}

/** To be called at the end of the reading that this page asked for. */
let over: (() => void) | null = null;
/** Longer than any reading. */
const LONGEST = 40000;

/** Reads the meter now. The result comes with the news, or is asked for without them. */
export async function readNow() {
  step.value = 'photo';
  try {
    if (following) {
      const end = new Promise<void>(done => { over = done; setTimeout(done, LONGEST); });
      await post('read?wait=0');
      await end;
    } else {
      await post('read');
      await refresh();
    }
  } finally {
    over = null;
    step.value = null;
  }
}

/** Whether the device tells its news by itself. */
let following = false;
/** The time of its last news. It sends some at least every ten seconds. */
let heard = 0;
const SILENCE = 25000;
/** The key of the device, which changes when it restarts. */
let followed: string | null = null;
let news: EventSource | null = null;

function follow(key: string | null) {
  followed = key;
  news?.close();
  following = false;
  if (key === null) return;
  news = new EventSource(`http://${location.hostname}:81/?${key}`);
  news.onopen = () => {
    // Something may have changed in the meantime.
    if (failure.peek()) void load();
    following = true;
    heard = Date.now();
  };
  news.onerror = () => { following = false; step.value = null; over?.(); };
  news.addEventListener('state', event => { heard = Date.now(); setState(JSON.parse(event.data)); if (step.peek() === null) over?.(); });
  news.addEventListener('step', event => { step.value = JSON.parse(event.data); });
  news.addEventListener('config', () => { void loadConfig().catch(() => {}); });
}

/** How far each page was scrolled. */
const places = new Map<string, number>();
let seen = 0;

/** What someone changed in a form of this page, and did not save. */
export interface Changes { save: () => Promise<unknown> }
export const unsaved = signal<Changes[]>([]);
/** The page to go to, once it is known what to do with these changes. */
export const leaving = signal<string | null>(null);

/** For a device that was erased. */
export function forgetKept() {
  told.value = config.value = history.value = null;
}

export function start() {
  addEventListener('hashchange', () => {
    const before = hash.value, after = asked();
    if (after === before) return;
    if (unsaved.peek().length) {
      window.history.replaceState(null, '', `#${before}`);
      leaving.value = after;
      return;
    }
    places.set(before, seen);
    hash.value = after;
    // Another line of the same part comes in sight by itself.
    if (after.startsWith('device/') && after.split('/')[1] === before.split('/')[1]) return;
    // Back from a setting, the menu is where it was. Anything else starts at its top.
    const place = after && before.startsWith(`${after}/`) ? places.get(after) ?? 0 : 0;
    requestAnimationFrame(() => scrollTo(0, place));
  });
  // The browser may already have moved when the address changes.
  addEventListener('scroll', () => { if (location.hash.slice(1) === hash.value) seen = scrollY; }, { passive: true });
  // The Wi-Fi of the device only rests while no page is open: one that nobody sees leaves.
  addEventListener('visibilitychange', () => { if (document.hidden) follow(null); else void load(); });
  void load();
  setInterval(() => { now.value = Date.now(); }, 1000);
  setInterval(() => {
    // A connection can die without a sign. The next state that comes opens another one.
    if (following && Date.now() - heard > SILENCE) follow(null);
    if (!following && !document.hidden) void load();
  }, 5000);
  effect(() => {
    const content = JSON.stringify({ state: told.value, config: config.value, history: history.value });
    // Private windows may refuse it.
    try { localStorage.setItem(KEPT, content); } catch { /* only slower next time */ }
  });
}
