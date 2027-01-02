// A screen of the settings: what matters at a glance, then one line for each setting. A line only tells its name and its
// value. What explains and changes it comes when it is opened.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';
import type { Config, State } from '../base/api';
import { inside, t } from '../base/i18n';
import { detail, open } from '../base/store';
import { Icon } from './ui';

/** What each part of the settings gets. */
export interface PartProps { device: State; settings: Config }

interface LineProps {
  /** In the address of the line. */
  id: string;
  name: string;
  value?: ComponentChildren;
  /** Whether someone should look at it. */
  warns?: boolean;
  /** One or two sentences. */
  help?: ComponentChildren;
  /** With a switch, which can be used without opening the line. */
  on?: boolean;
  set?: (on: boolean) => void;
  /** Whether the switch cannot be used. */
  stuck?: boolean;
  /** What is most often done, without opening the line. */
  quick?: ComponentChildren;
  children?: ComponentChildren;
}

export function Line({ id, name, value, warns, help, on, set, stuck, quick, children }: LineProps) {
  const opened = detail.value === id, element = useRef<HTMLElement>(null);
  // For someone who was sent here from elsewhere too, once the page is there.
  useEffect(() => {
    if (!opened) return;
    const timer = setTimeout(() => element.current?.scrollIntoView({ block: 'nearest' }), 50);
    return () => clearTimeout(timer);
  }, [opened]);
  const flip = () => open(opened ? '' : id);
  return <section ref={element} class={opened ? 'line open' : 'line'}>
    <div>
      <h2><button type="button" aria-expanded={opened} onClick={flip}>
        <strong>{name}</strong>{(value || warns) && <span class={warns ? 'warns' : undefined}>{value}</span>}{!set && <Icon name="next" />}
      </button></h2>
      {quick}
      {set && <input type="checkbox" role="switch" class="switch" aria-label={name} checked={on} disabled={stuck} onChange={e => {
        const wanted = e.currentTarget.checked;
        // It only moves once this is so: some ask first.
        e.currentTarget.checked = !!on;
        set(wanted);
      }} />}
    </div>
    {opened && <div class="inner">{help && <p class="soft">{help}</p>}{children}</div>}
  </section>;
}

export const Lines = ({ children }: { children: ComponentChildren }) => <div class="lines-of">{children}</div>;

/** Lines that few people need. `names`: theirs, by `id`, so that nobody has to guess what is there. */
export function Rest({ names, children }: { names: Record<string, string>; children: ComponentChildren }) {
  const [wanted, want] = useState(false), shown = wanted || detail.value in names;
  const all = Object.values(names).map((name, i) => i ? inside(name) : name).join(', ');
  return <>
    {shown && children}
    <button type="button" class="rest" aria-expanded={shown} onClick={() => { if (shown && detail.value in names) open(''); want(!shown); }}>
      {shown ? t`Fewer settings` : t`More: ${all}`}
    </button>
  </>;
}

/** What is known at once, and what is most often done. */
export const Glance = ({ facts, children }: { facts: [value: ComponentChildren, name: string][]; children?: ComponentChildren }) => <div class="glance">
  <dl>{facts.map(([value, name]) => <div key={name}><dt>{name}</dt><dd class={typeof value === 'string' && value.length > 11 ? 'long' : undefined}>{value}</dd></div>)}</dl>
  {children && <div class="actions">{children}</div>}
</div>;
