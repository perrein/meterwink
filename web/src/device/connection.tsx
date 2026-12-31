// How well the device keeps its network: what went wrong, and what it did about it.

import { useEffect, useState } from 'preact/hooks';
import { get, type State, type Trouble } from '../base/api';
import { LANGUAGE, t } from '../base/i18n';
import { More, Row, Wait, tell } from '../parts/ui';

const CAUSES: Record<Trouble['cause'], string> = {
  gone: t`The router was not heard any more`,
  dismissed: t`The router sent the device away`,
  refused: t`The router refused the password`,
  silent: t`Connected, but nothing went through`,
};

const lasting = (seconds: number) => seconds < 120 ? t`${seconds} s` : t`${Math.round(seconds / 60)} min`;

function ending({ cure, seconds }: Trouble) {
  const after = seconds === null ? null : lasting(seconds);
  if (cure === 'awake') return t`Solved by keeping the Wi-Fi awake.`;
  if (cure === 'restart') return after ? t`Solved by a restart, after ${after}.` : t`Solved by a restart.`;
  if (cure === 'other') return t`Another network was joined after ${after ?? '?'}.`;
  return cure ? t`Back after ${after ?? '?'}.` : t`Not solved yet.`;
}

const WHEN = new Intl.DateTimeFormat(LANGUAGE, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });

/** The last one first. */
function Troubles({ all }: { all: Trouble[] }) {
  return <ul class="troubles">{all.toReversed().map((trouble, i) => <li key={i} class={trouble.cure ? undefined : 'bad'}>
    <time>{trouble.time ? WHEN.format(trouble.time * 1000) : t`Before the clock was set`}</time>
    <strong>{CAUSES[trouble.cause]}</strong>
    <span>{ending(trouble)}</span>
    <small>{[trouble.network, `${trouble.signal} dBm`, trouble.resting && t`Wi-Fi at rest`, trouble.reason > 0 && t`reason ${trouble.reason}`].filter(Boolean).join(', ')}</small>
  </li>)}</ul>;
}

export function Connection({ wifi }: { wifi: State['device']['wifi'] }) {
  const [all, setAll] = useState<Trouble[] | null>(null);
  const load = () => { void get<Trouble[]>('network').then(setAll, error => tell(error.message)); };
  useEffect(load, [wifi.losses]);
  const { losses, restless } = wifi;
  return <>
    <Row label={t`Connection`} text={!losses ? t`Not lost in the last 24 hours` : losses === 1 ? t`Lost once in the last 24 hours` : t`Lost ${losses} times in the last 24 hours`} />
    {restless && <p class="soft">{t`This router does not bear a Wi-Fi that rests. The device noticed, and keeps its Wi-Fi awake here: the connection is steady, for a little more power. It tries again after some days.`}</p>}
    {all === null ? <Wait /> : all.length > 0 && <More title={t`What went wrong`}><Troubles all={all} /></More>}
  </>;
}
