// The choice of the language.

import { put } from '../base/api';
import { saveSettings } from './form';
import { CODE, LANGUAGES, keepLanguage, t } from '../base/i18n';
import { Line } from './lines';
import { Button, Icon, tell } from './ui';

/** Small enough for the corner of a page. `set` is told what was chosen. */
export const LanguageMenu = ({ set }: { set: (code: string) => void }) => <label class="language">
  <Icon name="globe" />
  <select aria-label={t`Language`} value={CODE} onChange={e => set(e.currentTarget.value)}>
    {Object.entries(LANGUAGES).map(([code, name]) => <option key={code} value={code} lang={code}>{name}</option>)}
  </select>
</label>;

/** For the device, on the page where it gets its first network. */
export const DeviceLanguage = () => <LanguageMenu set={code => {
  put('language', code).then(() => keepLanguage(code)).catch(error => tell(error.message));
}} />;

export function LanguageLine({ language }: { language: string }) {
  const choice = (code: string, name: string) => <Button key={code} lang={code || undefined} aria-pressed={language === code} act={() => saveSettings({ language: code })}>{name}</Button>;
  return <Line id="language" name={t`Language`} value={language ? LANGUAGES[CODE] : t`automatic`} help={t`Of these pages, for everyone who opens them.`}>
    <div class="languages" role="group" aria-label={t`Language`}>
      {choice('', t`Automatic`)}
      {Object.entries(LANGUAGES).map(([code, name]) => choice(code, name))}
    </div>
    <p class="soft">{t`With “Automatic”, each phone or computer shows its own language. The names in Home Assistant stay in English.`}</p>
  </Line>;
}
