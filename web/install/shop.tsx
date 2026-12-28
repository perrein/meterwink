// Where to buy what the page asks for: the Amazon of the language of the page.

import { CODE, LANGUAGE, t } from '../src/base/i18n';

/** Amazon pays the project for what is bought through these links. */
const TAG = 'meterwink-21';
const SHOPS = { en: /^en-(GB|IE)/.test(LANGUAGE) ? 'co.uk' : 'com', fr: 'fr', de: 'de', es: 'es', it: 'it' };

/** `product` is its number on amazon.fr: another Amazon may not have it, and gets the search. */
const address = (search: string, product?: string) =>
  `https://www.amazon.${SHOPS[CODE]}/${product && CODE === 'fr' ? `dp/${product}?` : `s?k=${encodeURIComponent(search)}&`}tag=${TAG}`;

export const Buy = ({ name, search, product }: { name: string; search: string; product?: string }) =>
  <a class="button" href={address(search, product)} target="_blank" rel="sponsored noopener">{t`${name} on Amazon`}</a>;
