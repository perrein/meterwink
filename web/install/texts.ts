// The texts of this page only. The others are in ../src/languages, which the firmware has too.

import { CODE, texts } from '../src/base/i18n';

const OWN = {
  fr: () => import('./languages/fr'),
  de: () => import('./languages/de'),
  es: () => import('./languages/es'),
  it: () => import('./languages/it'),
};

if (CODE !== 'en') Object.assign(texts, (await OWN[CODE]()).default);
