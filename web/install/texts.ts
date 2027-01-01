// The texts of this page only. The others are in ../src/languages, which the firmware has too.

import { CODE, listed, texts } from '../src/base/i18n';

const OWN = {
  fr: () => import('./languages/fr'),
  de: () => import('./languages/de'),
  es: () => import('./languages/es'),
  it: () => import('./languages/it'),
};

// After those of the pages, as `languages.js` counts them: without these, all stays in English.
if (CODE !== 'en' && texts.length) texts.push(...listed(await OWN[CODE]()));
