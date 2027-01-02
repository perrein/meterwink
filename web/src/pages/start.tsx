// The very first page: a device without a network.

import { useState } from 'preact/hooks';
import { Bend, Thread } from '../parts/flow';
import { t } from '../base/i18n';
import { DeviceLanguage } from '../parts/language';
import { STEPS } from './meter';
import { state } from '../base/store';
import { Brand, Words } from '../parts/ui';
import { Search } from '../device/wifi';

export function StartPage() {
  const refused = state.value?.device.wifi.refused;
  const [trying, setTrying] = useState(false);
  return <section class="stage first">
    <div class="day">
      <div class="says-first">
        <div class="between"><Brand /><DeviceLanguage /></div>
        <h1><Words text={t`First, the Wi-Fi`} /></h1>
        <p>{t`Choose your network. Then a photo of the meter is enough to start counting.`}</p>
      </div>
      <Thread />
      <div class="next">
        <h2>{t`Then two minutes are enough`}</h2>
        <ol>{STEPS.map(([name, text]) => <li key={name}><strong>{name}</strong><p>{text}</p></li>)}</ol>
      </div>
    </div>
    <div class="pool">
      {!trying && <h2>{t`Networks around the device`}</h2>}
      {refused && !trying && <p class="message"><strong>{t`${refused} refuses the password`}</strong>{t`Choose this network again and type its password.`}</p>}
      <Search trying={setTrying} />
      {!trying && <a href="#device/network/alone">{t`Go on without Wi-Fi`}</a>}
    </div>
    <Bend />
  </section>;
}
