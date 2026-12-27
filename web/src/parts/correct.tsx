// What the meter really shows, typed by someone.

import { useState } from 'preact/hooks';
import { put, type ValueConfig } from '../base/api';
import { POINT, t, typed } from '../base/i18n';
import { readNow } from '../base/store';
import { Button, Dialog, Field, tell } from './ui';

export function Correct({ config, value, close, done }: { config: ValueConfig; value: string | number | null; close: () => void; done?: () => Promise<unknown> }) {
  const [text, setText] = useState(value === null ? '' : String(value).replace('.', POINT));
  const save = async () => {
    const typedValue = typed(text);
    if (typedValue === null) throw new Error(t`Enter a number, such as 530.008.`);
    await put('value', { id: config.id, value: typedValue });
    close();
    tell(t`Value corrected`);
    await (done ?? readNow)();
  };
  return <Dialog close={close}>
    <h2>{t`Correct the value`}{config.name && `: ${config.name}`}</h2>
    <p class="soft">{t`Each reading is compared to the previous one. Enter what the meter really shows.`}</p>
    <form class="stack" onSubmit={e => e.preventDefault()}>
      <Field label={t`Value of the meter, in ${config.unit}`}>
        <input inputMode="decimal" autocomplete="off" value={text} onInput={e => setText(e.currentTarget.value)} />
      </Field>
      <div class="actions">
        <Button act={close}>{t`Cancel`}</Button>
        <Button kind="main" type="submit" act={save}>{t`Correct the value`}</Button>
      </div>
    </form>
  </Dialog>;
}
