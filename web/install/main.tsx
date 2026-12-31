// The page that installs the firmware over USB.

// First: the other modules translate their texts as soon as they load.
import './texts';
import '../src/style/index.css';
import './install.css';

import { render } from 'preact';
import { useEffect, useState } from 'preact/hooks';
import logo from '../../logo/logo-dark.svg';
import type { Network } from '../src/base/api';
import { Reach, byStrength, strength } from '../src/parts/reach';
import { Bend, Thread } from '../src/parts/flow';
import { CHOSEN, CODE, keepLanguage, t } from '../src/base/i18n';
import { LanguageMenu } from '../src/parts/language';
import { Button, Dialog, Field, Icon, More, Notice, Row, Words } from '../src/parts/ui';
import { connect, install, lastRelease, leave, type Board, type Release } from './board';
import { Buy } from './shop';
import { Talk } from './talk';

type Step =
  | { at: 'cable'; failed?: string }
  | { at: 'looking' }
  | { at: 'board'; board: Board; port: SerialPort }
  | { at: 'installing'; part: number | null }
  | { at: 'starting' }
  /** `on`: the open network that it found by itself. */
  | { at: 'wifi'; talk: Talk; networks: Network[]; on: string | null; failed: string | null }
  | { at: 'joining'; name: string }
  /** Without an address, the device only has its own network. */
  | { at: 'done'; address: string | null }
  | { at: 'stopped'; detail: string };

/** Of the device on its own network. */
const OWN = 'http://192.168.71.1';
/** A new board first prepares its memory, then looks for networks. */
const PATIENCE = 90000;

const textOf = (error: unknown) => error instanceof Error ? error.message : String(error);

function Panel({ release }: { release: Release | null | undefined }) {
  const [step, go] = useState<Step>({ at: 'cable' });
  const [erasing, setErasing] = useState(false);
  // Closing the page in the middle would leave half a firmware.
  useEffect(() => {
    if (step.at !== 'installing') return;
    const ask = (e: Event) => e.preventDefault();
    addEventListener('beforeunload', ask);
    return () => removeEventListener('beforeunload', ask);
  }, [step.at]);

  const choose = async () => {
    let port;
    // Nothing was chosen.
    try { port = await navigator.serial.requestPort(); } catch { return; }
    go({ at: 'looking' });
    try { go({ at: 'board', board: await connect(port, release!), port }); } catch (error) { go({ at: 'cable', failed: textOf(error) }); }
  };

  const write = async (board: Board, port: SerialPort, erase: boolean) => {
    setErasing(false);
    try {
      await install(board, board.layout!, erase, part => go({ at: 'installing', part }));
    } catch (error) {
      await board.loader.transport.disconnect().catch(() => {});
      go({ at: 'stopped', detail: textOf(error) });
      return;
    }
    await begin(board, port);
  };

  /** Starts the firmware, then goes on with its Wi-Fi, even if it has one with `wifi`. */
  const begin = async (board: Board, port: SerialPort, wifi = false) => {
    go({ at: 'starting' });
    const talk = new Talk(port);
    try {
      await leave(board);
      await talk.open();
      const state = await talk.state(({ device }) => device.network !== null || device.wifi.own, PATIENCE);
      if (!state) throw new Error('no answer');
      // A firmware from before the languages does not answer.
      if (CHOSEN) await talk.language(CODE);
      const { network, wifi: { chosen }, address } = state.device;
      if (network && chosen && !wifi) return finish(talk, address);
      await search(talk, network?.name ?? null, null);
    } catch {
      // The board may not talk through this cable. Its own network is always there.
      await finish(talk, null);
    }
  };

  const search = async (talk: Talk, on: string | null, failed: string | null) => {
    const networks = await talk.networks() ?? await talk.networks() ?? [];
    go({ at: 'wifi', talk, networks, on, failed });
  };

  const join = async (talk: Talk, name: string, password: string) => {
    go({ at: 'joining', name });
    try {
      const before = await talk.state(() => true, PATIENCE);
      await talk.join(name, password);
      // It starts again, and tries this network first.
      const state = await talk.state(({ live, device }) => live !== before?.live && (device.network !== null || device.wifi.own), PATIENCE);
      if (state?.device.network?.name === name) return finish(talk, state.device.address);
      go({ at: 'starting' });
      await search(talk, state?.device.network?.name ?? null, name);
    } catch {
      await finish(talk, null);
    }
  };

  const finish = async (talk: Talk, address: string | null) => {
    await talk.close();
    go({ at: 'done', address });
  };
  const again = () => go({ at: 'cable' });

  switch (step.at) {
    case 'cable': return <>
      {step.failed && <p class="message"><strong>{t`The board did not answer`}</strong>{t`Close the other programs that use it. Then hold its BOOT button, and try again.`}<small>{step.failed}</small></p>}
      <h2>{t`Connect the board`}</h2>
      {!('serial' in navigator) ? <p class="message"><strong>{t`This browser cannot reach USB`}</strong>{t`Open this page in Chrome, Edge or Opera, on a computer.`}</p>
        : release === null ? <p class="message"><strong>{t`The firmware is not on this page yet`}</strong>{t`Come back once the first version is out.`}</p> : <>
        <p>{t`With a USB cable that also carries data.`}</p>
        <div class="actions"><Button kind="main" act={choose} disabled={!release}>{step.failed ? t`Try again` : t`Choose the board`}</Button></div>
        <More title={t`The board is not in the list`}>
          <ul class="advice">
            <li>{t`Try another cable: many only charge.`}</li>
            <li>{t`If the board has two USB connectors, use the one marked UART, COM or TTL.`}</li>
            <li>{t`On Windows and Mac, the CH340 chip may need its driver.`}</li>
            <li>{t`An ESP32-CAM has no USB: put it on its ESP32-CAM-MB base.`}</li>
          </ul>
        </More>
      </>}
    </>;

    case 'looking': return <Waiting text={t`Looking at the board…`} />;

    case 'board': {
      const { board, port } = step, { version } = release!;
      return <>
        <h2>{t`Your board`}</h2>
        <div>
          <Row label={board.name}>{t`${board.flash} MB`}</Row>
          <Row label={t`On it now`}>{!board.ours ? t`something else` : board.version ? `MeterWink ${board.version}` : 'MeterWink'}</Row>
        </div>
        {!board.layout ? <>
          <p class="message"><strong>{t`This board cannot run it`}</strong>{t`It needs an ESP32-S3 with 8 or 16 MB of flash, or an ESP32-CAM.`}</p>
          <div class="actions"><Button act={async () => { await leave(board).catch(() => {}); again(); }}>{t`Choose another board`}</Button></div>
        </> : board.ours ? <>
          <p>{t`The settings, the value and the history stay.`}</p>
          <div class="actions"><Button kind="main" act={() => write(board, port, false)}>{t`Update to version ${version}`}</Button></div>
          <More title={t`Other choices`}>
            <div class="actions">
              <Button act={() => begin(board, port, true)}>{t`Only choose the Wi-Fi`}</Button>
              <Button act={() => setErasing(true)}>{t`Erase everything and install`}</Button>
            </div>
          </More>
        </> : <>
          <p>{t`All that is on the board will be erased.`}</p>
          <div class="actions"><Button kind="main" act={() => write(board, port, true)}>{t`Install version ${version}`}</Button></div>
        </>}
        {erasing && <Dialog close={() => setErasing(false)}>
          <h2>{t`Erase the settings and the history?`}</h2>
          <p>{t`The board then starts as a new one. This cannot be undone.`}</p>
          <div class="actions">
            <Button act={() => setErasing(false)}>{t`Cancel`}</Button>
            <Button kind="danger" act={() => write(board, port, true)}>{t`Erase everything and install`}</Button>
          </div>
        </Dialog>}
      </>;
    }

    case 'installing': return <>
      <h2>{t`Installing`}</h2>
      <p class="percent">{step.part === null ? '…' : `${Math.round(step.part * 100)}\u00a0%`}</p>
      <div class="progress"><i style={{ transform: `scaleX(${step.part ?? 0})` }} /></div>
      <p role="status" class={step.part === null ? 'busy-text' : undefined}>{step.part === null ? t`Preparing the memory…` : t`Leave the cable in.`}</p>
    </>;

    case 'stopped': return <>
      <p class="message"><strong>{t`The installation stopped`}</strong>{t`Nothing is broken: connect the board again and start over.`}<small>{step.detail}</small></p>
      <div class="actions"><Button kind="main" act={again}>{t`Try again`}</Button></div>
    </>;

    case 'starting': return <Waiting text={t`The board is starting…`} />;
    case 'joining': return <Waiting text={t`The board is joining ${step.name}…`} />;

    case 'wifi': {
      const { talk, networks, on, failed } = step;
      return <>
        <h2>{t`Choose your Wi-Fi`}</h2>
        {failed && <p class="message"><strong>{t`${failed} did not work`}</strong>{t`Check the password and try again.`}</p>}
        <p>{on ? t`It is on ${on}. Which one do you want to use?` : t`The board only sees 2.4 GHz networks.`}</p>
        <Networks networks={networks} join={(name, password) => join(talk, name, password)} />
        <div class="actions">
          <Button act={async () => { go({ at: 'starting' }); await search(talk, on, null).catch(() => finish(talk, null)); }}>{t`Search again`}</Button>
          <Button act={() => finish(talk, null)}>{t`Continue without Wi-Fi`}</Button>
        </div>
      </>;
    }

    case 'done': return <>
      <h2>{step.address ? t`It is ready` : t`One last step`}</h2>
      {step.address ? <>
        <p>{t`Its address is ${step.address}, or meter.local.`} {t`This computer has to be on the same network.`}</p>
        <div class="actions"><a class="button main" href={`http://${step.address}`} target="_blank" rel="noreferrer">{t`Open the device`}</a></div>
      </> : <p>{t`With a phone or a computer, join the Wi-Fi network “Meter”, then open ${OWN}.`}</p>}
      <p>{t`You can pull the cable out and put the board in front of the meter, with any USB charger.`}</p>
      <div class="actions"><Button act={again}>{t`Install another board`}</Button></div>
    </>;
  }
}

const Waiting = ({ text }: { text: string }) => <div role="status"><h2 class="busy-text">{text}</h2></div>;

function Networks({ networks, join }: { networks: Network[]; join: (name: string, password: string) => void }) {
  const [chosen, setChosen] = useState<Network | null>(null);
  const [password, setPassword] = useState('');
  const go = async ({ name, secured }: Network) => {
    // Without it, an empty one would replace the one that the board knows.
    if (secured && !password) throw new Error(t`Type the password of this network.`);
    if (password && password.length < 8) throw new Error(t`A Wi-Fi password has at least 8 characters.`);
    join(name, password);
  };
  return <ul class="networks">{byStrength(networks).map(network => <li key={network.name}>
    <button type="button" aria-expanded={chosen === network} onClick={() => { setChosen(network); setPassword(''); }}>
      <Reach signal={network.signal} /><strong>{network.name}</strong><span>{strength(network.signal)}</span><Icon name={network.secured ? 'lock' : 'next'} />
    </button>
    {chosen === network && <form class="stack" onSubmit={e => e.preventDefault()}>
      {network.secured && <Field label={t`Password`}>
        <input type="password" autofocus value={password} maxLength={63} autocomplete="off" onInput={e => setPassword(e.currentTarget.value)} />
      </Field>}
      <Button kind="main" type="submit" act={() => go(network)}>{t`Join ${network.name}`}</Button>
    </form>}
  </li>)}</ul>;
}

function Page() {
  // Undefined while it loads, null when there is none.
  const [release, setRelease] = useState<Release | null>();
  useEffect(() => { lastRelease().then(setRelease, () => setRelease(null)); }, []);
  const steps = [
    [t`Install`, t`The board gets its firmware in about a minute.`],
    [t`Wi-Fi`, t`You choose your network here, still through the cable.`],
    [t`Set up`, t`The page of the device then opens, to frame your meter.`],
  ];
  return <main class="install">
    <section class="stage first">
      <div class="day">
        <div class="says-first">
          <div class="between"><img class="logo" src={logo} alt="MeterWink" width={337} height={64} /><LanguageMenu set={keepLanguage} /></div>
          <h1><Words text={t`Install the meter reader`} /></h1>
          <p>{t`On an ESP32 board with a camera, with a USB cable and this page. Nothing to download.`}</p>
        </div>
        <Thread />
        <div class="next">
          <h2>{t`Three steps`}</h2>
          <ol>{steps.map(([name, text]) => <li key={name}><strong>{name}</strong><p>{text}</p></li>)}</ol>
        </div>
      </div>
      <div class="pool">
        <Panel release={release} />
        {release && <p class="version">{t`Version ${release.version}`} <a href="firmware/licences.txt" target="_blank">{t`Licences`}</a></p>}
      </div>
      <Bend />
    </section>
    <section class="needs">
      <h2>{t`What you need`}</h2>
      <div class="needed">
        <div><h3>{t`ESP32-S3 with a camera`}</h3><p>{t`The recommended one: reads in 4 seconds. Take “N16R8” or “N8R8”, often sold as “ESP32-S3 WROOM CAM”.`}</p>
          <Buy name="GOOUUU ESP32-S3-CAM" search="ESP32-S3-CAM N16R8 OV3660" product="B0H3T94MJF" />
          <Buy name="Freenove ESP32-S3-WROOM" search="Freenove ESP32-S3-WROOM CAM" /></div>
        <div><h3>{t`AI-Thinker ESP32-CAM`}</h3><p>{t`Cheaper, and slower.`} {t`Take it with its ESP32-CAM-MB base, which has the USB socket.`}</p>
          <Buy name="ESP32-CAM" search="ESP32-CAM ESP32-CAM-MB OV2640" /></div>
        <div><h3>{t`A USB cable and a power supply`}</h3><p>{t`The cable must carry data: some only charge. Any 5 V USB power supply then feeds the board near the meter.`}</p>
          <Buy name={t`USB cable`} search={t`USB C data cable`} />
          <Buy name={t`Power supply`} search={t`USB power supply 5V 2A`} /></div>
        <div><h3>{t`A microSD card, if you want to keep the photos`}</h3><p>{t`32 GB is enough. MeterWink works very well without it.`}</p>
          <Buy name={t`microSD card`} search={t`microSD card 32 GB`} /></div>
        <div><h3>{t`Other boards`}</h3><p>{t`XIAO ESP32S3 Sense, M5Stack Unit CamS3, DFRobot AI CAM, Waveshare ESP32-S3-ETH, Freenove ESP32-WROVER CAM, ESP-EYE and M5Stack Camera: the device recognizes them by itself.`}</p></div>
        <div><h3>{t`Afterwards, no cable`}</h3><p>{t`The device finds the next versions by itself, and installs them from its page.`}</p></div>
      </div>
      <p class="soft">{t`As an Amazon Associate I earn from qualifying purchases.`}</p>
    </section>
    <Notice />
  </main>;
}

document.documentElement.lang = CODE;
document.title = 'MeterWink';
render(<Page />, document.body);
