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
    const table = layout?.parts.find(part => part.at === PARTITIONS);
    let ours = false;
    if (table) {
      const wanted = await file(table.file), found = await loader.readFlash(PARTITIONS, wanted.length);
      ours = wanted.every((byte, i) => byte === found[i]);
    }
    return { loader, name, flash, layout, ours };
  } catch (error) {
    await transport.disconnect().catch(() => {});
    throw error;
  }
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
