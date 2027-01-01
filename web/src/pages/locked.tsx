// A device that was set up, on a network that its owner did not choose, or that was given while it was locked: only a
// network can be given to it.

import { useState } from 'preact/hooks';
import { Bend, Thread } from '../parts/flow';
import { t } from '../base/i18n';
import { state, wide } from '../base/store';
import { Brand, More, Words } from '../parts/ui';
import { Search } from '../device/wifi';

export function LockedPage() {
  const { chip, network, wifi: { refused, chosen } } = state.value!.device;
  const [trying, setTrying] = useState(false);
  /** It was given while the settings were locked. Choosing it again would lead back here: only the button helps. */
  const doubtful = !!network && chosen;
  const steps = <>
    <li><span>{chip === 'esp32s3' ? t`On the device, hold the BOOT button for 5 seconds. When the lamp flashes slowly, let it go.`
      : t`Switch the device off and on 5 times in a row, each time after about 3 seconds. The lamp flashes.`}</span></li>
    <li><span>{doubtful ? t`The device restarts, and this page opens by itself.` : t`Its “Meter” network appears for 10 minutes. Join it with a phone: the pages open without a password.`}</span></li>
  </>;
  return <section class="stage first locked">
    <div class="day">
      <div class="says-first">
        <div class="between"><Brand /></div>
        <h1><Words text={t`The settings are locked`} /></h1>
        <p>{doubtful ? t`The device is on ${network.name}. This network was given while the settings were locked: choosing it again opens nothing.`
          : network ? t`The device is on ${network.name}, a network that you did not choose. Here it can only be given yours.`
          : t`The device lost its network and made its own. Here it can only be given one.`}</p>
      </div>
      <Thread />
      <div class="next">
        <h2>{t`To open everything again`}</h2>
        <ol class="how">{steps}</ol>
      </div>
    </div>
    <div class="pool">
      {/* A phone has no room for it beside the title. */}
      {doubtful && !wide.value && <><h2>{t`To open everything again`}</h2><ol class="how">{steps}</ol></>}
      {!trying && <h2>{doubtful ? t`Choose another network` : t`Networks around the device`}</h2>}
      {refused && !trying && <p class="message"><strong>{t`${refused} refuses the password`}</strong>{t`Choose this network again and type its password.`}</p>}
      <Search trying={setTrying} without={doubtful ? network.name : undefined} />
      {!doubtful && !wide.value && !trying && <More title={t`To open everything again`}><ol class="how">{steps}</ol></More>}
    </div>
    <Bend />
  </section>;
}
