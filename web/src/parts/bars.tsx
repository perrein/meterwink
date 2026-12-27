import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';
import type { ValueConfig } from '../base/api';
import { amountText, large, largeUnit, t } from '../base/i18n';
import { Count } from './ui';
import type { Usage } from '../base/usage';

export interface Bar { from: number; to: number; label: string; name: string }

/** The sum between two times, or null if nothing is known. */
function total(usage: Usage, from: number, to: number): number | null {
  const parts = usage.filter(([time]) => time >= from && time < to);
  return parts.length ? parts.reduce((sum, [, value]) => sum + value, 0) : null;
}

/** What was used in each bar. Pointing at one shows its amount above, instead of the sum. */
export function Bars({ usage, bars, title, of, children }: { usage: Usage; bars: Bar[]; title: string; of: ValueConfig; children?: ComponentChildren }) {
  const [active, setActive] = useState<number | null>(null);
  const values = bars.map(bar => total(usage, bar.from, bar.to));
  const most = Math.max(...values.map(value => value ?? 0));
  const known = values.some(value => value !== null);
  const chosen = active === null ? null : bars[active];
  const value = chosen ? values[active!] ?? null : known ? values.reduce<number>((sum, one) => sum + (one ?? 0), 0) : null;
  return <>
    <div class="heading">
      <div class="total">
        <span class="soft">{chosen?.name ?? title}</span>
        <strong>{value === null ? '–' : <><Count value={value} format={value => large(value, of)} /> <small>{largeUnit(value, of)}</small></>}</strong>
      </div>
      {children}
    </div>
    {known ? <div class="bars" onPointerLeave={() => setActive(null)}>
      {bars.map((bar, i) => {
        const show = () => setActive(i), one = values[i] ?? null;
        return <button key={i} type="button" class={i === active ? 'active' : undefined} onPointerEnter={show} onFocus={show} onBlur={() => setActive(null)}
          aria-label={`${bar.name}: ${one === null ? t`no reading` : amountText(one, of)}`}>
          <span class="bar"><i style={{ height: `${most ? 100 * (one ?? 0) / most : 0}%` }} /></span>
          <span class="label">{bar.label}</span>
        </button>;
      })}
    </div> : <p class="empty">{t`Nothing for this period yet. The use appears after two hours of readings.`}</p>}
  </>;
}
