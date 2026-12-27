import { pathToFileURL } from 'node:url';
import { short } from './src/base/short.ts';

/** Builds the languages without their English texts, see `short`: half the size. `texts.mjs` checks that no two are alike. */
export const languages = {
  name: 'languages',
  enforce: 'pre',
  async load(id) {
    if (!/\/languages\/\w+\.ts$/.test(id)) return;
    // With the time: the file may have changed since, with `npm run dev`.
    const { default: texts } = await import(`${pathToFileURL(id)}?${Date.now()}`);
    return `export default ${JSON.stringify(Object.fromEntries(Object.entries(texts).map(([key, text]) => [short(key), text])))}`;
  },
};
