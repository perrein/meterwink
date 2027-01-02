// Starting again from nothing.

import { useEffect, useState } from 'preact/hooks';
import { get, post, type State } from '../base/api';
import { t } from '../base/i18n';
import { away, forgetKept } from '../base/store';
import { Line } from '../parts/lines';
import { Button, Dialog, Toggle } from '../parts/ui';

/** Waits until the device is there again, as new, then opens it as if for the first time. */
async function begin() {
  for (;;) {
    await new Promise(done => setTimeout(done, 1500));
    const state = await get<State>('state').catch(() => null);
    if (state && !state.configured && state.reference === null) break;
  }
  forgetKept();
  location.hash = '';
  location.reload();
}

export function EraseLine({ name, save }: { name: string; save: () => Promise<unknown> }) {
  const [asking, setAsking] = useState(false);
  const [keep, setKeep] = useState(true);
  const [erased, setErased] = useState(false);
  useEffect(() => {
    if (!erased) return;
    away.value = true;
    void begin();
    return () => { away.value = false; };
  }, [erased]);
  const erase = async () => { await post('reset', { keep_wifi: keep }); setErased(true); };
  return <Line id="erase" name={name} help={t`To give the device to someone, or to put it in front of another meter.`}>
    <div class="actions"><Button kind="danger" act={() => setAsking(true)}>{t`Erase everything`}</Button></div>
    {asking && <Dialog close={() => setAsking(false)}>
      {erased ? <div class="stack" role="status">
        <h2 class="busy-text">{t`The device is restarting.`}</h2>
        <p>{keep ? t`This page opens the first setup in a moment.` : t`Join its “Meter” network with your phone: the first setup opens by itself, or at http://192.168.71.1`}</p>
      </div> : <>
        <h2>{t`Erase everything?`}</h2>
        <p>{t`The settings, the value, the history, the photo and the added models are lost. Home Assistant forgets the meter. The memory card stays as it is.`}</p>
        <div><Toggle label={t`Keep the Wi-Fi`} text={t`The networks and their passwords`} value={keep} set={setKeep} /></div>
        <Button act={save}>{t`Save a backup first`}</Button>
        <div class="actions">
          <Button act={() => setAsking(false)}>{t`Cancel`}</Button>
          <Button kind="danger" act={erase}>{t`Erase everything`}</Button>
        </div>
      </>}
    </Dialog>}
  </Line>;
}
