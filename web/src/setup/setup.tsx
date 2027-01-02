// The setup: a sharp photo, the places to read, a check. The first time, it also asks what the meter counts,
// and what to do with the values.

import type { ComponentType } from 'preact';
import { useLayoutEffect, useState } from 'preact/hooks';
import { CheckStep } from './check';
import { HomeStep, KindStep, PasswordStep } from './first';
import { FramingStep } from './framing';
import { t } from '../base/i18n';
import { PhotoStep } from './sharp';
import { config, loadReference, part, shown, state, wide } from '../base/store';
import { Brand, Button, Loading, TopBar, tell } from '../parts/ui';
import { finishFraming, hasPlaces, type StepProps, type Work } from './work';

const STEPS = {
  kind: [t`Kind`, t`What does it count?`, KindStep],
  photo: [t`Photo`, t`A sharp photo`, PhotoStep],
  frames: [t`Frames`, t`Where to read?`, FramingStep],
  check: [t`Check`, t`Is this value right?`, CheckStep],
  home: ['Home Assistant', t`And Home Assistant?`, HomeStep],
  password: [t`Password`, t`Who may open these pages?`, PasswordStep],
} satisfies Record<string, [name: string, title: string, Step: ComponentType<StepProps>]>;
type Name = keyof typeof STEPS;

/** The step where the first setup was left, for as long as the browser is open. */
const LEFT = 'meter first setup';
const left = { get: () => { try { return sessionStorage.getItem(LEFT); } catch { return null; } }, set: (name: string) => { try { sessionStorage.setItem(LEFT, name); } catch { /* starts again */ } } };

/** Those of the first time. Without a network, nothing can be sent. */
function firstSteps(): Name[] {
  const steps: Name[] = ['kind', 'photo', 'frames', 'check'];
  if (state.peek()!.device.network) steps.push('home');
  if (!config.peek()!.access.enabled) steps.push('password');
  return steps;
}

export function SetupPage() {
  const first = part.value === 'first';
  const [work, setWork] = useState<Work | null>(null);
  const [failed, setFailed] = useState('');
  const [names, setNames] = useState<Name[]>(['photo', 'frames', 'check']);
  const [step, setStep] = useState(0);
  const [, change] = useState({});
  // Before the page is painted: with the photo already here, there is nothing to wait for.
  useLayoutEffect(() => {
    loadReference().then(reference => {
      const draft = structuredClone(shown.peek()!);
      const configured = hasPlaces(draft), names = first ? firstSteps() : (['photo', 'frames', 'check'] as Name[]);
      const possible = (name: Name) => (name === 'kind' || name === 'photo' || !!reference) && (['kind', 'photo', 'frames'].includes(name) || configured);
      const before = names.find(name => name === left.get());
      setNames(names);
      setStep(!first ? reference && part.peek() !== 'photo' ? 1 : 0 : before && possible(before) ? names.indexOf(before) : 0);
      setWork({ draft, reference, current: 0, automatic: !configured, demo: state.peek()!.demo });
    }, error => setFailed(error.message));
  }, []);
  if (failed) return <p class="message">{failed}</p>;
  if (!work) return <Loading />;

  const { draft, reference } = work, name = names[step]!, [, title, Step] = STEPS[name];
  const go = (to: number) => {
    if (first) left.set(names[to] ?? '');
    if (to < names.length) { setStep(to); scrollTo({ top: 0, behavior: 'smooth' }); return; }
    const { interval } = config.peek()!;
    tell(!first ? t`Settings saved` : interval ? t`Ready. The meter is now read every ${interval} min.` : t`Ready.`);
    location.hash = '#meter';
  };
  const show = async (wanted: Name) => { if (wanted === 'check' && name !== 'check') await finishFraming(work); go(names.indexOf(wanted)); };
  // Without a photo there is nothing to frame, and without places nothing to check.
  const locked = (wanted: Name) => wanted === 'kind' || wanted === 'photo' ? false : wanted === 'frames' ? !reference : !hasPlaces(draft);
  const steps = <ol class="steps">{names.map((name, i) => <li key={name} class={i <= step ? 'done' : undefined}>
    <Button aria-current={i === step ? 'step' : undefined} act={() => show(name)} disabled={locked(name)}><span>{STEPS[name][0]}</span></Button>
  </li>)}</ol>;
  const head = first ? wide.value ? <h1>{title}</h1>
    : <><TopBar back="#meter" label={t`Go on later`} title={title}><span class="soft">{step + 1} / {names.length}</span></TopBar>{steps}</>
    : wide.value ? <header class="setup-head"><h1>{title}</h1>{steps}</header>
      : <><TopBar back="#device/meter" label={t`Back to the settings`} title={title} />{steps}</>;
  return <>
    {first && wide.value && <div class="bar path"><Brand />{steps}<a href="#meter">{t`Go on later`}</a></div>}
    <Step key={name} head={head} work={work} first={first} next={() => go(step + 1)} show={show} change={() => change({})} />
  </>;
}
