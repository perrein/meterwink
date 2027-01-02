// The address of the device on its network, when it must always be the same.

import { useState } from 'preact/hooks';
import { put, type Addressing, type State } from '../base/api';
import { t } from '../base/i18n';
import { config } from '../base/store';
import { useUnsaved } from '../parts/form';
import { Line } from '../parts/lines';
import { Ask, Button, Field } from '../parts/ui';

/** Waits until the device answers at another address, which this page may not read, then goes there. */
async function follow(address: string) {
  for (;;) {
    await new Promise(done => setTimeout(done, 3000));
    try {
      await fetch(`http://${address}/api/state`, { mode: 'no-cors', cache: 'no-store', signal: AbortSignal.timeout(4000) });
      location.href = `http://${address}/#device/network`;
      return;
    } catch { /* not there yet */ }
  }
}

function Form({ current, fixed }: { current: Addressing; fixed: boolean }) {
  const [form, setForm] = useState(current), [asking, setAsking] = useState(false);
  /** Where the device goes, or nothing when the router chooses. */
  const [moving, setMoving] = useState<string | null>(null);
  const save = async () => { await put('address', form); setMoving(form.address); void follow(form.address); };
  const changed = JSON.stringify(form) !== JSON.stringify(current);
  useUnsaved(changed && moving === null, save);
  if (moving !== null) {
    const host = `http://${config.value?.name ?? 'meter'}.local`;
    return <p class="message">
      <strong>{t`The device is restarting.`}</strong>
      <span>{moving ? <>{t`This page will open at`} <a href={`http://${moving}/#device/network`}>http://{moving}</a>{t`. If nobody opens it within 5 minutes, the device goes back to an automatic address.`}</>
        : <>{t`Its address may change. Then open`} <a href={host}>{host}</a></>}</span>
    </p>;
  }
  const field = (label: string, key: keyof Addressing) => <Field label={label}>
    <input value={form[key]} inputMode="decimal" maxLength={15} autocomplete="off"
      onInput={e => { const value = e.currentTarget.value.trim(); setForm(form => ({ ...form, [key]: value })); }} />
  </Field>;
  return <form class="stack" onSubmit={e => e.preventDefault()}>
    <div class="pair">{field(t`Address`, 'address')}{field(t`Mask`, 'mask')}</div>
    <div class="pair">{field(t`Router`, 'gateway')}{field(t`DNS server`, 'dns')}</div>
    <div class="actions">
      <Button kind="main" type="submit" disabled={fixed && !changed} act={save}>{t`Save and restart`}</Button>
      {changed && <Button act={() => setForm(current)}>{t`Cancel`}</Button>}
      {fixed && <Button act={() => setAsking(true)}>{t`Back to an automatic address`}</Button>}
    </div>
    {asking && <Ask title={t`Back to an automatic address?`} yes={t`Save and restart`} close={() => setAsking(false)} act={async () => { await put('address', null); setMoving(''); }}>
      <p>{t`The router chooses the address.`}</p>
    </Ask>}
  </form>;
}

export const AddressLine = ({ name, device: { address, addressing, fixed_address: fixed } }: { name: string; device: State['device'] }) =>
  <Line id="address" name={name} value={fixed ? address : t`given by the router`}
    help={t`Choose one that the router does not give to other devices. If nobody opens the new one within 5 minutes, the one before comes back.`}>
    {addressing ? <Form current={addressing} fixed={fixed} /> : <p class="soft">{t`The device first has to be on a network.`}</p>}
  </Line>;
