// The meter of the demonstration: the photo of a real one, that shows 00015.668.

import type { Config, Last, Places, Rect, Seen, ValueConfig } from './api';
import url from './demo.webp';

/** The drums on the photo, and what they show, in tenths. The last three are red. */
const REDS = 3, SEEN = [0, 0, 0, 10, 50, 60, 60, 80];
const DIGITS: Rect[] = SEEN.map((_, i) => ({ x: Math.round(115.1 + i * 44.7), y: 164, width: 36, height: 52 }));

const PLACES: Places = { rotation: 0, digits: DIGITS, needles: [], decimal_shift: -REDS };

/** The settings as if they were made for this meter. Only the first value is on it. */
export const demoConfig = (config: Config, { rotation, digits, needles, decimal_shift }: Places = PLACES): Config => ({
  ...config, rotation, markers: [],
  values: config.values.map((value, i) => i ? { ...value, digits: [], needles: [] }
    : { ...value, digits, needles, meter: { ...value.meter, decimal_shift } }),
});

/** Where the first value was placed on this photo. */
export const placesOf = ({ rotation, values: [first] }: Config): Places =>
  ({ rotation, digits: first!.digits, needles: first!.needles, decimal_shift: first!.meter.decimal_shift });

/** The settings to store after the setup was tried on this meter: the places on the own meter stay. */
export const ownPlaces = (tried: Config, own: Config): Config => ({
  ...tried, rotation: own.rotation, markers: own.markers, reach: own.reach, camera: own.camera,
  values: own.values.map(value => {
    const after = tried.values.find(({ id }) => id === value.id);
    return after ? { ...after, digits: value.digits, needles: value.needles, meter: { ...after.meter, decimal_shift: value.meter.decimal_shift } } : value;
  }),
});

/** A reading of the first value, as if it came from this photo: for as long as nobody placed frames on it. */
export function onDemo(last: Last, { digits, needles }: ValueConfig): Last {
  const seen = { digits: digits.map((_, i) => SEEN[i] ?? null), needles: needles.map(() => null), transform: [1, 0, 0, 1, 0, 0] } satisfies Seen;
  return last.value === null ? last : { ...last, raw: last.value, guessed: false, seen };
}

let photo: Promise<ImageBitmap> | null = null;
export function loadDemo() {
  photo ??= fetch(url).then(response => response.blob()).then(blob => createImageBitmap(blob));
  photo.catch(() => { photo = null; });
  return photo;
}
