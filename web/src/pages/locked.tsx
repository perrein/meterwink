// A device that was set up, on a network that its owner did not choose: only a network can be given to it.

import { useState } from 'preact/hooks';
import { Bend, Thread } from '../parts/flow';
import { t } from '../base/i18n';
import { state, wide } from '../base/store';
import { Brand, More, Words } from '../parts/ui';
import { Search } from '../device/wifi';

export function LockedPage() {
  const { chip, network, wifi: { refused } } = state.value!.device;
  const [trying, setTrying] = useState(false);
  const steps = <>
    <li><span>{chip === 'esp32s3' ? t`On the device, hold the BOOT button for 5 seconds. When the lamp flashes slowly, let it go.`
      : t`Switch the device off and on 5 times in a row, each time after about 3 seconds. The lamp flashes.`}</span></li>
    <li><span>{t`Its “Meter” network appears for 10 minutes. Join it with a phone: the pages open without a password.`}</span></li>
  </>;
  return <section class="stage first">
    <div class="day">
      <div class="says-first">
        <div class="between"><Brand /></div>
        <h1><Words text={t`The settings are locked`} /></h1>
        <p>{network ? t`The device is on ${network.name}, a network that you did not choose. Here it can only be given yours.`
          : t`The device lost its network and made its own. Here it can only be given one.`}</p>
      </div>
      <Thread />
      <div class="next">
        <h2>{t`To open everything again`}</h2>
        <ol class="how">{steps}</ol>
      </div>
    </div>
    <div class="pool">
      {!trying && <h2>{t`Networks around the device`}</h2>}
      {refused && !trying && <p class="message"><strong>{t`${refused} refuses the password`}</strong>{t`Choose this network again and type its password.`}</p>}
      <Search trying={setTrying} />
      {/* A phone has no room for it beside the title. */}
      {!wide.value && !trying && <More title={t`To open everything again`}><ol class="how">{steps}</ol></More>}
    </div>
    <Bend />
  </section>;
}
