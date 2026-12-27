// The last readings, as a table.

import type { Past, ValueConfig } from '../base/api';
import { amountText, clock, t, written } from '../base/i18n';
import { PROBLEMS } from './counter';
import { history } from '../base/store';

export type Reading = Past['readings'][number];

/** The newest first. */
export const readingsOf = (id: string): Reading[] =>
  history.value?.values.find(past => past.id === id)?.readings.toReversed() ?? [];

export function changeOf({ change }: Reading, value: ValueConfig) {
  const text = amountText(Math.max(0, change), value), nothing = amountText(0, value);
  return text === nothing ? nothing : `+${text}`;
}

/** Why there is no value, in a few words. */
export const failureOf = ({ status }: Reading) => status === 'decreased' ? t`Lower value` : PROBLEMS[status]?.[0] ?? status;

export function Readings({ value, most }: { value: ValueConfig; most: number }) {
  const readings = readingsOf(value.id).slice(0, most);
  if (!readings.length) return <p class="soft">{t`None since the device started.`}</p>;
  return <table class="readings"><tbody>{readings.map((reading, i) => <tr key={reading.time ?? `n${i}`}>
    <th scope="row">{reading.time ? clock(reading.time * 1000) : '–'}</th>
    {reading.status === 'valid' ? <>
      <td>{reading.value ? `${written(reading.value)} ${value.unit}` : '–'}</td>
      <td>{changeOf(reading, value)}</td>
    </> : <>
      <td colSpan={2}><a href={`#reading/${reading.time ?? ''}`}><i class="dot warning" />{failureOf(reading)}</a></td>
    </>}
  </tr>)}</tbody></table>;
}
