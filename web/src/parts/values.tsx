// What concerns the choice between several values of one meter.

import { t } from '../base/i18n';
import { choose, chosen, config } from '../base/store';
import { Segments } from './ui';

/** Shows nothing when there is only one value. */
export function ValueTabs() {
  const values = config.value?.values ?? [];
  if (values.length < 2 || !chosen.value) return null;
  return <Segments label={t`Value`} names={Object.fromEntries(values.map(({ id, name }) => [id, name]))} value={chosen.value.id} set={choose} />;
}
