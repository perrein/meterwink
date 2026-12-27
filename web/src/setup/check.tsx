// The third step of the setup: a first reading, and what can be adjusted.

import { Fragment } from 'preact';
import { useEffect, useState } from 'preact/hooks';
import { image, post, type Last, type ValueConfig } from '../base/api';
import { Correct } from '../parts/correct';
import { Counter, Crops, Problem, Unread } from '../parts/counter';
import { t } from '../base/i18n';
import { Options } from '../device/options';
import { loadDemo, onDemo } from '../base/demo';
import { refresh } from '../base/store';
import { Button } from '../parts/ui';
import { save, type StepProps } from './work';

const CORRECTABLE = ['decreased', 'decreased_too_fast', 'increased_too_fast'];

export function CheckStep({ head, work, change, first, next, show }: StepProps) {
  const { draft } = work;
  const [result, setResult] = useState<{ last: Last[]; photo: ImageBitmap | null; values: ValueConfig[] } | null>(null);
  const [failed, setFailed] = useState('');
  const [busy, setBusy] = useState(true);
  const [correcting, setCorrecting] = useState<{ config: ValueConfig; value: string } | null>(null);
  const read = async () => {
    setBusy(true);
    setFailed('');
    try {
      await save(work);
      const read = await post<Last[]>('read'), last = read.map((last, i) => work.demo && !i ? onDemo(last, draft.values[0]!) : last);
      const photo = work.demo ? await loadDemo() : last[0]?.seen ? await image('GET', 'last.jpg') : null;
      setResult({ last, photo, values: structuredClone(draft.values) });
    } catch (error) {
      setFailed((error as Error).message);
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => { void read(); }, []);
  const finish = async () => {
    await save(work);
    await refresh();
    next();
  };

  return <div class="work check">
    <div class="view-side" aria-live="polite" aria-busy={busy}>
      {head}
      {failed && <p class="message">{failed}</p>}
      {!result && !failed && <p class="empty busy-text">{t`Reading the meter…`}</p>}
      {!failed && result?.last.map((last, i) => {
        const config = result.values[i]!;
        return <Fragment key={last.id}>
          <Problem last={last} quiet />
          <section class={busy ? 'busy-text' : undefined}>
            {result.values.length > 1 && <h2>{config.name}</h2>}
            {!last.seen ? <h2>{t`No value`}</h2> : last.raw && <><Counter value={last.raw} config={config} photo={result.photo} last={last} /><Unread config={config} last={last} /></>}
            {result.photo && last.seen && (!last.raw || [...last.seen.digits, ...last.seen.needles].includes(null)) && <Crops photo={result.photo} last={last} config={config} />}
            {(last.guessed || CORRECTABLE.includes(last.status)) && <Button act={() => setCorrecting({ config, value: last.raw })}>{t`Correct the value`}</Button>}
          </section>
        </Fragment>;
      })}
      <div class="dock">
        <Button act={() => show('frames')}>{t`Back`}</Button>
        <Button kind="main" act={finish}>{first ? t`Yes, go on` : t`Yes, save`}</Button>
      </div>
    </div>
    <section class="panel">
      <h2>{t`Otherwise, change this`}</h2>
      <Options work={work} change={change} />
      <Button act={read}>{t`Read again with these options`}</Button>
    </section>
    {correcting && <Correct {...correcting} close={() => setCorrecting(null)} done={read} />}
  </div>;
}
