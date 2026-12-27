// Made-up values, to see the pages as they are after a month of readings.

import { call, get, put, type History, type State } from '../base/api';
import { t } from '../base/i18n';
import { history, readNow, refresh } from '../base/store';
import { Button, Row, Toggle, tell } from '../parts/ui';

// In thousandths of the unit: litres of water.
const WEEKDAY = [0, 0, 0, 0, 0, 0, 12, 62, 31, 5, 2, 9, 38, 14, 4, 3, 5, 12, 34, 26, 12, 4, 2, 0];
const WEEKEND = [0, 0, 0, 0, 0, 0, 0, 6, 18, 42, 48, 30, 26, 32, 14, 10, 8, 14, 22, 26, 20, 9, 3, 0];
const HOUR = 3600000, WEEK = 168;

/** What each hour of a week uses, from the Thursday of 1970 at midnight in London, for the hours of here. */
function week() {
  const start = Math.floor(Date.now() / (WEEK * HOUR)) * WEEK;
  return Uint16Array.from({ length: WEEK }, (_, i) => {
    const time = new Date((start + i) * HOUR);
    return ([0, 6].includes(time.getDay()) ? WEEKEND : WEEKDAY)[time.getHours()]!;
  });
}

const reload = async () => { history.value = await get<History>('history'); await refresh(); await readNow(); };
/** The device reads the meter again, and not a photo that was given to it. */
export const backToCamera = async () => { await call('DELETE', 'test.jpg'); await refresh(); await readNow(); };
export const stopDemo = async () => { await call('DELETE', 'demo'); await reload(); };

const SEND = t`Send it to Home Assistant too`;

export function DemoPane({ device }: { device: State }) {
  return <section>
    <p class="soft">{t`The photo of another meter replaces yours, and five weeks of made-up use lead to the value it shows. Your own frames, value and history are put aside, and come back at the end, as the camera does. Nothing made up is sent elsewhere, except to Home Assistant if you ask for it.`}</p>
    <div class="actions">{device.demo ? <Button kind="main" act={stopDemo}>{t`Stop the demonstration`}</Button>
      : <Button kind="main" disabled={!device.configured} act={async () => { await call('PUT', 'demo', new Blob([week()])); await reload(); }}>{t`Start the demonstration`}</Button>}
    </div>
    {device.demo && (device.mqtt === 'off' ? <Row label={SEND} text={t`It is not connected.`}><a class="button" href="#device/mqtt">{t`Connect`}</a></Row>
      : <Toggle label={SEND} text={t`Only to one for tests: the made-up values stay in its history.`} value={device.demo_sent}
        set={sent => { void put('demo/sent', sent).then(refresh).catch(error => tell(error.message)); }} />)}
  </section>;
}
