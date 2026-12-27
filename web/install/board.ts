// The board on the USB cable: what it is, and the firmware written to it.

import type { ESPLoader } from 'esptool-js';

/** Made by `tools/release.py`. */
export interface Release {
  version: string;
  /** By chip, then from the smallest flash. */
  boards: Record<string, Layout[]>;
}

/** What goes where, for a size of the flash. */
interface Layout {
  /** In MB. */
  flash: number;
  parts: { file: string; at: number }[];
  /** Offset and size of what tells which firmware starts. */
  clear: [number, number];
}

export interface Board {
  loader: ESPLoader;
  name: string;
  /** In MB. */
  flash: number;
  /** Null when no firmware suits it. */
  layout: Layout | null;
  /** Whether it has this firmware already, whatever its version: its settings can then stay. */
  ours: boolean;
  /** Of that firmware, when it tells it: those before 0.1.1 do not. */
  version: string | null;
}

const FILES = 'firmware/';
const PARTITIONS = 0x8000;

export async function lastRelease(): Promise<Release> {
  const response = await fetch(`${FILES}release.json`, { cache: 'no-cache' });
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  return response.json();
}

async function file(name: string) {
  // The version is not in the names: an old copy must not come with a new one.
  const response = await fetch(FILES + name, { cache: 'no-cache' });
  if (!response.ok) throw new Error(`${name}: HTTP ${response.status}`);
  return new Uint8Array(await response.arrayBuffer());
}

/** Stops what runs on the board, and looks at what it is. */
export async function connect(port: SerialPort, release: Release): Promise<Board> {
  const { ESPLoader, Transport } = await import('esptool-js');
  const log = (text: string) => console.debug(text);
  const transport = new Transport(port);
  const loader = new ESPLoader({ transport, baudrate: 460800, terminal: { clean() {}, write: log, writeLine: log } });
  try {
    await loader.main();
    const name = loader.chip.CHIP_NAME, chip = name.toLowerCase().replace('-', '');
    const flash = parseInt(await loader.detectFlashSize() ?? '0');
    const layout = release.boards[chip]?.findLast(layout => layout.flash <= flash) ?? null;
    const part = layout?.parts.find(part => part.at === PARTITIONS);
    const table = part && { data: await file(part.file) };
    let ours = false;
    if (table) {
      const wanted = table.data, found = await loader.readFlash(PARTITIONS, wanted.length);
      ours = wanted.every((byte, i) => byte === found[i]);
    }
    const version = ours ? await versionOn(table!.data, (at, size) => loader.readFlash(at, size)).catch(() => null) : null;
    return { loader, name, flash, layout, ours, version };
  } catch (error) {
    await transport.disconnect().catch(() => {});
    throw error;
  }
}

/** Where the firmware writes `MeterWink <version>` in its file: see `firmware/device/src/mark.rs`. */
const MARK = 0x120;
const NAME = 'MeterWink ';

/**
 * The version of the firmware that the board starts. `table` is its partition table, and `read` gives a part of
 * its flash. Null when that firmware does not tell its version.
 */
export async function versionOn(table: Uint8Array, read: (at: number, size: number) => Promise<Uint8Array>): Promise<string | null> {
  const view = new DataView(table.buffer, table.byteOffset, table.byteLength);
  // By subtype: 0 tells which firmware starts, 0x10 and 0x11 are the two places for one.
  const places = new Map<number, number>();
  for (let at = 0; at + 32 <= table.length && view.getUint16(at, true) === 0x50aa; at += 32) {
    const type = table[at + 2]!, subtype = table[at + 3]!;
    if (type === 1 && subtype === 0 || type === 0 && subtype >= 0x10) places.set(subtype, view.getUint32(at + 4, true));
  }
  const choice = places.get(0), first = places.get(0x10), second = places.get(0x11);
  if (first === undefined) return null;
  let place = first;
  if (choice !== undefined && second !== undefined) {
    // Two copies, a sector each. The one with the highest number wins; odd numbers are the first place.
    let last = 0;
    for (const copy of [0, 0x1000]) {
      const entry = await read(choice + copy, 32), fields = new DataView(entry.buffer, entry.byteOffset, 32);
      const number = fields.getUint32(0, true), state = fields.getUint32(24, true);
      // Empty, or a firmware that did not work.
      if (number === 0xffffffff || number === 0 || state === 3 || state === 4) continue;
      if (number > last) last = number;
    }
    if (last && last % 2 === 0) place = second;
  }
  const mark = new TextDecoder().decode(await read(place + MARK, 32));
  if (!mark.startsWith(NAME)) return null;
  const version = mark.slice(NAME.length).split('\0')[0]!;
  return /^[\d.]{1,20}$/.test(version) ? version : null;
}

/** `progress` from 0 to 1, or null while the flash is erased, which does not tell how far it is. */
export async function install({ loader }: Board, { parts, clear: [at, size] }: Layout, erase: boolean, progress: (part: number | null) => void) {
  progress(null);
  // Before touching the board: nothing is lost if one is missing.
  const files = await Promise.all(parts.map(async part => ({ address: part.at, data: await file(part.file) })));
  if (erase) await loader.eraseFlash();
  else files.push({ address: at, data: new Uint8Array(size).fill(0xff) });
  const total = files.reduce((sum, { data }) => sum + data.length, 0);
  await loader.writeFlash({
    fileArray: files, flashMode: 'keep', flashFreq: 'keep', flashSize: 'keep', eraseAll: false, compress: true,
    // The library counts the compressed bytes.
    reportProgress: (index, written, whole) => {
      const before = files.slice(0, index).reduce((sum, { data }) => sum + data.length, 0);
      progress((before + written / whole * files[index]!.data.length) / total);
    },
  });
}

/** Starts the firmware, and frees the port. */
export async function leave({ loader }: Board) {
  await loader.after('hard_reset');
  await loader.transport.disconnect();
}
