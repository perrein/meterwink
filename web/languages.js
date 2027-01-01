import { pathToFileURL } from 'node:url';

/** The texts given to `t` in some code: where each starts, and its English text with {0} and {1} for the values inserted. */
export function used(code) {
  const found = [];
  /** Reads a template from after its first quote, and returns where it ends. */
  const template = (at, wanted) => {
    const start = at;
    let key = '', count = 0;
    while (code[at] !== '`') {
      if (code.startsWith('${', at)) {
        let depth = 1;
        for (at += 2; depth; at++) {
          if (code[at] === '`') at = template(at + 1, code[at - 1] === 't' && !/[\w.]/.test(code[at - 2])) - 1;
          else if (code[at] === '{') depth++;
          else if (code[at] === '}') depth--;
        }
        key += `{${count++}}`;
      } else if (code[at] === '\\') { key += code[at + 1]; at += 2; } else key += code[at++];
    }
    if (wanted) found.push({ start, key });
    return at + 1;
  };
  for (let at = code.indexOf('t`'); at >= 0; at = code.indexOf('t`', at)) at = at && /[\w.]/.test(code[at - 1]) ? at + 2 : template(at + 2, true);
  return found;
}

// With the time: the file may have changed since, with `npm run dev`.
const read = async file => (await import(`${file}?${Date.now()}`)).default;
/** The pages come first: the installation page adds its own texts after them. */
const LISTS = ['./src/languages/fr.ts', './install/languages/fr.ts'].map(file => new URL(file, import.meta.url));

/** English texts of both files, and the place of each in them put together. */
let lists = [], places = new Map();

/**
 * Builds the languages as lists, without their English texts, and writes the place of each text in the code: "12|Saved".
 * This is half the size. `texts.mjs` checks that none is missing.
 */
export const languages = {
  name: 'languages',
  enforce: 'pre',
  async buildStart() {
    lists = await Promise.all(LISTS.map(async file => Object.keys(await read(file))));
    places = new Map(lists.flat().map((key, place) => [key, place]));
  },
  // The places change with the texts.
  configureServer: server => void server.watcher.on('change', file => /[\\/]languages[\\/]/.test(file) && server.restart()),
  async load(id) {
    if (!/\/languages\/\w+\.ts$/.test(id)) return;
    const texts = await read(pathToFileURL(id));
    // The order of the French file: that of the others may differ.
    return `export default ${JSON.stringify(lists[id.includes('/install/') ? 1 : 0].map(key => texts[key]))}`;
  },
  transform(code, id) {
    if (!/\.tsx?$/.test(id) || /\/(node_modules|languages)\//.test(id)) return;
    for (const { start, key } of used(code).sort((a, b) => b.start - a.start)) {
      if (places.has(key)) code = `${code.slice(0, start)}${places.get(key)}|${code.slice(start)}`;
    }
    return { code, map: null };
  },
};
