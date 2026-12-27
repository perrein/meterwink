// The forms of the settings: what someone changes is only sent when they save it.

import { effect, signal } from '@preact/signals';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';
import { get, put, type Config } from '../base/api';
import { t } from '../base/i18n';
import { leaving, loadConfig, refresh, unsaved, type Changes } from '../base/store';
import { Button, Dialog, tell } from './ui';

/** Changes a part of the settings. Others may have changed since the page was opened. */
export async function saveSettings(part: Partial<Config>) {
  await put('config', { ...await get<Config>('config'), ...part });
  await Promise.all([loadConfig(), refresh()]);
  tell(t`Settings saved`);
}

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

/** Appears at the end of a form as soon as something is changed in it. */
export function SaveBar({ changed, save, undo }: { changed: boolean; save: () => Promise<unknown>; undo: () => void }) {
  const latest = useRef(save);
  latest.current = save;
  // At once: someone may leave right after saving.
  useLayoutEffect(() => {
    if (!changed) return;
    const mine: Changes = { save: () => latest.current() };
    unsaved.value = [...unsaved.peek(), mine];
    return () => { unsaved.value = unsaved.peek().filter(other => other !== mine); };
  }, [changed]);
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

// The browser asks by itself when the whole page is closed.
const ask = (e: Event) => e.preventDefault();
const asking = signal(false);
effect(() => { asking.value = unsaved.value.length > 0; });
effect(() => { if (asking.value) addEventListener('beforeunload', ask); else removeEventListener('beforeunload', ask); });
