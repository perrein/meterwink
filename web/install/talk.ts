// Talks to the firmware through the cable, once it runs: see `firmware/device/src/console.rs`.

import type { Network, State } from '../src/base/api';

const wait = (time: number) => new Promise<void>(done => setTimeout(done, time));

export class Talk {
  private answer: ((status: number, path: string, body: string) => void) | null = null;
  private reader: ReadableStreamDefaultReader<Uint8Array> | null = null;
  private listening: Promise<void> | null = null;

  constructor(private port: SerialPort) {}

  async open() {
    await this.port.open({ baudRate: 115200, bufferSize: 16384 });
    this.listening = this.listen();
    // Opening the port may have moved these lines, which reset the chip and keep it in its bootloader. This always
    // starts the firmware.
    await this.port.setSignals({ dataTerminalReady: false, requestToSend: true });
    await wait(100);
    await this.port.setSignals({ dataTerminalReady: false, requestToSend: false });
  }

  private async listen() {
    const decoder = new TextDecoder();
    let text = '';
    this.reader = this.port.readable!.getReader();
    try {
      for (;;) {
        const { value, done } = await this.reader.read();
        if (done) return;
        text += decoder.decode(value, { stream: true });
        const lines = text.split('\n');
        text = lines.pop()!;
        for (const line of lines) {
          const found = /^@(\d+) (\S+) (.*)/.exec(line);
          if (found) this.answer?.(Number(found[1]), found[2]!, found[3]!.trim());
        }
      }
    } catch { /* The cable was pulled out: the requests get no answer. */ } finally {
      this.reader.releaseLock();
      this.reader = null;
    }
  }

  /** Null without an answer in time: the board may be starting. */
  private async ask(method: string, path: string, time: number, content?: unknown) {
    const answered = new Promise<{ status: number; body: string } | null>(done => {
      // Another one may be late, from a request that nobody waits for any more.
      this.answer = (status, answered, body) => { if (answered === path) done({ status, body }); };
      setTimeout(() => done(null), time);
    });
    const writer = this.port.writable!.getWriter();
    // The first end of line closes what the board may have received while it started.
    try { await writer.write(new TextEncoder().encode(`\n${method} ${path} ${content === undefined ? '' : JSON.stringify(content)}\n`)); } finally { writer.releaseLock(); }
    const answer = await answered;
    this.answer = null;
    if (!answer) return null;
    let body;
    try { body = JSON.parse(answer.body); } catch { return null; }
    if (answer.status !== 200) throw new Error(body.detail ?? `HTTP ${answer.status}`);
    return body;
  }

  /** Waits for the state to be as wanted. Null after `time`. */
  async state(wanted: (state: State) => boolean, time: number): Promise<State | null> {
    const end = Date.now() + time;
    while (Date.now() < end) {
      const state: State | null = await this.ask('GET', '/api/state', 4000);
      if (state && wanted(state)) return state;
      await wait(1000);
    }
    return null;
  }

  networks(): Promise<Network[] | null> {
    return this.ask('GET', '/api/networks', 20000);
  }

  join(name: string, password: string) {
    return this.ask('PUT', '/api/network', 10000, { name, password });
  }

  /** Of the pages of the device. */
  language(code: string) {
    return this.ask('PUT', '/api/language', 4000, code);
  }

  async close() {
    await this.reader?.cancel().catch(() => {});
    await this.listening;
    await this.port.close().catch(() => {});
  }
}
