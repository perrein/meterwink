// Days side by side.

import { useMemo } from 'preact/hooks';
import type { ValueConfig } from '../base/api';
import { amountText, large, largeUnit, t, weekday } from '../base/i18n';
import { dayOf, hourly, startOfDay, type Hours } from '../base/usage';

/** The last seven days. */
export function Week({ value, hours }: { value: ValueConfig; hours: Hours }) {
  // Once more each day, even if nothing is read.
  const days = useMemo(() => { const usage = hourly(hours); return Array.from({ length: 7 }, (_, i) => dayOf(usage, 6 - i)); }, [hours, startOfDay()]);
  const totals = days.map(day => day.total), known = totals.filter(total => total !== null), most = Math.max(...known);
  const sum = known.reduce((sum, one) => sum + one, 0);
  return <>
    <h2>{known.length ? t`These 7 days, ${`${large(sum, value)} ${largeUnit(sum, value)}`}` : t`These 7 days`}</h2>
    {!known.length ? <p class="soft">{t`Nothing yet. The use appears after two hours of readings.`}</p> : <div class="week">
      {days.map(({ from, total }, i) => <a key={from} href={`#history/${from}`} class={i === 6 ? 'on' : undefined}
        aria-label={`${weekday(from)} ${total === null ? t`no reading` : amountText(total, value)}`}>
        <strong>{total === null ? '–' : large(total, value)}</strong>
        <i style={{ height: `${most > 0 ? (total ?? 0) / most * 9 : 0}rem` }} />
        <span>{i === 6 ? t`today` : weekday(from)}</span>
      </a>)}
    </div>}
    <a href="#history">{t`See each hour of the week`}</a>
  </>;
}
