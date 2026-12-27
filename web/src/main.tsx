// The web interface of the meter.

import { effect } from '@preact/signals';
import { render, type ComponentType } from 'preact';
import { backToCamera, stopDemo } from './device/demo';
import { DevicePage } from './device/device';
import { HistoryPage } from './pages/history';
import { CODE, duration, subject, t, written } from './base/i18n';
import { MeterPage, ReadNow, When } from './pages/meter';
import { MonitorNews, MonitorPage } from './pages/monitor';
import { ReadingPage } from './pages/reading';
import { SetupPage } from './setup/setup';
import { LockedPage } from './pages/locked';
import { StartPage } from './pages/start';
import { age, away, chosen, config, failure, page, part, start, state, step, wide, type Page } from './base/store';
import './style/index.css';
import { Leaving } from './parts/form';
import { Brand, Button, Icon, Notice, PROJECT, type IconName } from './parts/ui';

type Tab = 'meter' | 'history' | 'device';
/** The pages without a tab of their own belong to another one. */
const TAB: Record<Page, Tab> = { meter: 'meter', reading: 'meter', history: 'history', device: 'device', setup: 'device', monitor: 'device', start: 'device' };
const CONTENT: Record<Page, ComponentType> =
  { meter: MeterPage, reading: ReadingPage, history: HistoryPage, device: DevicePage, setup: SetupPage, monitor: MonitorPage, start: StartPage };

function Bar() {
  const current = page.value, tab = TAB[current], values = config.value?.values ?? [];
  const last = state.value?.last.find(last => last.id === chosen.value?.id);
  const tabs: [Tab, IconName, string][] = [
    ['meter', values.length === 1 ? values[0]!.kind : 'other', subject(values)], ['history', 'history', t`History`], ['device', 'device', t`Device`],
  ];
  return <div class="bar">
    {wide.value && <Brand />}
    <nav aria-label={t`Pages`}>{tabs.map(([name, icon, text]) =>
      <a key={name} href={`#${name}`} aria-current={name === tab ? 'page' : undefined}
        onClick={() => { if (name === current) scrollTo({ top: 0, behavior: 'smooth' }); }}><Icon name={icon} /><span>{text}</span>{name === 'device' && state.value?.update?.found && <i class="dot" title={t`A new version is available`} />}</a>)}</nav>
    {wide.value && <Strip />}
    {wide.value && state.value?.configured && <div class="news" role="status">
      {current === 'monitor' ? <MonitorNews /> : current === 'meter' || step.value || !last?.value ? <><p><When /></p>{current === 'meter' && <ReadNow />}</>
        : <p><strong>{written(last.value)} {chosen.value!.unit}</strong>{age.value !== null && `, ${age.value < 5 ? t`read just now` : t`read ${duration(age.value)} ago`}`}</p>}
    </div>}
  </div>;
}

/** Says that the values, or the photo, are not real ones. On a wide screen it is in the bar. */
function Strip() {
  const { demo, test_photo } = state.value ?? {};
  if (demo) return <div class="strip"><span class="tag">{t`Demonstration`}</span> {wide.value && <span>{t`These values are made up.`}</span>} <Button act={stopDemo}>{t`Stop`}</Button></div>;
  return test_photo ? <div class="strip"><span class="tag">{t`Test photo`}</span> {wide.value && <span>{t`The camera is not used.`}</span>} <Button act={backToCamera}>{t`Back to the camera`}</Button></div> : null;
}

function App() {
  // Before the setup there is no reading to show, and no history.
  const asked = page.value, empty = state.value?.configured === false && (asked === 'reading' || asked === 'history');
  const current = empty ? 'meter' : asked, Content = CONTENT[current];
  if (state.value?.locked) return <><main class="start"><LockedPage /></main><Notice /></>;
  return <>
    {/* On a phone, the setup needs the whole screen. The first one leads through all, without other pages. */}
    {current !== 'start' && (current !== 'setup' || (wide.value && part.value !== 'first')) && <Bar />}
    {/* The key makes each page appear anew. */}
    <main key={current} class={part.value === 'first' ? 'setup first-time' : current}>
      {failure.value && !away.value && <p class="message"><strong>{state.value ? t`Connection lost, trying again…` : t`Connecting…`}</strong>{failure}</p>}
      {!wide.value && ['meter', 'reading', 'history'].includes(current) && <Strip />}
      <Content />
    </main>
    <Leaving />
    <Notice />
  </>;
}

document.documentElement.lang = CODE;
effect(() => { document.title = config.value ? `${subject(config.value.values)} – ${PROJECT}` : PROJECT; });
// The bar of the phone has the colour of what is under it.
effect(() => {
  const blue = ['meter', 'history', 'monitor', 'start'].includes(page.value) || wide.value || !!state.value?.locked;
  document.querySelector('meta[name=theme-color]')!.setAttribute('content', getComputedStyle(document.documentElement).getPropertyValue(blue ? '--deep' : '--paper').trim());
});
start();
render(<App />, document.body);
