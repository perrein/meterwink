// The settings: a menu of a few parts, and the part that is open. On a wide screen both are side by side.

import type { ComponentChildren } from 'preact';
import { useEffect } from 'preact/hooks';
import { PROBLEMS } from '../parts/counter';
import { duration, inside, t } from '../base/i18n';
import type { PartProps } from '../parts/lines';
import { config, part, shown, state, wide } from '../base/store';
import { Brand, Icon, Loading, TopBar, attempt, type IconName } from '../parts/ui';
import { hasPlaces } from '../setup/work';
import { ActivityPart } from './activity';
import { BoardPart, boardFails, boardState } from './board';
import { LastLine, LogPart } from './log';
import { MeterPart, meterState, unseen } from './meter';
import { NetworkPart, networkState } from './network';
import { ReadingPart, every } from './reading';
import { SendingPart, sendingFails, sendingState } from './sending';
import { loadWifi, strayOf } from './wifi';

interface Part {
  name: string;
  icon: IconName;
  /** What the menu says of it. */
  about: (all: PartProps) => ComponentChildren;
  /** Whether something does not work there. */
  fails?: (all: PartProps) => boolean;
  /** Whether there is something new, without any harm. */
  news?: (all: PartProps) => boolean;
  Content: (all: PartProps) => ComponentChildren;
}

const PARTS: Record<string, Part> = {
  meter: {
    name: t`The meter`, icon: 'meter', Content: MeterPart,
    about: ({ device }) => { const wrong = unseen(device); return !hasPlaces(shown.value!) ? t`to do` : wrong ? inside(PROBLEMS[wrong.status]![0]) : meterState(); },
    fails: ({ device }) => !hasPlaces(shown.value!) || !!unseen(device),
  },
  reading: { name: t`Reading`, icon: 'scan', Content: ReadingPart, about: ({ settings }) => every(settings.interval) },
  sending: { name: t`Integrations`, icon: 'plug', Content: SendingPart, about: sendingState, fails: sendingFails },
  network: { name: t`Network`, icon: 'network', Content: NetworkPart, about: networkState, fails: ({ device: { device } }) => !!device.wifi.refused || !!strayOf(device) },
  // A demonstration is a choice, and a new version is no problem.
  board: { name: t`Device`, icon: 'device', Content: BoardPart, about: boardState, fails: boardFails, news: ({ device }) => !!device.update.found || device.demo },
};
/** To look at, and not to set. */
const LIVE: Record<string, Part> = {
  activity: { name: t`Activity`, icon: 'pulse', Content: ActivityPart, about: () => t`to see live` },
  log: { name: t`Log`, icon: 'log', Content: LogPart, about: () => <LastLine /> },
};
const ALL: Record<string, Part> = { ...PARTS, ...LIVE };

function Menu({ all, on }: { all: PartProps; on: string | null }) {
  return <nav class="menu groups" aria-label={t`Settings`}>
    {[PARTS, LIVE].map((parts, i) => <div key={i}>
      {Object.entries(parts).map(([id, { name, icon, about, fails, news }]) => <a key={id} href={`#device/${id}`} aria-current={id === on ? 'page' : undefined}>
        <Icon name={icon} /><span><strong>{name}</strong><small>{about(all)}</small></span>
        {(fails?.(all) || news?.(all)) && <i class="dot warning" role="img" aria-label={t`To look at`} />}<Icon name="next" />
      </a>)}
    </div>)}
  </nav>;
}

export function DevicePage() {
  // The only settings that are asked for apart: in advance, so that their page is complete at once.
  useEffect(() => { if (part.peek() !== 'network') attempt(loadWifi()); }, []);
  const device = state.value, settings = config.value;
  if (!device || !settings) return <Loading />;
  const on = part.value in ALL ? part.value : wide.value ? 'meter' : null, open = on === null ? null : ALL[on]!;
  const all = { device, settings }, wrong = Object.values(PARTS).filter(part => part.fails?.(all));
  return <div class="split">
    {(wide.value || !open) && <div class="menu-side">
      <header class="head"><div>
        <h1>{t`Settings`}</h1>
        <p class="soft">{wrong.length ? t`To check: ${wrong.map(part => part.name).join(', ')}` : t`Everything works, on for ${duration(device.device.uptime)}`}</p>
      </div>{!wide.value && <Brand />}</header>
      <Menu all={all} on={on} />
    </div>}
    {open && <div class={on! in LIVE ? 'setting broad' : 'setting'} key={on}>
      {wide.value ? <h1>{open.name}</h1> : <TopBar back="#device" label={t`Back to the settings`} title={open.name} />}
      <open.Content {...all} />
    </div>}
  </div>;
}
