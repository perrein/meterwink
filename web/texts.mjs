// Checks that each text of the code has its translation in French, and that none is left over; that all
// languages insert the same values. The types check that they have the same texts as French.

import { readFileSync, readdirSync } from 'node:fs';
import { used } from './languages.js';

const inFolder = folder => new Set(readdirSync(folder, { recursive: true }).filter(name => /\.tsx?$/.test(name) && !/node_modules|dist|languages/.test(name))
  .flatMap(name => used(readFileSync(folder + name, 'utf8')).map(({ key }) => key)));
/** The texts of a file, by English text. */
const read = file => new Map([...readFileSync(file, 'utf8').matchAll(/^ {2}'((?:[^'\\]|\\.)*)':\s*'((?:[^'\\]|\\.)*)',$/gm)]
  .map(([, key, text]) => [key.replaceAll("\\'", "'"), text]));
const known = file => new Set(read(file).keys());
/** The values inserted, which have to stay in each language. */
const places = text => [...new Set(text.match(/\{\d\}/g))].sort().join();
const lost = folder => readdirSync(folder).flatMap(name => [...read(folder + name)].filter(([key, text]) => places(key) !== places(text) || !text)
  .map(([key]) => `other values inserted, in ${folder}${name}: ${key}`));

const pages = known('src/languages/fr.ts'), install = known('install/languages/fr.ts'), shared = inFolder('src/'), own = inFolder('install/');
const wrong = [
  ...[...install].filter(key => pages.has(key)).map(key => `already in src/languages/fr.ts, in install/languages/fr.ts: ${key}`),
  ...[...shared].filter(key => !pages.has(key)).map(key => `not in src/languages/fr.ts: ${key}`),
  ...[...pages].filter(key => !shared.has(key)).map(key => `not used any more, in src/languages/fr.ts: ${key}`),
  ...[...own].filter(key => !pages.has(key) && !install.has(key)).map(key => `not in install/languages/fr.ts: ${key}`),
  ...[...install].filter(key => !own.has(key)).map(key => `not used any more, in install/languages/fr.ts: ${key}`),
  ...lost('src/languages/'), ...lost('install/languages/'),
];
if (wrong.length) { console.error(wrong.join('\n')); process.exit(1); }
