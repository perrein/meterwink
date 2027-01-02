// What can be adjusted in how the values are read.

import { useState } from 'preact/hooks';
import { call, type Config, type ValueConfig } from '../base/api';
import { Pick } from './care';
import { addModel, Catalogue } from './catalogue';
import { Typed } from '../parts/form';
import { t } from '../base/i18n';
import { refresh, state } from '../base/store';
import { Button, More, Row, Toggle, tell } from '../parts/ui';
import { ValueChips, type Work } from '../setup/work';

/** Adds and removes models. */
function Models({ used }: { used: string[] }) {
  const { digit_models = [], needle_models = [], included_models = [] } = state.value ?? {};
  const added = [...digit_models, ...needle_models].filter(name => !included_models.includes(name));
  const add = async (file: File) => {
    try { await addModel(file.name.replace(/\.tflite$/, ''), file); } catch (error) { tell((error as Error).message); }
  };
  const remove = async (name: string) => { await call('DELETE', `model/${name}`); await refresh(); };
  return <>
    <h3>{t`Other models`}</h3>
    {added.length > 0 && <div>{added.map(name => <Row key={name} label={name} text={used.includes(name) ? t`in use` : t`on the device`}>
      <Button disabled={used.includes(name)} aria-label={t`Remove ${name}`} act={() => remove(name)}>{t`Remove`}</Button>
    </Row>)}</div>}
    <Catalogue />
    <Pick accept=".tflite" label={t`Add a file`} pick={add} />
  </>;
}

export type Rule = ValueConfig['meter']['unreadable'];
/** What happens to a digit that cannot be read, in short and in full. */
export const UNREADABLE: Record<Rule, [string, string]> = {
  replace_start: [t`replace it at the start only`, t`The first digits hardly ever change: the last one known stays, or 0 if it was never read. Elsewhere, the reading is refused.`],
  replace_all: [t`always replace it`, t`The last digit known stays, or 0 if it was never read. If more than half are unreadable, the reading is refused.`],
  refuse: [t`refuse the reading`, t`The last value stays until all digits can be read.`],
};

/** The highest increase, as a number that people know: of a meter in an hour, or between two readings. */
export function limitOf({ meter: { rate_limit: limit } }: ValueConfig): { most: number; hourly: boolean } | null {
  if (typeof limit !== 'object') return null;
  return 'per_minute' in limit ? { most: Math.round(limit.per_minute * 6000) / 100, hourly: true } : { most: limit.per_reading, hourly: false };
}

/** What is refused, and what is corrected. */
function Rules({ value, change }: { value: ValueConfig; change: () => void }) {
  const { meter } = value, limit = limitOf(value);
  /** Kept here while there is no limit. */
  const [hourly, setHourly] = useState(limit?.hourly ?? true);
  const set = (most: number, hourly: boolean) => {
    meter.rate_limit = !(most > 0) ? 'off' : hourly ? { per_minute: most / 60 } : { per_reading: most };
    setHourly(hourly);
    change();
  };
  const flag = (label: string, text: string, key: 'use_previous' | 'allow_decrease' | 'repair_doubtful') =>
    <Toggle label={label} text={text} value={meter[key]} set={value => { meter[key] = value; change(); }} />;
  return <div>
    <Row label={t`If a digit cannot be read`} text={UNREADABLE[meter.unreadable][1]} control wide>
      <select value={meter.unreadable} onChange={e => { meter.unreadable = e.currentTarget.value as Rule; change(); }}>
        {Object.entries(UNREADABLE).map(([rule, [name]]) => <option key={rule} value={rule}>{name}</option>)}
      </select>
    </Row>
    {flag(t`Compare with the value before`, t`An impossible value is refused, and the last one stays.`, 'use_previous')}
    {meter.use_previous && <>
      {flag(t`Accept that the value decreases`, t`For a meter that can turn backwards`, 'allow_decrease')}
      <Row label={t`Highest flow, in ${value.unit}`} text={t`Above, the reading is refused.`}>
        <Typed type="number" min={0} step="any" placeholder={t`no limit`} aria-label={t`Highest flow, in ${value.unit}`} value={limit?.most ?? ''} set={text => set(Number(text), hourly)} />
        <select aria-label={t`Counted`} value={hourly ? 'hour' : 'reading'} onChange={e => set(limit?.most ?? 0, e.currentTarget.value === 'hour')}>
          <option value="hour">{t`per hour`}</option>
          <option value="reading">{t`per reading`}</option>
        </select>
      </Row>
      {flag(t`Correct doubtful digits`, t`If the value is impossible, the last digits known replace those that the models hesitate on.`, 'repair_doubtful')}
    </>}
  </div>;
}

type Chosen = Pick<Config, 'digit_model' | 'second_digit_model' | 'third_digit_model' | 'needle_model'>;
function usualModels(): Chosen {
  /** Our own ones, which the firmware names in this order. */
  const ours = state.value?.included_models ?? [], [first = '', second = ''] = ours.filter(name => name.startsWith('dig-'));
  return { digit_model: first, second_digit_model: second, third_digit_model: '', needle_model: ours.find(name => name.startsWith('ana-')) ?? '' };
}
/** Whether others than our own models are chosen. */
export const isUnusual = (chosen: Chosen) => {
  const usual = usualModels();
  return usual.digit_model !== '' && (Object.keys(usual) as (keyof Chosen)[]).some(key => chosen[key] !== usual[key]);
};

/** Chooses the models, adds and removes some. */
export function ModelChoice({ chosen, set }: { chosen: Chosen; set: (part: Partial<Chosen>) => void }) {
  const { digit_models = [], needle_models = [] } = state.value ?? {};
  const model = (label: string, names: string[], key: keyof Chosen) => names.length > 1 && <Row label={label} control>
    <select value={chosen[key]} onChange={e => {
      const before = chosen[key], wanted = e.currentTarget.value, part: Partial<Chosen> = { [key]: wanted };
      // The same model twice would bring nothing: they swap.
      for (const other of ['digit_model', 'second_digit_model', 'third_digit_model'] as const) if (wanted && other !== key && chosen[other] === wanted) part[other] = before;
      set(part);
    }}>{names.map(name => <option key={name} value={name}>{name || t`none`}</option>)}</select>
  </Row>;
  // Not the first one, which must stay.
  const others = ['', ...digit_models.filter(name => name !== chosen.digit_model)];
  return <>
    <div>
      {model(t`Model for the digits`, digit_models, 'digit_model')}
      {digit_models.length > 1 && model(t`Second opinion on the digits`, others, 'second_digit_model')}
      {digit_models.length > 2 && model(t`Third opinion on the digits`, others, 'third_digit_model')}
      {model(t`Model for the needles`, needle_models, 'needle_model')}
    </div>
    {isUnusual(chosen) && <div class="actions"><button type="button" onClick={() => set(usualModels())}>{t`Back to the default models`}</button></div>}
    <Models used={[chosen.digit_model, chosen.second_digit_model, chosen.third_digit_model, chosen.needle_model]} />
  </>;
}

/** The options of the value being worked on, and the models of all. */
export function Options({ work, change }: { work: Work; change: () => void }) {
  const { draft } = work, value = draft.values[work.current]!, { meter } = value;
  const numeric = (value: number | string, set: (value: number) => void, min: number, max: number | undefined, step: number | 'any') =>
    <Typed type="number" value={value} min={min} max={max} step={step} set={text => { if (text) { set(Number(text)); change(); } }} />;
  const flag = (label: string, key: 'extended_resolution' | 'ignore_leading_unreadable' | 'check_digit_changes', text?: string) =>
    <Toggle label={label} text={text} value={meter[key]} set={value => { meter[key] = value; change(); }} />;

  return <>
    {draft.values.length > 1 && <ValueChips work={work} choose={place => { work.current = place; change(); }} />}
    <div key={value.id}>
      <Row label={t`The meter counts`} control>
        <select value={value.kind} onChange={e => { value.kind = e.currentTarget.value as ValueConfig['kind']; change(); }}>
          <option value="water">{t`Water`}</option>
          <option value="gas">{t`Gas`}</option>
          <option value="energy">{t`Energy`}</option>
          <option value="other">{t`Something else`}</option>
        </select>
      </Row>
      <Row label={t`Unit`} control><Typed value={value.unit} maxLength={6} set={unit => { value.unit = unit; change(); }} /></Row>
    </div>
    <h3>{t`What is accepted`}</h3>
    <Rules key={`rules ${value.id}`} value={value} change={change} />
    <div>
      <Row label={t`Photos at most for one reading`} text={t`Another one is taken at once when a reading is refused.`} control>{numeric(draft.attempts, v => { draft.attempts = v; }, 1, 5, 1)}</Row>
    </div>
    <More title={t`Advanced settings`}>
      <div>
        {flag(t`Add a digit from the position of the last digit or needle`, 'extended_resolution')}
        <Row label={t`Move the decimal point to the right by`} control>{numeric(meter.decimal_shift, v => { meter.decimal_shift = v; }, -9, 9, 1)}</Row>
        <Row label={t`The last drum starts to turn when the needle is past`} control>
          {numeric(meter.drum_change_start / 10, v => { meter.drum_change_start = Math.round(v * 10); }, 0, 9.9, .1)}
        </Row>
        {flag(t`The display is blank before the number`, 'ignore_leading_unreadable', t`These places do not count as unreadable digits.`)}
        {flag(t`Correct inconsistent changes of digits`, 'check_digit_changes')}
      </div>
      {draft.values.length > 1 && <h3>{t`For all values`}</h3>}
      <ModelChoice chosen={draft} set={part => { Object.assign(draft, part); change(); }} />
    </More>
  </>;
}
