// How much power the device takes. No board of this kind can measure it: this is worked out from what the makers of
// the parts tell, from what others measured, and from how long the device works. The power adapter wastes some more.

import type { Config, State } from './api';

/** In volts. The boards waste what is above the 3.3 V of their parts: the current is the same on both sides. */
const SUPPLY = 5;

/** In mA. */
interface Chip {
  /** By speed in MHz: with nothing to do, and with both cores at work. */
  idle: Record<number, number>; busy: Record<number, number>;
  /** The radio, when it listens all the time, and when it rests between two messages of the router. */
  wifi: number; resting: number;
  /** The lamp of the board, at its brightest. */
  lamp: number;
}

/**
 * From the datasheets of the chips. What they take at rest with the Wi-Fi comes from what Espressif measured in a box
 * without other networks ("Low Power Mode in Wi-Fi Scenarios"): 40.1 mA at 160 MHz for the ESP32-S3, 31.1 for the ESP32.
 */
const CHIPS: Record<'esp32' | 'esp32s3', Chip> = {
  // Datasheet 2.2, tables 5-7 and 5-9. Lamp: a WS2812, three times 12 mA.
  esp32s3: { idle: { 80: 22, 160: 32.6, 240: 38 }, busy: { 80: 42, 160: 67, 240: 92 }, wifi: 66, resting: 7.5, lamp: 36 },
  // Datasheet 5.3, tables 4-2 and 5-4. Lamp: what its maker measured, 310 mA instead of 180.
  esp32: { idle: { 80: 20, 160: 27, 240: 30 }, busy: { 80: 31, 160: 44, 240: 68 }, wifi: 75, resting: 4.1, lamp: 130 },
};
/** Of a camera that films, in mA: 140 mW, 98 mA and 88 mA (640 x 480) in their datasheets. It takes nearly nothing at rest. */
const CAMERAS: Record<string, number> = { OV2640: 42, OV3660: 98, OV5640: 88 };
const OTHER_CAMERA = 60;
/**
 * The memory, the regulator, the USB chip and the small lights, in mA. No datasheet tells it. The smallest board was
 * measured by its maker: 44 mA in all at rest, where this gives 43. With a camera that always films, an ESP32-CAM
 * was measured at about 100 mA, where this gives 93.
 */
const BOARDS: Record<string, number> = { 'XIAO ESP32S3 Sense': 3, 'ESP32-CAM': 20 };
const OTHER_BOARD = 15;
/** The slowest speed, in MHz. */
const REST = 80;
/** Of a reading that the device has not done yet, in milliseconds at full speed. */
const USUAL = 8000;
const FULL = 240;
/** How far from the truth this may be: the boards differ. Much less once the user has measured theirs. */
const DOUBT = .25, MEASURED = .1;
export const range = (watts: number, { board }: Config['power']): [number, number] =>
  [-1, 1].map(way => watts * (1 + way * (board ? MEASURED : DOUBT))) as [number, number];

/** In watts. */
export interface Energy { chip: number; wifi: number; camera: number; others: number; total: number }

const watts = (current: number) => current * SUPPLY / 1000;
const chipOf = (device: State['device']) => CHIPS[device.chip === 'esp32' ? 'esp32' : 'esp32s3'];

/** With some routers, the Wi-Fi never rests. */
const resting = ({ wifi }: State['device'], chip: Chip, power: Config['power']) => ({
  idle: chip.idle[power.rest ? REST : power.speed]!, wifi: power.wifi_rest && !wifi.restless ? chip.resting : chip.wifi,
});

function energy({ device }: State, power: Config['power'], lamp: number, busy: number, filming: number): Energy {
  const chip = chipOf(device), { idle, wifi } = resting(device, chip, power);
  const parts = {
    chip: watts(idle + (chip.busy[power.speed]! - idle) * busy),
    wifi: watts(wifi),
    camera: watts(((device.camera ? CAMERAS[device.camera] ?? OTHER_CAMERA : 0) + chip.lamp * lamp) * filming),
    others: watts(power.board || (BOARDS[device.board] ?? OTHER_BOARD)),
  };
  return { ...parts, total: parts.chip + parts.wifi + parts.camera + parts.others };
}

/** What the board takes besides the chip and the Wi-Fi, in mA, from the watts that a USB meter shows between two readings. */
export function boardOf({ device }: State, power: Config['power'], shown: number) {
  const { idle, wifi } = resting(device, chipOf(device), power);
  return Math.max(1, Math.round(shown * 1000 / SUPPLY - idle - wifi));
}

const lampOf = ({ device }: State, { camera }: Config) => device.lamp && camera.board_lamp ? camera.lamp / 100 : 0;

/** How much of the time the device reads, from 0 to 1. */
export function atWork(state: State, { interval, power }: Pick<Config, 'interval' | 'power'>) {
  // Only the photo takes the same time at any speed: 5.2 s for the digits at 240 MHz were 7.7 s at 160 MHz.
  const slower = state.steps_speed / power.speed;
  const time = state.steps.reduce((sum, [name, time]) => sum + time * (name === 'photo' ? 1 : slower), 0) || USUAL * FULL / power.speed;
  return interval ? Math.min(1, time / (interval * 60_000)) : 0;
}

/** On average over a day, with these settings of the chip. */
export function average(state: State, config: Config, power = config.power): Energy {
  const part = atWork(state, { interval: config.interval, power });
  return energy(state, power, lampOf(state, config), part, part);
}

/** At this moment, with a page open: the Wi-Fi does not rest. `load`: how busy the cores are, from 0 to 1. */
export const present = (state: State, config: Config, load: number) =>
  energy(state, { ...config.power, speed: state.device.speed, wifi_rest: false }, lampOf(state, config), load, state.reading ? 1 : 0);

/** In kWh. */
export const yearly = (watts: number) => watts * 8.766;
