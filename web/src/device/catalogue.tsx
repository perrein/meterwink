// Models of other authors, that the browser takes from their own place on GitHub and gives to the device.
// None of them is copied into this project, and each address is that of one version, which cannot change.

import { call } from '../base/api';
import { number, t } from '../base/i18n';
import { refresh, state } from '../base/store';
import { Button, Row, tell } from '../parts/ui';

interface Entry {
  /** On the device. */
  name: string;
  author: string;
  licence: string;
  /** In bytes. */
  size: number;
  url: string;
  /** Digits wrong and not read, in %, of those in `docs/reading.md`. */
  result?: [number, number];
}

const from = (repository: string, version: string) => (path: string) => `https://raw.githubusercontent.com/${repository}/${version}/${path}`;
const NLIAUDAT = from('nliaudat/esphome_ai_component', '910e44d5e09f39c411598b011f872067a03cf80a');
const JOMJOL = from('jomjol/AI-on-the-edge-device', '8ce759f0a46720eef8f2eb4df372d2af752ee3bc');
const NEEDLES = from('jomjol/neural-network-analog-needle-readout', '9e2179294ac1beaeeacf0d9cb5384791fe47b8b5');
const PRIVATE = t`for private use only`, UNKNOWN = t`no licence given`;

/** The best ones first. All of them work with this firmware. */
const CATALOGUE: Entry[] = [
  { name: 'dig-recognizer_v16', author: 'nliaudat', licence: 'MIT', size: 131144, url: NLIAUDAT('models/digit_recognizer_v16_quantized_integer_quant_uint8.tflite'), result: [4.1, 3.3] },
  { name: 'dig-mini_23_s1_q', author: 'nliaudat', licence: 'MIT', size: 63144, url: NLIAUDAT('models/digit_recognizer_v23_quantized_integer_quant_uint8.tflite'), result: [4.7, 4.1] },
  { name: 'dig-recognizer_v3', author: 'nliaudat', licence: 'MIT', size: 38256, url: NLIAUDAT('models/digit_recognizer_v3_quantized_integer_quant_uint8.tflite'), result: [5.3, 4.4] },
  { name: 'dig-class100_0182_s2_q', author: 'jomjol', licence: PRIVATE, size: 226656, url: JOMJOL('sd-card/config/dig-class100-0182-s2_q.tflite'), result: [7.5, 4] },
  { name: 'dig-cont_0900_s3_q', author: 'jomjol', licence: PRIVATE, size: 315544, url: JOMJOL('sd-card/config/dig-cont_0900_s3_q.tflite'), result: [5.4, 6.9] },
  { name: 'ana-class100_0201_s1_q', author: 'jomjol', licence: UNKNOWN, size: 133504, url: NEEDLES('models/ana-class100/ana-class100_0201_s1_q.tflite') },
  { name: 'ana-cont_1901_s0_q', author: 'jomjol', licence: UNKNOWN, size: 187792, url: NEEDLES('models/ana-cont/ana-cont_1901_s0_q.tflite') },
];

export const addModel = async (name: string, content: Blob) => {
  await call('PUT', `model/${encodeURIComponent(name)}`, content);
  await refresh();
  tell(t`Model added. You can now choose it.`);
};

async function add({ name, url, size }: Entry) {
  // The device may be on a network without Internet, and the browser with it.
  const content = await fetch(url, { credentials: 'omit', referrerPolicy: 'no-referrer', signal: AbortSignal.timeout(60000) })
    .then(answer => answer.ok ? answer.blob() : null, () => null);
  if (content?.size !== size) throw new Error(t`The model could not be downloaded. This phone or computer needs Internet for it.`);
  await addModel(name, content);
}

const percent = (value: number) => `${number(value, 2)}\u00a0%`;

/** Those that the device does not have yet. */
export function Catalogue() {
  const { digit_models = [], needle_models = [], included_models = [] } = state.value ?? {};
  const large = included_models.some(name => name.startsWith('dig-wink-large')), here = [...digit_models, ...needle_models];
  return <>
    <p class="soft">{t`The device comes with our own models, the best ones of our comparison for the digits: ${percent(large ? .15 : .65)} wrong and ${percent(large ? 1.75 : 3.53)} not read. You can also try those of other authors: your browser downloads them from GitHub and gives them to the device.`}</p>
    <div>{CATALOGUE.filter(({ name }) => !here.includes(name)).map(entry => {
      const { name, author, licence, size, result } = entry;
      return <Row key={name} label={name} text={<>
        {result ? t`Digits: ${percent(result[0])} wrong, ${percent(result[1])} not read` : t`Needles: not compared with ours`}<br />
        {t`By ${author}, ${licence}, ${Math.round(size / 1024)} KB`}
      </>}>
        <Button aria-label={t`Download ${name}`} act={() => add(entry)}>{t`Download`}</Button>
      </Row>;
    })}</div>
  </>;
}
