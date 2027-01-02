// The device itself: its state, its updates, its energy, what is connected to it.

import { useState } from 'preact/hooks';
import { call, post, put, type State } from '../base/api';
import { average } from '../base/energy';
import { LANGUAGE, duration, inside, t } from '../base/i18n';
import { refresh } from '../base/store';
import { LanguageLine } from '../parts/language';
import { Glance, Line, Lines, Rest, type PartProps } from '../parts/lines';
import { Ask, Button, Dialog, Field, Row, tell } from '../parts/ui';
import { BackupLine, saveBackup } from './care';
import { DemoLine } from './demo';
import { EraseLine } from './erase';
import { PinLine } from './pins';
import { PowerLine, inWatts, isHot, temperatureOf } from './power';
import { UpdateLine } from './update';

/** Why it stopped, for those that have a remedy. The others are for experts. */
const REASONS: Record<string, string> = {
  Brownout: t`Its power supply was too weak. Use one of 5 V and 2 A, with a short cable.`,
  'the main thread was stuck': t`It did not answer any more for 5 minutes.`,
};

/** The pins of the camera, of the lamp and of the card are not the same on all boards. */
function ChooseBoard({ device: { boards, device }, close }: { device: State; close: () => void }) {
  const now = device.board_chosen ? device.board : '', [name, setName] = useState(now);
  return <Dialog close={close}>
    <h2>{t`Which board is it?`}</h2>
    <form class="stack" onSubmit={e => e.preventDefault()}>
      <p>{t`The device finds it by itself with its camera. Only choose one if the camera or the lamp does not work.`}</p>
      <Field label={t`Board`}>
        <select value={name} onChange={e => setName(e.currentTarget.value)}>
          <option value="">{t`The one it finds`}</option>
          {boards.map(board => <option key={board}>{board}</option>)}
        </select>
      </Field>
      <p class="soft">{t`The device restarts. What you connected to its pins must suit this board.`}</p>
      <div class="actions">
        <Button act={close}>{t`Cancel`}</Button>
        <Button kind="main" type="submit" disabled={device.board_chosen && name === now} act={async () => { await put('board', name || null); close(); tell(t`The device is restarting.`); }}>{t`Save and restart`}</Button>
      </div>
    </form>
  </Dialog>;
}

function StateLine({ all }: { all: State }) {
  const [changing, setChanging] = useState(false), { device } = all;
  return <Line id="board" name={t`Board and camera`} warns={!device.camera} value={device.camera ? `${device.board}, ${device.camera}` : t`no camera`}>
    <div>
      <Row label={t`Board`} text={device.board_chosen ? t`${device.board}, chosen by you` : device.board}><Button act={() => setChanging(true)} aria-label={t`Change the board`}>{t`Change`}</Button></Row>
      <Row label={t`Camera`}>{device.camera ?? t`not found`}</Row>
      <Row label={t`Version`}>{all.version}</Row>
      <Row label={t`Time`}>{all.time ? new Date(all.time * 1000).toLocaleString(LANGUAGE) : t`not set yet`}</Row>
      <Row label={t`Licences`}><a href="/licences.txt" target="_blank">{t`See the list`}</a></Row>
    </div>
    {changing && <ChooseBoard device={all} close={() => setChanging(false)} />}
  </Line>;
}

export function BoardPart({ device: all, settings }: PartProps) {
  const [asking, setAsking] = useState(false), { device, previous } = all, temperature = temperatureOf(all);
  const names = { demo: t`Demonstration`, erase: t`Erase everything` };
  return <>
    {!device.camera && <div class="message">
      <h2>{t`The camera does not answer`}</h2>
      <p>{t`Unplug the device, and push the ribbon of the camera all the way in. If the board is not the one shown here, choose it.`}</p>
    </div>}
    {device.crash && <div class="message">
      <h2>{t`The device stopped by itself, then restarted.`}</h2>
      <p>{REASONS[device.crash.reason] ?? device.crash.reason}</p>
      <div class="actions">
        {device.crash.report && <a class="button strong" href="/api/crash" download="crash.elf">{t`Technical report`}</a>}
        <Button act={async () => { await call('DELETE', 'crash'); await refresh(); }}>{t`Seen`}</Button>
      </div>
    </div>}
    <Glance facts={[
      [duration(device.uptime), t`switched on`], ...temperature ? [[temperature, t`temperature`] as [string, string]] : [],
      [inWatts(average(all, settings).total), t`power`], [t`${Math.round(device.free_memory / 1024)} KB`, t`free memory`],
    ]}>
      <a class="button" href="#device/activity">{t`Activity`}</a>
      <a class="button" href="#device/log">{t`Log`}</a>
      <Button act={() => setAsking(true)}>{t`Restart`}</Button>
    </Glance>
    <Lines>
      <UpdateLine device={all} settings={settings} />
      <LanguageLine language={settings.language} />
      <PowerLine device={all} settings={settings} />
      <PinLine pins={settings.pins} state={all} />
      <BackupLine state={all} name={settings.name} />
      <StateLine all={all} />
      <Rest names={names}>
        <DemoLine name={names.demo} device={all} />
        <EraseLine name={names.erase} save={() => saveBackup(settings.name, previous)} />
      </Rest>
    </Lines>
    {asking && <Ask title={t`Restart the device?`} yes={t`Restart`} close={() => setAsking(false)} act={async () => { await post('restart'); tell(t`The device is restarting.`); }}>
      <p class="soft">{t`The settings and the value are kept.`}</p>
    </Ask>}
  </>;
}

/** What the menu says of it. */
export const boardState = ({ device: all, settings }: PartProps) => {
  const { device, update, pins } = all;
  return !device.camera ? t`no camera` : device.crash ? t`it stopped` : pins.some(pin => pin.failure) ? t`a connection does not work` : isHot(all) ? t`too hot`
    : device.speed < settings.power.speed ? t`held at ${device.speed} MHz` : all.demo ? inside(t`Demonstration`) : update.found ? t`${update.found} available` : t`on for ${duration(device.uptime)}`;
};
export const boardFails = ({ device: all, settings }: PartProps) =>
  !all.device.camera || !!all.device.crash || all.pins.some(pin => pin.failure) || isHot(all) || all.device.speed < settings.power.speed;
