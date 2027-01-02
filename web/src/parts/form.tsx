// The forms of the settings: what someone changes is only sent when they save it.

import { effect, signal } from '@preact/signals';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';
import { get, put, type Config, type ValueConfig } from '../base/api';
import { t, written } from '../base/i18n';
import { config, leaving, loadConfig, readNow, refresh, setChanging, unsaved, type Changes } from '../base/store';
import { Button, Dialog, tell, told } from './ui';

/** Changes a part of the settings. Others may have changed since the page was opened. */
export async function saveSettings(part: Partial<Config>) {
  await keep();
  await put('config', { ...await get<Config>('config'), ...part });
  await Promise.all([loadConfig(), refresh()]);
  tell(t`Settings saved`);
}

/** How long after the last change it is sent, in milliseconds: a slider changes many times in a row. */
const PAUSE = 300;
/** What the device does not have yet. */
let waiting: Partial<Config> = {};
let timer = 0;
let sending: Promise<void> | null = null;
/** What to put back if someone does not want the last change after all. */
let undo: Partial<Config> = {};
/** What the last change was about. */
let about = '';
/** The places where two settings differ. */
function differing(a: unknown, b: unknown, at = ''): string {
  if (a === b) return '';
  if (!a || !b || typeof a !== 'object' || typeof b !== 'object') return `${at} `;
  const one = a as Record<string, unknown>, other = b as Record<string, unknown>;
  return [...new Set([...Object.keys(one), ...Object.keys(other)])].map(key => differing(one[key], other[key], `${at}/${key}`)).join('');
}

/** Sends what waits. It resolves once the device has everything. */
export async function keep(): Promise<void> {
  clearTimeout(timer);
  if (sending) { await sending; return keep(); }
  const part = waiting, back = undo;
  if (!Object.keys(part).length) return;
  waiting = {};
  sending = (async () => {
    await put('config', { ...await get<Config>('config'), ...part });
    // What was changed in the meantime is still to come.
    setChanging(waiting);
    await Promise.all([loadConfig(), refresh()]);
    if (Object.keys(back).length) tell(t`Saved`, () => { change(back, true); }); else tell('');
  })().catch(async error => {
    setChanging(waiting = {});
    await loadConfig().catch(() => {});
    tell((error as Error).message);
  }).finally(() => { sending = null; });
  await sending;
}

/** Changes a part of the settings at once: the page shows it, and the device gets it a moment later. */
export function change(part: Partial<Config>, back = false) {
  const now = config.peek()!, keys = Object.keys(part) as (keyof Config)[];
  const old: Partial<Config> = Object.fromEntries(keys.map(key => [key, now[key]])), where = differing(old, part);
  if (!where) return;
  // A slider that moves is one change, from where it was at first.
  const same = where === about && (told() || sending || Object.keys(waiting).length > 0);
  undo = back ? {} : same ? undo : old;
  about = back ? '' : where;
  waiting = { ...waiting, ...part };
  setChanging(waiting);
  clearTimeout(timer);
  timer = setTimeout(keep, PAUSE);
}
/** The same for one of the numbers that the meter shows. */
export const changeValue = (id: string, part: (value: ValueConfig) => Partial<ValueConfig>) =>
  change({ values: config.peek()!.values.map(value => value.id === id ? { ...value, ...part(value) } : value) });
addEventListener('visibilitychange', () => { if (document.hidden) void keep(); });

/** Reads the meter with the settings that were just changed. */
export const readWithThem = async () => { await keep(); await readNow(); };

/** What the inputs of a form change, before it is saved. */
export function useForm<T extends object>(initial: T) {
  const [form, setForm] = useState(initial);
  const stored = JSON.stringify(initial);
  const undo = () => setForm(initial);
  // The device may also store something a little different from what was typed. Not when the form appears: a browser
  // fills in a password at once.
  const seen = useRef(stored);
  useEffect(() => { if (seen.current !== stored) { seen.current = stored; undo(); } }, [stored]);
  const change = (part: Partial<T>) => setForm(form => ({ ...form, ...part }));
  const text = (key: keyof T, maxLength: number) => ({
    value: String(form[key] ?? ''), maxLength, autocapitalize: 'none' as const, autocomplete: 'off' as const, spellcheck: false,
    onInput: (e: { currentTarget: HTMLInputElement | HTMLTextAreaElement }) => change({ [key]: e.currentTarget.value.trim() } as Partial<T>),
  });
  // The device never gives secrets back. An empty one means that nobody typed any.
  const secret = (key: keyof T, known: boolean) => ({
    ...text(key, 256), type: 'password' as const, autocomplete: 'new-password' as const, placeholder: known ? t`unchanged` : '',
    onInput: (e: { currentTarget: HTMLInputElement }) => change({ [key]: e.currentTarget.value || undefined } as Partial<T>),
  });
  return { form, change, text, secret, undo, changed: JSON.stringify(form) !== stored };
}

/** So that someone who leaves is asked what to do with the changes of a form. */
export function useUnsaved(changed: boolean, save: () => Promise<unknown>) {
  const latest = useRef(save);
  latest.current = save;
  // At once: someone may leave right after saving.
  useLayoutEffect(() => {
    if (!changed) return;
    const mine: Changes = { save: () => latest.current() };
    unsaved.value = [...unsaved.peek(), mine];
    return () => { unsaved.value = unsaved.peek().filter(other => other !== mine); };
  }, [changed]);
}

/** Appears at the end of a form as soon as something is changed in it. */
export function SaveBar({ changed, save, undo }: { changed: boolean; save: () => Promise<unknown>; undo: () => void }) {
  useUnsaved(changed, save);
  return changed ? <div class="save-bar" role="group" aria-label={t`Your changes`}>
    <p>{t`Not saved`}</p>
    <Button act={undo}>{t`Cancel`}</Button>
    <Button kind="main" type="submit" act={save}>{t`Save`}</Button>
  </div> : null;
}

/** Asks what to do with the changes of a page that someone leaves. */
export function Leaving() {
  const to = leaving.value;
  if (to === null) return null;
  const go = () => { unsaved.value = []; leaving.value = null; location.hash = to; };
  return <Dialog close={() => { leaving.value = null; }}>
    <h2>{t`Save your changes?`}</h2>
    <p class="soft">{t`Without this, they are lost when you leave this page.`}</p>
    <div class="actions">
      <Button act={go}>{t`Do not save`}</Button>
      <Button kind="main" act={async () => { for (const changes of unsaved.peek()) await changes.save(); go(); }}>{t`Save`}</Button>
    </div>
  </Dialog>;
}

/** An input that keeps what is being typed, even when it is not a value yet, such as `1.` */
type TypedProps = { type?: 'number'; value: string | number; min?: number; max?: number; step?: number | 'any'; maxLength?: number; placeholder?: string; set: (text: string) => void };
export function Typed({ value, set, ...more }: TypedProps) {
  // The types of Preact want to know the kind of input in advance.
  const rest: object = more;
  const [text, setText] = useState<string | null>(null);
  return <input {...rest} value={text ?? value} onInput={e => { setText(e.currentTarget.value); set(e.currentTarget.value.trim()); }} onBlur={() => setText(null)} />;
}

/** An input that is saved once it is left, or with the Enter key. */
type WrittenProps = { value: string | number; number?: [least: number, most: number]; maxLength?: number; placeholder?: string; 'aria-label'?: string; inputMode?: 'decimal' | 'numeric'; set: (text: string) => void };
export function Written({ value, number, set, ...more }: WrittenProps) {
  const [text, setText] = useState<string | null>(null);
  const latest = useRef<() => void>(() => {});
  latest.current = () => {
    if (text === null) return;
    const wanted = number ? text.trim().replace(',', '.') : text.trim();
    setText(null);
    if (wanted === String(value)) return;
    if (number && wanted && !(Number(wanted) >= number[0] && Number(wanted) <= number[1])) { tell(t`From ${written(String(number[0]))} to ${written(String(number[1]))}.`); return; }
    set(wanted);
  };
  // Also when its line is closed, or the page left.
  useEffect(() => () => latest.current(), []);
  return <input {...more} value={text ?? (number ? written(String(value)) : value)} autocapitalize="none" autocomplete="off" spellcheck={false} onInput={e => setText(e.currentTarget.value)}
    onBlur={() => latest.current()} onKeyDown={e => { if (e.key === 'Enter') { e.preventDefault(); e.currentTarget.blur(); } }} />;
}

// The browser asks by itself when the whole page is closed.
const ask = (e: Event) => e.preventDefault();
const asking = signal(false);
effect(() => { asking.value = unsaved.value.length > 0; });
effect(() => { if (asking.value) addEventListener('beforeunload', ask); else removeEventListener('beforeunload', ask); });
