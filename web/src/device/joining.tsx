// While the device goes from its own network to another one: the page may lose it, and finds it again.

import { useEffect, useRef, useState } from 'preact/hooks';
import { t } from '../base/i18n';
import { away, config, received, refresh, state } from '../base/store';
import { Button } from '../parts/ui';

/** Seconds that a restart takes at least away from the uptime. */
const RESTART = 2;

/** `again` asks for the password again. */
export function Joining({ name, again }: { name: string; again: () => void }) {
  const before = useRef({ state: state.peek(), time: received.peek() });
  const [failed, setFailed] = useState(false);
  const [arrived, setArrived] = useState(false);
  const { device, configured } = state.value!, host = `http://${config.value?.name ?? 'meter'}.local`;
  const next = configured ? '' : '#setup/first';

  // It answers here again: on the same network as before, or on its own because it could not join this one.
  useEffect(() => {
    const { state: old, time } = before.current;
    if (!old || state.value === old || device.uptime > old.device.uptime + (Date.now() - time) / 1000 - RESTART) return;
    if (device.network?.name !== name) { setFailed(true); return; }
    setArrived(true);
    if (next) location.hash = next;
  }, [state.value]);

  // If it does not answer here, it may do so elsewhere, once this phone is on the other network too. This page may not
  // read what it says there.
  useEffect(() => {
    if (failed || arrived) return;
    away.value = true;
    const timer = setInterval(() => {
      refresh().catch(async () => {
        if (location.origin === host) return;
        await fetch(`${host}/api/state`, { mode: 'no-cors', cache: 'no-store', signal: AbortSignal.timeout(2500) });
        location.href = `${host}/${next}`;
      }).catch(() => { /* not there yet */ });
    }, 3000);
    return () => { away.value = false; clearInterval(timer); };
  }, [failed, arrived]);

  if (arrived) return <p class="good" role="status"><strong>{t`The device is on ${name}.`}</strong></p>;
  if (failed) {
    return <div class="message" role="alert">
      <strong>{device.wifi.refused === name ? t`${name} refuses the password` : t`${name} was not joined`}</strong>
      <p>{device.wifi.refused === name ? t`Capitals and small letters count.` : t`Is it in reach, and at 2.4 GHz? The device keeps trying.`}</p>
      <Button act={again}>{t`Try again`}</Button>
    </div>;
  }
  return <div class="stack joining" role="status">
    <h2 class="busy-text">{t`The device is joining ${name}…`}</h2>
    <ol class="how">
      <li><span>{t`Its “Meter” network goes away. Put this phone or computer back on your Wi-Fi, if it does not do it by itself.`}</span></li>
      <li><span>{t`This page then goes on by itself. If it was closed, open`} <a href={`${host}/${next}`}>{host}</a>.</span></li>
    </ol>
    <p class="soft">{t`If “Meter” comes back after a minute, the network was not joined: join “Meter” again to see why.`}</p>
  </div>;
}
