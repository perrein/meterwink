// The device, as its web API shows it.

import { t } from './i18n';

export interface Rect { x: number; y: number; width: number; height: number }
export interface Needle extends Rect { reversed: boolean }
export interface Camera {
  lamp: number; board_lamp: boolean;
  /** Tenths of a second between the lamp and the photo. */
  warm_up: number;
  exposure: number; contrast: number; saturation: number; sharpness: number;
  /** 0 when the camera adapts to the light. */
  fixed_exposure: number; fixed_gain: number;
  mirror: boolean; flip: boolean;
  /** Whether the photo is higher than wide, for a camera on its side. */
  portrait: boolean;
  /** In percent. */
  zoom: number;
  /** Center of what is shown, in thousandths of the whole picture. */
  zoom_x: number; zoom_y: number;
}
export type RateLimit = 'off' | { per_minute: number } | { per_reading: number };

export interface Mqtt {
  enabled: boolean;
  server: string;
  encrypted: boolean;
  authority: string;
  certificate: string;
  certificate_key?: string;
  user: string;
  /** Never sent by the device, which keeps the one it has when it is missing. So are all secrets. */
  password?: string;
  topic: string;
  home_assistant: boolean;
  /** Where Home Assistant listens to the announcements. */
  discovery: string;
}

export interface Influx {
  enabled: boolean;
  version: number;
  server: string;
  database: string;
  organization: string;
  user: string;
  secret?: string;
  measurement: string;
  field: string;
  authority: string;
  certificate: string;
  certificate_key?: string;
}

export interface Webhook {
  enabled: boolean;
  url: string;
  key?: string;
  user: string;
  password?: string;
  photo: 'never' | 'failures' | 'always';
  authority: string;
  certificate: string;
  certificate_key?: string;
}

/** Where to read the photo of the demonstration. */
export interface Places { rotation: number; digits: Rect[]; needles: ValueConfig['needles']; decimal_shift: number }
export interface Archive { photos: Webhook['photo']; photo_days: number; readings: boolean; reading_days: number }

export type PinRole = 'lamp' | 'switched_lamp' | 'strip' | 'status' | 'button' | 'input' | 'switch' | 'dimmer';
export interface Pin {
  number: number;
  name: string;
  role: PinRole;
  inverted: boolean;
  pull: 'up' | 'down' | 'none';
  lights: number;
  color: [number, number, number];
}

/** How the last sending to a service went. */
export interface Delivery { state: 'off' | 'waiting' | 'sent' | 'failed'; detail: string | null }

/** One of the numbers that the meter shows. */
export interface ValueConfig {
  /** Never changes, unlike its name. */
  id: string;
  /** Only needed when there are several values. */
  name: string;
  kind: 'water' | 'gas' | 'energy' | 'other';
  digits: Rect[];
  needles: Needle[];
  unit: string;
  meter: {
    decimal_shift: number;
    extended_resolution: boolean;
    drum_change_start: number;
    ignore_leading_unreadable: boolean;
    /** What to do with a digit that cannot be read. */
    unreadable: 'refuse' | 'replace_start' | 'replace_all';
    repair_doubtful: boolean;
    check_digit_changes: boolean;
    use_previous: boolean;
    allow_decrease: boolean;
    rate_limit: RateLimit;
  };
}

export interface Night { from: number; to: number }

export interface Config {
  name: string;
  /** Of the pages. Empty for the one of the browser. */
  language: string;
  time_server: string;
  camera: Camera;
  rotation: number;
  markers: Rect[];
  /** How far around their place they are searched, in pixels. */
  reach: number;
  values: ValueConfig[];
  digit_model: string;
  /** Votes with the first one. Empty for none. */
  second_digit_model: string;
  third_digit_model: string;
  needle_model: string;
  /** 0 when the meter is only read on demand. */
  interval: number;
  /** Photos taken at most for one reading. */
  attempts: number;
  /** Hours of the clock. It ends the day after when `to` is not after `from`. */
  night: Night;
  mqtt: Mqtt;
  influx: Influx;
  webhook: Webhook;
  archive: Archive;
  pins: Pin[];
  /** `speed` in MHz. `board`: what it takes besides the chip and the Wi-Fi, in mA, or 0 when nobody measured it. */
  power: { speed: number; rest: boolean; wifi_rest: boolean; board: number };
  access: { enabled: boolean; user: string; password?: string };
  /** What to do with a new version of the firmware. */
  updates: 'never' | 'tell' | 'install';
  /** How much is logged. */
  log: 'problems' | 'normal' | 'everything';
}

/** What was found in a photo, in tenths of a digit. */
export interface Seen { digits: (number | null)[]; needles: (number | null)[]; transform: number[] }

/** The last reading of a value. */
export interface Last {
  /** Of the value. */
  id: string;
  time: number | null;
  status: string;
  value: string | null;
  /** What the photo shows. The digits that it does not show are the last ones known, or 0. */
  raw: string;
  /** Whether some digits were never read, and count as 0. */
  guessed: boolean;
  change: number;
  rate_per_minute: number;
  seen: Seen | null;
}

export interface Network { name: string; signal: number; secured: boolean }

/** A time when the network did not work. */
export interface Trouble {
  /** In seconds since 1970, or null before the clock was set. */
  time: number | null; network: string; cause: 'gone' | 'dismissed' | 'refused' | 'silent'; reason: number; signal: number;
  resting: boolean; seconds: number | null; cure: 'joined' | 'awake' | 'other' | 'restart' | null;
}

/** The passwords are never given. */
export interface WifiSettings {
  /** The names of the networks to join, the preferred one first. */
  known: string[];
  /** Only the network of the device, for good. */
  alone: boolean;
  /** Joins an open network when none of the known ones is there. */
  open: boolean;
  /** Whether the network of the device has a password. */
  secured: boolean;
}

/** In bytes. */
export interface Memory { size: number; free: number; lowest: number; largest: number }
export interface Space { size: number; used: number }

/** How busy the device is. The counters grow since its start. */
export interface Monitor {
  /** Microseconds. */
  time: number;
  cores: number;
  tasks: { id: number; name: string; core: number | null; priority: number; state: string; busy: number; stack: number }[];
  internal: Memory;
  external: Memory;
  storage: Space;
  firmware: Space;
  temperature: number | null;
}

/** IPv4 addresses. */
export interface Addressing { address: string; mask: string; gateway: string; dns: string }

export interface State {
  version: string;
  time: number | null;
  device: { board: string;
    /** By the user, and not found with its camera. */
    board_chosen: boolean;
    /** The name of the sensor, or null when it does not answer. */
    camera: string | null;
    /** Whether the board has one that lights the meter. */
    lamp: boolean;
    /** `esp32` or `esp32s3`. */
    chip: string; uptime: number; free_memory: number;
    /** `speed` in MHz: less than the setting after the power was too weak. */
    speed: number; temperature: number | null; network: Network | null;
    /** `own`: the network of the device is there. `chosen`: the user chose the one joined. `refused`: the one that refuses the password. */
    wifi: { alone: boolean; own: boolean; chosen: boolean; refused: string | null; nowhere: string[];
      /** `restless`: this router does not bear a Wi-Fi that rests, so it does not. `losses`: how many times within a day. */
      restless: boolean; losses: number };
    address: string; addressing: Addressing | null; fixed_address: boolean; most_zoom: number;
    /** Why the device stopped by itself, until someone has seen it. */
    crash: { reason: string; report: boolean } | null };
  configured: boolean;
  /** Whether only a network can be given to the device: it is not on one of its owner. */
  locked: boolean;
  /** Whether the device reads the meter at this moment. */
  reading: boolean;
  /** Seconds, or null when the meter is only read on demand. */
  next_reading: number | null;
  /** By `id` of the value. */
  previous: Record<string, number>;
  /** One for each value, or none before the first reading. */
  last: Last[];
  mqtt: 'off' | 'connecting' | 'connected' | 'refused' | 'unreachable';
  influx: Delivery;
  webhook: Delivery;
  /** The memory card, in bytes. It can only be formatted when it is not `ready`. */
  card: { ready: boolean; size: number; free: number } | null;
  archive: Delivery;
  update: {
    /** The page of the releases. Without one, updates only come from a file. */
    releases: string | null;
    doing: 'looking' | 'installing' | null;
    /** How much is installed, in percent. */
    part: number | null;
    /** A newer version. */
    found: string | null;
    looked: number | null;
    error: string | null;
    /** The version that did not work. */
    failed: string | null;
  };
  /** `on_board`: what the board has on it. A `low_light` is on when the pin is low. */
  free_pins: { number: number; input_only: boolean; on_board: 'button' | 'light' | 'low_light' | null }[];
  /** The names of those that this firmware knows. */
  boards: string[];
  /** In percents. Null for a lamp, or before the state of an input is known. */
  pins: { name: string; role: PinRole; level: number | null; failure: string | null }[];
  /** What a page needs to follow the device. */
  live: string | null;
  /** How long each step of the last reading took, in milliseconds. */
  steps: [string, number][];
  /** The speed of the chip during this reading, in MHz. */
  steps_speed: number;
  /** Changes with the reference photo. Null without one. */
  reference: number | null;
  /** Whether a photo sent from this page replaces the camera. */
  test_photo: boolean;
  /** Whether the values are made up. */
  demo: boolean;
  /** The frames placed on its photo, once someone did. The device then reads it for real. */
  demo_places: Places | null;
  /** Whether Home Assistant gets its values too. */
  demo_sent: boolean;
  /** Those that cannot be removed. */
  included_models: string[];
  digit_models: string[];
  needle_models: string[];
}

export interface History { values: Past[] }

export interface Past {
  /** Of the value. */
  id: string;
  /** Hour since 1970, and the last value read during it. */
  hours: [number, number][];
  readings: Pick<Last, 'time' | 'status' | 'value' | 'change'>[];
}

/** Size of the photos. */
export const WIDTH = 640, HEIGHT = 480;

const ERRORS: Record<string, string> = {
  many_networks: t`The device already keeps 10 networks. Forget one first.`,
  camera: t`The camera does not answer. Check its ribbon cable, then restart the device.`,
  storage: t`Saving failed.`,
  full: t`The device has no room for this model. Remove another one, or take a smaller one.`,
  network: t`The search for networks failed. Try again.`,
  no_regions: t`First place the digits or needles under “Photo and frames”.`,
  busy: t`The device is busy. Try again in a few seconds.`,
  card: t`The card could not be formatted. Try another one.`,
};

function failure({ error, detail }: { error?: string; detail?: string }, status: number) {
  return new Error(ERRORS[error ?? ''] ?? t`Request refused: ${detail ?? status}`);
}

const SILENT = t`The device does not answer. Check that it is on and on the same network.`;

export async function call(method: string, path: string, body?: unknown, cache: RequestCache = 'no-store'): Promise<Response> {
  let response;
  try {
    response = await fetch('/api/' + path, {
      method,
      headers: method === 'GET' ? {} : { 'X-Meter': '1', 'Content-Type': 'application/json' },
      body: body === undefined || body instanceof Blob ? body : JSON.stringify(body),
      cache,
      // Otherwise a page would wait for minutes, without a word, for a device that is gone.
      signal: AbortSignal.timeout(method === 'GET' ? 10000 : 65000),
    });
  } catch {
    throw new Error(SILENT);
  }
  if (!response.ok) throw failure(await response.json().catch(() => ({})), response.status);
  return response;
}

/** Sends a large file, and tells which part was sent. `fetch` does not. */
export const send = (path: string, file: File, progress: (part: number) => void) => new Promise<void>((done, fail) => {
  const request = new XMLHttpRequest();
  request.open('POST', '/api/' + path);
  request.setRequestHeader('X-Meter', '1');
  request.upload.onprogress = event => progress(event.loaded / event.total);
  request.onerror = () => fail(new Error(SILENT));
  request.onload = () => {
    if (request.status === 200) { progress(1); done(); return; }
    let answer = {};
    try { answer = JSON.parse(request.responseText); } catch { /* the status is enough */ }
    fail(failure(answer, request.status));
  };
  request.send(file);
});

export const get = async <T>(path: string): Promise<T> => {
  const response = await call('GET', path);
  try { return await response.json(); } catch { throw new Error(SILENT); }
};
export const put = async (path: string, body: unknown) => { await call('PUT', path, body); };
export const post = async <T = unknown>(path: string, body?: unknown): Promise<T> => (await call('POST', path, body)).json();
export const image = async (method: 'GET' | 'POST', path: string, body?: unknown, cache?: RequestCache) =>
  createImageBitmap(await (await call(method, path, body, cache)).blob());
