// Checks that each text of the code has its translation in French, and that none is left over; that all
// languages insert the same values. The types check that they have the same texts as French.

import { readFileSync, readdirSync } from 'node:fs';
import { short } from './src/base/short.ts';

/** The texts given to `t` in a file, with {0} and {1} for the values inserted. */
function used(code) {
  const found = [];
  /** Reads a template from after its first quote, and returns where it ends. */
  const template = (at, wanted) => {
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
    if (wanted) found.push(key);
    return at + 1;
  };
  for (let at = code.indexOf('t`'); at >= 0; at = code.indexOf('t`', at)) at = at && /[\w.]/.test(code[at - 1]) ? at + 2 : template(at + 2, true);
  return found;
}

const inFolder = folder => new Set(readdirSync(folder, { recursive: true }).filter(name => /\.tsx?$/.test(name) && !/node_modules|dist|languages/.test(name))
  .flatMap(name => used(readFileSync(folder + name, 'utf8'))));
/** The texts of a file, by English text. */
const read = file => new Map([...readFileSync(file, 'utf8').matchAll(/^ {2}'((?:[^'\\]|\\.)*)':\s*'((?:[^'\\]|\\.)*)',$/gm)]
  .map(([, key, text]) => [key.replaceAll("\\'", "'"), text]));
const known = file => new Set(read(file).keys());
/** The values inserted, which have to stay in each language. */
const places = text => [...new Set(text.match(/\{\d\}/g))].sort().join();
const lost = folder => readdirSync(folder).flatMap(name => [...read(folder + name)].filter(([key, text]) => places(key) !== places(text) || !text)
  .map(([key]) => `other values inserted, in ${folder}${name}: ${key}`));

const pages = known('src/languages/fr.ts'), install = known('install/languages/fr.ts'), shared = inFolder('src/'), own = inFolder('install/');
const all = [...new Set([...pages, ...install])], alike = Map.groupBy(all, short);
const wrong = [
  ...[...alike.values()].filter(keys => keys.length > 1).map(keys => `alike once shortened, change one: ${keys.join(' / ')}`),
  ...[...shared].filter(key => !pages.has(key)).map(key => `not in src/languages/fr.ts: ${key}`),
  ...[...pages].filter(key => !shared.has(key)).map(key => `not used any more, in src/languages/fr.ts: ${key}`),
  ...[...own].filter(key => !pages.has(key) && !install.has(key)).map(key => `not in install/languages/fr.ts: ${key}`),
  ...[...install].filter(key => !own.has(key)).map(key => `not used any more, in install/languages/fr.ts: ${key}`),
  ...lost('src/languages/'), ...lost('install/languages/'),
];
if (wrong.length) { console.error(wrong.join('\n')); process.exit(1); }
