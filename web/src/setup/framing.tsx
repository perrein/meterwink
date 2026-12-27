// The second step of the setup: the places to read on the photo.

import { useLayoutEffect, useRef, useState } from 'preact/hooks';
import { HEIGHT, WIDTH, type Rect } from '../base/api';
import { FrameEditor } from './editor';
import { plain, t } from '../base/i18n';
import { drawTurned, findMarkers, wholes } from '../base/photos';
import { wide } from '../base/store';
import { Button, Dialog, Field, Icon, More, Range, Row, Toggle } from '../parts/ui';
import { ValueChips, type StepProps, type Work } from './work';

/** Most digits, and most needles, that the device accepts. */
const MOST = 12;

/** Asks for the name of a new value, and of the first one that had none. */
function NewValue({ work, close, done }: { work: Work; close: () => void; done: () => void }) {
  const { values } = work.draft, first = values[0]!;
  const [names, setNames] = useState([first.name, '']);
  const field = (label: string, at: 0 | 1) => <Field label={label}>
    <input value={names[at]} maxLength={24} autocomplete="off"
      onInput={e => { const name = e.currentTarget.value; setNames(names => names.map((other, i) => i === at ? name : other)); }} />
  </Field>;
  const add = () => {
    const [before, name] = names.map(name => name.trim()) as [string, string];
    if (!before || !name) throw new Error(t`Give it a name.`);
    if ([before, ...values.slice(1).map(value => value.name)].includes(name)) throw new Error(t`Another value has this name.`);
    // Stays in the topics and in the history, even if the name changes.
    const base = plain(name, 20) || 'value';
    const taken = ['pin', 'read', 'state', 'status', 'main', ...values.map(value => value.id)];
    let id = base;
    for (let i = 2; taken.includes(id); i++) id = `${base}-${i}`;
    first.name = before;
    values.push({ ...structuredClone(first), id, name, digits: [], needles: [] });
    work.current = values.length - 1;
    done();
  };
  return <Dialog close={close}>
    <h2>{t`Another value`}</h2>
    <p class="soft">{t`For a meter that shows several numbers, such as day and night. All are read in the same photo.`}</p>
    <form class="stack" onSubmit={e => e.preventDefault()}>
      {!first.name && field(t`Name of the first value`, 0)}
      {field(t`Name of the new value`, 1)}
      <div class="actions">
        <Button act={close}>{t`Cancel`}</Button>
        <Button kind="main" type="submit" act={async () => add()}>{t`Add`}</Button>
      </div>
    </form>
  </Dialog>;
}

interface ContentsProps {
  work: Work;
  areas: Rect[];
  /** How many of the last ones are after the decimal point. */
  reds?: number;
  /** For needles, that are chosen here too. */
  chosen?: number;
  choose?: (place: number) => void;
}

/** What each frame holds, to see at once whether it is well placed. */
function Contents({ work, areas, reds = 0, chosen, choose }: ContentsProps) {
  const row = useRef<HTMLDivElement>(null);
  const { reference, draft } = work;
  const [turned] = useState(() => {
    const canvas = new OffscreenCanvas(WIDTH, HEIGHT);
    drawTurned(canvas.getContext('2d') as unknown as CanvasRenderingContext2D, reference, draft.rotation);
    return canvas;
  });
  useLayoutEffect(() => {
    areas.forEach(({ x, y, width, height }, i) => {
      const canvas = row.current!.querySelectorAll('canvas')[i]!;
      canvas.getContext('2d')!.drawImage(turned, x, y, width, height, 0, 0, canvas.width, canvas.height);
    });
  });
  if (choose) return <div ref={row} class="contents dial-choice">
    {areas.map((_, i) => <button key={i} type="button" aria-label={t`Needle ${i + 1}`} aria-pressed={i === chosen} onClick={() => choose(i)}>
      <canvas width={160} height={160} /><span>{i + 1}</span>
    </button>)}
  </div>;
  return <div ref={row} class="contents" role="img" aria-label={t`What each frame holds`}>
    {areas.map(({ width, height }, i) => <canvas key={i} class={i >= areas.length - reds ? 'red' : undefined} width={width * 2} height={height * 2} />)}
  </div>;
}

interface StepperProps { label: string; text: string; value: number; least?: number; most: number; set: (value: number) => void; less: string; more: string }
const Stepper = ({ label, text, value, least = 0, most, set, less, more }: StepperProps) => <Row label={label} text={text}><span class="stepper">
  <Button kind="round" aria-label={less} disabled={value <= least} act={() => set(value - 1)}><Icon name="minus" /></Button>
  <output>{value}</output>
  <Button kind="round" aria-label={more} disabled={value >= most} act={() => set(value + 1)}><Icon name="plus" /></Button>
</span></Row>;

/** Most values that the device accepts. */
const VALUES = 4;

export function FramingStep({ head, work, change, first, show }: StepProps) {
  const { draft } = work, value = draft.values[work.current]!;
  const [adding, setAdding] = useState(false);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [editor, setEditor] = useState<FrameEditor | null>(null);
  useLayoutEffect(() => {
    const created = new FrameEditor(canvas.current!, work.reference!, draft, value, MOST, moved => {
      if (moved === 'marker') work.automatic = false;
      change();
    });
    setEditor(created);
    return () => created.stop();
  }, [value]);

  const showMarkers = () => {
    if (work.automatic) draft.markers = findMarkers(work.reference!, draft);
    editor!.setMarkers(true);
  };
  const { needles } = value;
  // The photo is above: it shows the frames of this value.
  const choose = (place: number) => { work.current = place; change(); scrollTo({ top: 0, behavior: 'smooth' }); };
  const removeValue = () => {
    draft.values.splice(work.current, 1);
    // Alone, a value needs no name.
    if (draft.values.length === 1) draft.values[0]!.name = '';
    choose(0);
  };
  const chosen = needles.findIndex(needle => needle === editor?.selected);
  const { digits, meter } = value, reds = digits.length ? digits.length - wholes(value) : 0;
  return <div class="work">
    <div class="view-side">{head}<div class="view">
      <canvas ref={canvas} class="edit" width={WIDTH} height={HEIGHT} tabIndex={0}
        aria-label={t`Reference photo. The arrow keys move the selected area, and resize it with Shift.`} />
    </div></div>
    <div class="panel">
      {draft.values.length > 1 && <section>
        <ValueChips work={work} choose={choose} />
        <Field label={t`Name`}><input value={value.name} maxLength={24} autocomplete="off" onInput={e => { value.name = e.currentTarget.value; change(); }} /></Field>
      </section>}
      <section>
        {digits.length > 0 && <><h2>{t`What each frame holds`}</h2><Contents work={work} areas={digits} reds={reds} /></>}
        <p class="soft">{digits.length ? t`Drag the frame onto the digits, then pull its corner. Each box must hold one digit, with a little room above and below.` : t`No digits: only the needles are read.`}</p>
      </section>
      <div>
        <Stepper label={t`Digits`} text={t`on the drums`} value={digits.length} most={MOST} less={t`One digit less`} more={t`One digit more`} set={count => editor?.setCount(count)} />
        {digits.length > 1 && meter.decimal_shift <= 0 && <Stepper label={t`Red digits`} text={t`after the decimal point`} value={reds} most={digits.length - 1}
          less={t`One red digit less`} more={t`One red digit more`} set={count => { meter.decimal_shift = 0 - count; editor?.draw(); change(); }} />}
        <Stepper label={t`Needles`} text={editor?.fresh ? t`Drag the yellow circle onto its dial, or tap the dial on the photo` : t`small dials`} value={needles.length} most={MOST} less={t`One needle less`} more={t`One needle more`} set={count => {
          if (count > needles.length) { editor?.addNeedle(); canvas.current!.scrollIntoView({ block: 'nearest', behavior: 'smooth' }); return; }
          needles.splice(chosen >= 0 ? chosen : needles.length - 1, 1);
          editor?.select(needles.at(-1) ?? null);
        }} />
        {needles.length > 0 && <div class="needles">
          <Contents work={work} areas={needles} chosen={chosen} choose={i => editor!.select(needles[i]!)} />
          {needles.length > 1 && <p class="soft">{t`Number 1 is the dial of the largest unit.`}</p>}
        </div>}
        {chosen >= 0 && <Toggle label={t`Needle ${chosen + 1} turns counterclockwise`} value={needles[chosen]!.reversed}
          set={value => { needles[chosen]!.reversed = value; change(); }} />}
      </div>
      <div class="dock">
        <Button kind="main" act={() => show('check')}>{t`Read to check`}</Button>
        {wide.value && !first && <a class="button" href="#device">{t`Cancel`}</a>}
      </div>
      <div>
        <More title={t`More settings`}>
          <div>
            <Toggle label={t`Place each digit by itself`} value={editor?.separate ?? false} set={value => editor!.setSeparate(value)} />
          </div>
          {needles.length > 1 && <Button act={() => { needles.length = 0; editor!.select(null); }}>{t`Remove all needles`}</Button>}
          {draft.values.length < VALUES && <Button act={() => setAdding(true)}>{t`The meter shows another number`}</Button>}
          {draft.values.length > 1 && <Button act={removeValue}>{t`Remove ${value.name}`}</Button>}
        </More>
        <More title={t`Markers`} open={open => { if (open) showMarkers(); else editor?.setMarkers(false); }}>
          <p class="soft">{draft.markers.length
            ? t`Two green frames follow details that never change, to find the meter if the device moves a little. Drag them if needed: a logo or an inscription is best.`
            : t`No marker: the device must not move at all.`}</p>
          {draft.markers.length > 0 && <>
            <Range label={t`Search area`} value={draft.reach} min={10} max={80} step={5} set={reach => { draft.reach = reach; if (work.automatic) draft.markers = findMarkers(work.reference!, draft); editor!.draw(); change(); }} format={v => t`${v} pixels around`} />
            <p class="soft">{t`The dashed frames. Enlarge them if the device moves a lot: each reading is then a little longer.`}</p>
          </>}
          <div class="actions">
            <Button act={() => { work.automatic = false; draft.markers = []; showMarkers(); }}>{t`No marker`}</Button>
            <Button act={() => { work.automatic = true; showMarkers(); }}>{t`Find them again`}</Button>
          </div>
        </More>
      </div>
      {adding && <NewValue work={work} close={() => setAdding(false)} done={() => { setAdding(false); choose(work.current); }} />}
    </div>
  </div>;
}
