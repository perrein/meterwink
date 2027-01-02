// What the device noted, in words and in the time of who reads it.

import { Fragment } from 'preact';
import { signal } from '@preact/signals';
import { useEffect, useState } from 'preact/hooks';
import { call, get, type Config, type Trouble } from '../base/api';
import { PROBLEMS } from '../parts/counter';
import { change } from '../parts/form';
import { Line, Lines, type PartProps } from '../parts/lines';
import { LANGUAGE, inside, t, written } from '../base/i18n';
import { config, state } from '../base/store';
import { Button, Choice, Segments, download } from '../parts/ui';

/** What a line is about. */
type Area = 'wifi' | 'reading' | 'sending' | 'device';
const AREAS: Record<'all' | Area, string> = { all: t`every subject`, wifi: t`the Wi-Fi`, reading: t`the readings`, sending: t`what is sent`, device: t`the device itself` };

interface Line { when: string; day: string; bad: boolean; area: Area; text: string; times: number }

/** A line is its time, or the seconds since the start, then how serious it is, what it is about, and what happened. */
function parse(line: string): Line {
  const [, time = '', level, area = 'device', text = line] = /^(\S+Z|\+\d+ s) ([A-Z]+) (?:(wifi|reading|sending|device) )?(.*)$/.exec(line) ?? [];
  const date = time.endsWith('Z') ? new Date(time) : null;
  const read = reading(text);
  return {
    when: date ? date.toLocaleTimeString(LANGUAGE) : time,
    day: date ? date.toLocaleDateString(LANGUAGE, { weekday: 'long', day: 'numeric', month: 'long' }) : '',
    bad: read?.bad ?? (level === 'WARN' || level === 'ERROR'),
    area: area as Area,
    text: read?.text ?? event(text),
    times: 1,
  };
}

/** What else happens in the life of a device. The rest is for those who know how it works. */
const EVENTS: [RegExp, (found: string) => string][] = [
  [/^version ([^,]+), started/, version => t`Started, version ${version}`],
  [/^no memory card/, () => t`No memory card`],
  [/^joining the network again/, () => t`Joining the network again`],
  [/^joining (.+?)(?:, \d+ networks in reach)?$/, name => t`Joining ${name}`],
  [/^network: password refused/, () => t`The network refuses the password`],
  [/^(.+) leads nowhere$/, name => t`${name} does not lead to the Internet`],
  [/^network lost/, () => t`The network is lost, the device joins it again`],
  [/^the network is back after (\d+) s/, seconds => t`The network is back after ${seconds} s`],
  [/^(.+) instead of .+ after \d+ s$/, name => t`${name} is joined instead`],
  [/^(.+) does not bear a wifi that rests/, name => t`${name} does not bear a Wi-Fi that rests, so it stays awake`],
  [/^(.+) is not disturbed by a wifi that rests/, name => t`${name} is not disturbed by a Wi-Fi that rests`],
  [/^the wifi may rest again on (.+), to see/, name => t`The Wi-Fi may rest again on ${name}, to see`],
  [/^(.+) is there, joining it/, name => t`${name} is there, the device goes back to it`],
  [/^the router answers again, now that/, () => t`The router only answers when the Wi-Fi does not rest`],
  [/^the network does not come back/, () => t`The network does not come back`],
  [/^the router does not answer/, () => t`The router does not answer`],
  [/^the router answers again/, () => t`The router answers again`],
  [/^a network is there, restarting/, () => t`A network is there, the device restarts`],
  [/^(?:still no network|still no answer), restarting/, () => t`Still no network, the device restarts`],
  [/^the router still does not answer, restarting/, () => t`The router still does not answer, the device restarts`],
  [/^(.+) is there, restarting/, name => t`${name} is there, the device restarts`],
  [/^weak signal: (-?\d+ dBm)/, signal => t`Weak signal: ${signal}`],
  [/^nobody came to the new address/, () => t`Nobody came to the new address, the one before is back`],
  [/^the fixed address works/, () => t`The fixed address works, it is kept`],
  [/^creating the network (.+)/, name => t`Network ${name} created`],
  [/^address: (.+)/, address => t`Address: ${address}`],
  [/^connecting to mqtt/, () => t`Connecting to MQTT`],
  [/^ready: /, () => t`Ready`],
  [/^(\d+ MHz)/, speed => t`Speed of the chip: ${speed}`],
  [/^new firmware installed/, () => t`The new version is in place, the device restarts`],
  [/^the new firmware works/, () => t`The new version works, it is kept`],
  [/^mqtt: Connected/, () => t`Connected to MQTT`],
  [/^version (\S+) replaced version/, version => t`Version ${version} is installed`],
  [/^version (\S+) did not work/, version => t`Version ${version} did not work, the one before is back`],
  [/^installing version (.+)/, version => t`Installing version ${version}`],
  [/^the device (?:crashed|cannot go on)/, () => t`The device stopped by itself`],
  [/^camera started again/, () => t`The camera started again`],
  [/^trying again: /, () => t`Not sure, taking another photo`],
  [/^button pressed/, () => t`Button pressed`],
  [/^memory card formatted/, () => t`Memory card formatted`],
  [/^mqtt: Disconnected/, () => t`Disconnected from MQTT`],
  [/^PUT \/api\/config: 200/, () => t`Settings saved`],
];
function event(text: string) {
  for (const [pattern, words] of EVENTS) {
    const found = pattern.exec(text);
    if (found) return words(found[1] ?? '');
  }
  return text;
}

/** Readings are nearly all there is. */
function reading(text: string): Pick<Line, 'bad' | 'text'> | null {
  const [, id, status = '', value = ''] = /^reading: (\S+) (\S+) (no value|\S+)/.exec(text) ?? [];
  const bad = status !== 'valid', problem = PROBLEMS[status]?.[0];
  if (!id || bad && !problem) return null;
  const values = config.peek()?.values ?? [], of = values.find(value => value.id === id);
  const result = bad ? problem! : t`Read ${`${written(value)}${of ? `\u00a0${of.unit}` : ''}`}`;
  return { bad, text: values.length > 1 && of ? `${of.name}, ${inside(result)}` : result };
}

/** Kept from one page to the next, null until the device gave it. */
const log = signal<string | null>(null);
/** Asks for it again each time `when` changes. */
function useLog(when: unknown) {
  useEffect(() => { void call('GET', 'log').then(async answer => { log.value = await answer.text(); }).catch(() => {}); }, [when]);
  return log.value;
}
/** The last one first. The same thing several times in a row is one line, with the time of the last. */
function lines(text: string | null) {
  const all: Line[] = [];
  for (const line of (text ?? '').trim().split('\n').filter(Boolean).reverse().map(parse)) {
    const last = all.at(-1);
    if (last && last.text === line.text && last.day === line.day) last.times++;
    else all.push(line);
  }
  return all;
}

const List = ({ all }: { all: Line[] }) => <ul class="lines">{all.map(({ when, day, bad, text, times }, i) => <Fragment key={i}>
  {i > 0 && day !== all[i - 1]!.day && <li class="day"><strong>{day}</strong></li>}
  <li class={bad ? 'bad' : undefined}><time>{when}</time><span>{times > 1 ? t`${text} (${times} times)` : text}</span></li>
</Fragment>)}</ul>;

/** The last lines, again after each reading. */
export function LastLines({ many }: { many: number }) {
  const text = useLog(state.value?.last[0]?.time);
  return <>
    <h2>{t`Log`}</h2>
    {text ? <List all={lines(text).slice(0, many)} /> : text !== null && <p class="soft">{t`Nothing yet`}</p>}
    <a href="#device/log">{t`The whole log`}</a>
  </>;
}

/** What the menu says of it: the last thing that happened. */
export function LastLine() {
  const line = lines(useLog(state.value?.last[0]?.time))[0];
  return <>{line ? `${line.when.replace(/(:\d\d):\d\d/, '$1')}, ${inside(line.text)}` : t`what happened`}</>;
}

/** Only the server of a web address: what follows can be a secret. */
const server = (url: string) => { try { return `${new URL(url).origin}/…`; } catch { return url && '…'; } };

/** All that helps someone else to understand a problem. The device never gives its passwords, and what else opens something is left out. */
async function diagnose(text: string) {
  const [troubles, settings] = await Promise.all([get<Trouble[]>('network'), get<Config>('config')]);
  const parts = { state: { ...state.peek(), live: undefined }, troubles, settings: { ...settings, webhook: { ...settings.webhook, url: server(settings.webhook.url) } } };
  const pieces = Object.entries(parts).map(([name, part]) => `== ${name}\n${JSON.stringify(part, null, 1)}\n`);
  download('meterwink-diagnostic.txt', 'text/plain', [...pieces, `== log\n${text}`].join('\n'));
}

/** How many lines are shown before someone asks for more. */
const FEW = 30;
const LEVELS: Record<Config['log'], string> = { problems: t`only problems`, normal: t`what matters`, everything: t`every detail` };

/** The last things that the device noted. It follows the device. */
export function LogPart({ settings: { log: level } }: PartProps) {
  const [shown, show] = useState<'all' | 'bad'>('all');
  const [area, setArea] = useState<'all' | Area>('all');
  const [words, setWords] = useState('');
  const [whole, setWhole] = useState(false);
  // The device tells its state at least every ten seconds.
  const text = useLog(state.value), all = lines(text), wanted = words.trim().toLowerCase();
  const found = all.filter(line => (shown === 'all' || line.bad) && (area === 'all' || line.area === area) && line.text.toLowerCase().includes(wanted));
  const chosen = whole || wanted ? found : found.slice(0, FEW);
  return <>
    <div class="sieve">
      <Segments label={t`Lines to show`} names={{ all: t`Everything`, bad: t`Problems` }} value={shown} set={show} />
      <select aria-label={t`What the lines are about`} value={area} onChange={e => setArea(e.currentTarget.value as typeof area)}>
        {Object.entries(AREAS).map(([key, name]) => <option key={key} value={key}>{name}</option>)}
      </select>
      <input type="search" aria-label={t`Words to find`} placeholder={t`Words to find`} value={words} onInput={e => setWords(e.currentTarget.value)} />
    </div>
    <div class="log">
      {chosen.length ? <>{chosen[0]!.day && <h2>{chosen[0]!.day}</h2>}<List all={chosen} /></> : text !== null && <p class="soft">{!text ? t`Nothing yet` : wanted || area !== 'all' ? t`No such line.` : t`No problem noted.`}</p>}
      {chosen.length < found.length && <Button act={() => setWhole(true)}>{t`Show the ${found.length - chosen.length} others`}</Button>}
    </div>
    <Lines>
      <Line id="level" name={t`What is noted`} value={LEVELS[level]} help={t`What matters is enough, except to look for a problem.`}>
        <Choice label={t`What is noted`} hidden value={level} names={Object.entries(LEVELS) as [Config['log'], string][]} set={log => change({ log })} />
        {level === 'everything' && <p class="soft">{t`Only to look for a problem: there is room for the last 200 lines.`}</p>}
      </Line>
      <Line id="file" name={t`Log in a file`} help={t`All the lines, as the device noted them.`}
        quick={<Button disabled={!text} act={() => download('log.txt', 'text/plain', text!)}>{t`Save`}</Button>} />
      <Line id="diagnostic" name={t`Diagnostic file`} help={t`The diagnostic file adds the settings and the troubles of the Wi-Fi, to ask someone for help. It has the names of your networks, but no password.`}
        quick={<Button disabled={!text} act={() => diagnose(text!)}>{t`Save`}</Button>} />
    </Lines>
  </>;
}
