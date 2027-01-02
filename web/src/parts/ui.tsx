// The elements that all pages use.

import { signal } from '@preact/signals';
import { Fragment, type ComponentChildren, type JSX } from 'preact';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';
import { t } from '../base/i18n';

const notice = signal<{ text: string; undo?: () => void }>({ text: '' });
let noticeTimer = 0;
/** `undo` takes back what the text tells, as long as it is shown. */
export function tell(text: string, undo?: () => void) {
  notice.value = { text, undo };
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => { notice.value = { text: '' }; }, 5000);
}
/** Whether something that can be taken back was just told. */
export const told = () => !!notice.peek().undo;
/** Shows the failure of what no button waits for. */
export const attempt = (work: Promise<unknown>) => { work.catch(error => tell((error as Error).message)); };
/** Above everything, also above a dialog that is open. */
export function Notice() {
  const element = useRef<HTMLDivElement>(null), { text, undo } = notice.value;
  useLayoutEffect(() => {
    // What is shown last is on top.
    element.current?.hidePopover?.();
    if (text) element.current?.showPopover?.();
  }, [text]);
  return <div ref={element} id="notice" popover="manual" role="status" aria-live="polite">{text}{undo && <button type="button" onClick={() => { tell(''); undo(); }}>{t`Undo`}</button>}</div>;
}

/** Makes the browser save a file. */
export function download(name: string, type: string, content: string) {
  const url = URL.createObjectURL(new Blob([content], { type }));
  Object.assign(document.createElement('a'), { href: url, download: name }).click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

type ButtonProps = Omit<JSX.IntrinsicElements['button'], 'onClick'> & { kind?: 'main' | 'danger' | 'round' | 'light' | 'strong'; act: () => unknown };

/** A button that waits for the end of its action, and shows its failure. */
export function Button({ kind, act, children, ...more }: ButtonProps) {
  const [busy, setBusy] = useState(false);
  const click = async () => {
    const work = act();
    if (!(work instanceof Promise)) return;
    setBusy(true);
    try { await work; } catch (error) { tell((error as Error).message); } finally { setBusy(false); }
  };
  return <button type="button" {...more} class={kind} disabled={busy || !!more.disabled} aria-busy={busy} onClick={click}>{children}</button>;
}

/** A name on the left, its value or control on the right. */
interface RowProps { label: ComponentChildren; text?: ComponentChildren; children?: ComponentChildren; control?: boolean; /** What is on the right goes below. */ wide?: boolean }
export function Row({ label, text, children, control, wide }: RowProps) {
  const content = <><span class="grow">{label}{text && <small>{text}</small>}</span>{children !== undefined && <span class="end">{children}</span>}</>;
  const look = wide ? 'row wide' : 'row';
  return control ? <label class={look}>{content}</label> : <div class={look}>{content}</div>;
}

export function Toggle({ label, text, value, set }: { label: string; text?: string; value: boolean; set: (value: boolean) => void }) {
  return <Row label={label} text={text} control>
    <input type="checkbox" class="switch" checked={value} onChange={e => set(e.currentTarget.checked)} />
  </Row>;
}

export function Field({ label, children }: { label: string; children: ComponentChildren }) {
  return <label class="field"><span>{label}</span>{children}</label>;
}

type RangeProps = { label: string; value: number; min: number; max: number; step: number; set: (value: number) => void; format: (value: number) => string };
export function Range({ label, value, set, format, ...limits }: RangeProps) {
  return <label class="range">
    {/* An `output` would take the label from the slider. */}
    <span>{label}<em>{format(value)}</em></span>
    <input type="range" {...limits} value={value} style={{ '--at': (value - limits.min) / (limits.max - limits.min) }} onInput={e => set(Number(e.currentTarget.value))} />
  </label>;
}

export const More = ({ title, open, children }: { title: string; open?: (open: boolean) => void; children: ComponentChildren }) =>
  <details onToggle={e => open?.(e.currentTarget.open)}><summary>{title}</summary><div class="stack">{children}</div></details>;

export function Segments<T extends string>({ label, names, value, set }: { label: string; names: Record<T, string>; value: T; set: (value: T) => void }) {
  const keys = Object.keys(names) as T[];
  return <div class="segments" role="group" aria-label={label} style={{ '--n': keys.length, '--i': keys.indexOf(value) }}>
    {keys.map(key => <button key={key} type="button" aria-pressed={key === value} onClick={() => set(key)}>{names[key]}</button>)}
  </div>;
}

/** One of a few, each with its own button. `hidden`: what it is about is said around it. */
export function Choice<T extends string | number>({ label, names, value, set, hidden }: { label: string; names: [T, string][]; value: T | null; set: (value: T) => void; hidden?: boolean }) {
  return <div class="choice" role="group" aria-label={label}>
    {!hidden && <span aria-hidden="true">{label}</span>}
    <div>{names.map(([key, name]) => <button key={key} type="button" aria-pressed={key === value} onClick={() => { if (key !== value) set(key); }}>{name}</button>)}</div>
  </div>;
}

interface StepperProps { label: string; text?: string; value: number; least?: number; most: number; set: (value: number) => void; less?: string; more?: string }
export const Stepper = ({ label, text, value, least = 0, most, set, less = t`${label}, less`, more = t`${label}, more` }: StepperProps) => <Row label={label} text={text}><span class="stepper">
  <Button kind="round" aria-label={less} disabled={value <= least} act={() => set(value - 1)}><Icon name="minus" /></Button>
  <output>{value}</output>
  <Button kind="round" aria-label={more} disabled={value >= most} act={() => set(value + 1)}><Icon name="plus" /></Button>
</span></Row>;

/** A window above the page. */
export function Dialog({ close, children }: { close: () => void; children: ComponentChildren }) {
  const element = useRef<HTMLDialogElement>(null);
  useEffect(() => element.current?.showModal(), []);
  // A click on the element itself is beside its content.
  return <dialog ref={element} onClose={close} onClick={e => e.target === element.current && close()}>
    <div class="stack">{children}</div>
  </dialog>;
}

interface AskProps { title: string; yes: string; danger?: boolean; act: () => unknown; close: () => void; children?: ComponentChildren }
/** Asks before something that cannot be taken back. It closes once this is done. */
export const Ask = ({ title, yes, danger, act, close, children }: AskProps) => <Dialog close={close}>
  <h2>{title}</h2>
  {children}
  <div class="actions">
    <Button act={close}>{t`Cancel`}</Button>
    <Button kind={danger ? 'danger' : 'main'} act={async () => { await act(); close(); }}>{yes}</Button>
  </div>
</Dialog>;

const still = matchMedia('(prefers-reduced-motion: reduce)');

/** A number that counts up or down to its new value. */
export function Count({ value, format }: { value: number; format: (value: number) => string }) {
  const [shown, setShown] = useState(value);
  const last = useRef(value);
  useEffect(() => {
    const from = last.current;
    if (from === value) return;
    if (still.matches) { last.current = value; setShown(value); return; }
    const start = performance.now();
    let frame = requestAnimationFrame(function next(time) {
      const part = Math.min(1, Math.max(0, time - start) / 600);
      last.current = part === 1 ? value : from + (value - from) * (1 - (1 - part) ** 3);
      setShown(last.current);
      if (part < 1) frame = requestAnimationFrame(next);
    });
    return () => cancelAnimationFrame(frame);
  }, [value]);
  return <>{format(shown)}</>;
}

/** A large title, without a break inside of a word such as Wi-Fi. */
export const Words = ({ text }: { text: string }) => <>{text.split(' ').map((word, i) => <Fragment key={i}><span class="word">{word}</span> </Fragment>)}</>;

/** The title of a page. */
export function Head({ title, text, children }: { title: string; text?: ComponentChildren; children?: ComponentChildren }) {
  return <header class="head"><div><h1>{title}</h1>{text && <p class="soft">{text}</p>}</div>{children}</header>;
}

/** Pictures of 24 by 24, drawn with lines. */
const ICONS = {
  water: <path d="M12 3c3.5 4.6 6 7.7 6 11a6 6 0 0 1-12 0c0-3.3 2.5-6.4 6-11z" />,
  gas: <path d="M12 3c1 3.5 5.5 6 5.5 11a5.5 5.5 0 0 1-11 0c0-2 1-3.5 2-4.5.3 1.5 1 2.3 2 2.5-.5-3 .3-6.5 1.5-9z" />,
  energy: <path d="M13 3 6 13.5h5L10.5 21 18 10.5h-5z" />,
  other: <><circle cx="12" cy="12" r="8.5" /><path d="m12 12 3.5-3.5" /></>,
  history: <path d="M4 20V11M9.3 20V5M14.7 20v-7M20 20V8" />,
  device: <><rect x="4" y="4" width="16" height="16" rx="3" /><circle cx="12" cy="12" r="3.5" /></>,
  plus: <path d="M12 5v14M5 12h14" />, minus: <path d="M5 12h14" />,
  up: <path d="m5.5 15 6.5-6.5 6.5 6.5" />, down: <path d="m5.5 9 6.5 6.5L18.5 9" />,
  back: <path d="M14.5 5 8 12l6.5 7" />, next: <path d="m9.5 6 6 6-6 6" />,
  photo: <><path d="M9 6l1.5-2h3L15 6h4a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z" /><circle cx="12" cy="12.5" r="3.5" /></>,
  globe: <><circle cx="12" cy="12" r="8.5" /><path d="M3.5 12h17M12 3.5c5 5 5 12 0 17M12 3.5c-5 5-5 12 0 17" /></>,
  meter: <><circle cx="12" cy="12" r="8" /><path d="m12 12 3.5-3.5M12 6.8v.01M17.2 12h.01M6.8 12h.01" /></>,
  scan: <path d="M4 8V5.5A1.5 1.5 0 0 1 5.5 4H8M16 4h2.5A1.5 1.5 0 0 1 20 5.5V8M20 16v2.5a1.5 1.5 0 0 1-1.5 1.5H16M8 20H5.5A1.5 1.5 0 0 1 4 18.5V16M8 12h8" />,
  plug: <path d="M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0zM12 17v4" />,
  network: <path d="M2.5 9a14 14 0 0 1 19 0M5.8 12.6a9 9 0 0 1 12.4 0M9 16.1a4.3 4.3 0 0 1 6 0M12 19.5h.01" />,
  pulse: <path d="M3 12h4l3-7 4 14 3-7h4" />,
  log: <path d="M6 3.5h12v17H6zM9 8.5h6M9 12h6M9 15.5h4" />,
  lock: <><rect x="5" y="11" width="14" height="9" rx="2" /><path d="M8 11V8a4 4 0 0 1 8 0v3" /></>,
};
export type IconName = keyof typeof ICONS;
export const Icon = ({ name }: { name: IconName }) => <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">{ICONS[name]}</svg>;

/** The name of the project, whatever the device is called. */
export const PROJECT = 'MeterWink';
/** With its logo: the dial of a meter, whose window of digits winks. */
export const Brand = () => <a class="brand" href="#meter">
  <svg viewBox="0 0 64 64" aria-hidden="true">
    <circle cx="32" cy="32" r="29" fill="currentColor" /><rect class="window" x="9" y="21" width="46" height="22" rx="11" />
    <circle cx="22" cy="32" r="5.5" fill="currentColor" /><path class="wink" d="M34 30q6.5 7.5 13 0" />
  </svg>
  <span>{PROJECT}</span>
</a>;

/** The top of an inner page on a phone: the way back, a title on one line, and what can be done. */
export const TopBar = ({ back, label, title, children }: { back: string; label: string; title: string; children?: ComponentChildren }) => <header class="topbar">
  <a href={back} aria-label={label}><Icon name="back" /></a><h1>{title}</h1>{children}
</header>;

export const Loading = () => <section class="loading late" role="status" aria-label={t`Loading`}><i /><i /><i /></section>;
/** The same for a part of a page. */
export const Wait = () => <div class="late" role="status"><p class="soft busy-text">{t`Loading`}…</p></div>;
