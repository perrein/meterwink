import type { ValueConfig } from './api';

/** Those of the pages, in their own words. */
export const LANGUAGES = { en: 'English', fr: 'Français', de: 'Deutsch', es: 'Español', it: 'Italiano' };
type Code = keyof typeof LANGUAGES;
const TEXTS = {
  fr: () => import('../languages/fr'),
  de: () => import('../languages/de'),
  es: () => import('../languages/es'),
  it: () => import('../languages/it'),
};

const known = (code: string | null): code is Code => !!code && code in LANGUAGES;
/** Where the browser keeps what the device was told. */
const KEPT = 'language';
function kept() {
  try { return localStorage.getItem(KEPT); } catch { return null; }
}
const own = navigator.languages.map(name => name.slice(0, 2)).find(known) ?? 'en';
const choice = kept();
/** Whether someone chose it. Otherwise it is the first one of the browser. */
export const CHOSEN = known(choice);
/** The language of the pages. */
export const CODE: Code = known(choice) ? choice : own;
/** The same, for dates and numbers: as in the country of the browser, if it speaks this language. */
export const LANGUAGE = navigator.languages.find(name => name.startsWith(CODE)) ?? (CODE === 'en' ? 'en-GB' : CODE);

/** Goes on in another language, or in that of the browser with an empty one. */
export function keepLanguage(code: string) {
  if (code === (kept() ?? '')) return;
  try {
    if (known(code)) localStorage.setItem(KEPT, code);
    else localStorage.removeItem(KEPT);
  } catch { return; }
  const now = kept();
  // The texts are read once: only a page that opens can have others.
  if ((known(now) ? now : own) !== CODE) location.reload();
}

/** `languages.js` makes lists of them, and writes the place of each text in the code. */
export const listed = (file: { default: object }) => file.default as string[];
/** In English if they cannot be loaded. */
export const texts: string[] = CODE === 'en' ? [] : await TEXTS[CODE]().then(file => [...listed(file)], () => []);
/** Decimal separator. */
export const POINT = (1.5).toLocaleString(LANGUAGE)[1]!;

/** Those already shown, by their place in the code. */
const SHOWN = new WeakMap<TemplateStringsArray, string>();
/** Translates a text, written in English in the code. */
export function t(parts: TemplateStringsArray, ...values: unknown[]): string {
  let text = SHOWN.get(parts);
  if (text === undefined) {
    const [, place, english] = /^(?:(\d+)\|)?(.*)$/s.exec(parts.reduce((text, part, i) => `${text}{${i - 1}}${part}`))!;
    SHOWN.set(parts, text = texts[Number(place)] ?? english!);
  }
  return text.replace(/\{(\d)\}/g, (_, i) => String(values[i]));
}

const format = (value: number, options: Intl.NumberFormatOptions) =>
  // The typeface does not have the narrow space of French numbers.
  value.toLocaleString(LANGUAGE, options).replaceAll('\u202f', '\u00a0');
export const number = (value: number, decimals = 3) => format(value, { maximumFractionDigits: decimals });

/** A value sent as text, with the decimal separator of the language. */
export const written = (value: string) => value.replace('.', POINT);

const CLOCK = new Intl.DateTimeFormat(LANGUAGE, { hour: 'numeric', minute: '2-digit' });
/** Hours and minutes of a time in milliseconds, as people write them: 14 h 05 in French. */
export function clock(time: number) {
  if (CODE !== 'fr') return CLOCK.format(time);
  const date = new Date(time);
  return `${date.getHours()}\u00a0h\u00a0${String(date.getMinutes()).padStart(2, '0')}`;
}
/** A whole hour. */
export function hourText(time: number) {
  const hour = new Date(time).getHours();
  return CODE === 'fr' ? `${hour}\u00a0h` : CODE === 'de' ? `${hour}\u00a0Uhr` : CODE === 'en' ? HOUR.format(time) : `${hour}:00`;
}
const HOUR = new Intl.DateTimeFormat(LANGUAGE, { hour: 'numeric' });

const WEEKDAY = new Intl.DateTimeFormat(LANGUAGE, { weekday: 'short' });
/** The short name of a day, without the point that some languages add. */
export const weekday = (time: number) => WEEKDAY.format(time).replace('.', '');

/** A text inside a sentence: without its first capital, except in German where nouns keep theirs. */
export const inside = (text: string) => CODE === 'de' ? text : text[0]!.toLowerCase() + text.slice(1);

/** A name for addresses and topics: lowercase letters without accents, digits and dashes. */
export const plain = (name: string, longest = 24) =>
  name.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[^a-z0-9]+/g, '-').slice(0, longest).replace(/^-|-$/g, '');

/** What a person typed, or null if it is not a positive number. */
export function typed(text: string): number | null {
  const value = Number(text.trim().replace(',', '.'));
  return text.trim() && value >= 0 ? value : null;
}

export function duration(seconds: number) {
  if (seconds < 60) return `${Math.max(0, Math.round(seconds))} s`;
  if (seconds < 3600) return `${Math.round(seconds / 60)} min`;
  if (seconds < 172800) return `${Math.round(seconds / 3600)} h`;
  return t`${Math.round(seconds / 86400)} days`;
}

/** What an amount is of. */
type Measured = Pick<ValueConfig, 'unit' | 'kind'>;

/** Small volumes of water are easier to picture in litres. */
export function amount(value: number, { unit, kind }: Measured): { value: number; decimals: number; unit: string } {
  if (unit !== 'm³' || kind !== 'water') return { value, decimals: Math.abs(value) < 10 ? 3 : 1, unit };
  return { value: value * 1000, decimals: Math.abs(value) < .01 ? 1 : 0, unit: 'L' };
}

export function amountText(value: number, of: Measured) {
  const shown = amount(value, of);
  return `${number(shown.value, shown.decimals)}\u00a0${shown.unit}`;
}

const PLURAL = new Intl.PluralRules(LANGUAGE);
/** For large figures three digits are enough, and litres are written in full. */
export const largeUnit = (value: number, of: Measured) => {
  const shown = amount(value, of);
  return shown.unit !== 'L' ? of.unit : PLURAL.select(shown.value) === 'one' ? t`litre` : t`litres`;
};
export function large(value: number, of: Measured) {
  const shown = amount(value, of).value;
  return format(shown, Math.abs(shown) < 1 ? { maximumFractionDigits: 3 } : Math.abs(shown) < 100 ? { maximumSignificantDigits: 3 } : { maximumFractionDigits: 0 });
}

const KINDS: Record<ValueConfig['kind'], string> = { water: t`Water`, gas: t`Gas`, energy: t`Energy`, other: t`Meter` };
/** What is measured, in one word. A meter may show several things. */
export const subject = (values: Measured[]) => values.length === 1 ? KINDS[values[0]!.kind] : t`Meter`;
