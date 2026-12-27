// The first step of the setup: the camera, until its photo is sharp.

import { useEffect, useRef, useState } from 'preact/hooks';
import { HEIGHT, WIDTH, image, type Config } from '../base/api';
import { number, t } from '../base/i18n';
import { usePan } from './pan';
import { drawTurned, sharpness } from '../base/photos';
import { loadReference, state, takeReference } from '../base/store';
import { Trial } from './trial';
import { Button, More, Range, Toggle } from '../parts/ui';
import { save, type StepProps } from './work';

/** The camera and its lamp do not work for a page that was forgotten: after ten minutes, someone has to ask again. */
const LONGEST = 600000;
/** Resolves once this page can be seen. */
const visible = () => new Promise<void>(done => {
  const look = () => {
    if (document.hidden) return;
    document.removeEventListener('visibilitychange', look);
    done();
  };
  document.addEventListener('visibilitychange', look);
  look();
});

/** In percent. A photo that stands has less of the width of the sensor. */
const mostZoom = (portrait: boolean) => Math.max(100, (state.value?.device.most_zoom ?? 100) * (portrait ? HEIGHT / WIDTH : 1));

export function PhotoStep({ head, work, change, next }: StepProps) {
  const { draft } = work, { camera } = draft;
  const canvas = useRef<HTMLCanvasElement>(null);
  const latest = useRef<ImageBitmap | null>(null);
  const grid = useRef(false);
  const best = useRef(0);
  const running = useRef(true);
  /** How far the picture was dragged since the photo it shows, in its own pixels. */
  const shift = useRef<[number, number]>([0, 0]);
  /** Changes with the place of the zoom, to know which photos already have it. */
  const place = useRef(0);
  const [sharp, setSharp] = useState(0);
  const [hint, setHint] = useState<string | null>(t`The camera is starting.`);
  // The rotation is a number of quarter turns and a fine correction.
  const [quarter, setQuarter] = useState(Math.round(draft.rotation / 90) * 90);
  const fine = Math.round(((draft.rotation - quarter + 540) % 360 - 180) * 10) / 10;

  const context = () => canvas.current!.getContext('2d', { willReadFrequently: true })!;
  const draw = () => {
    const c = context();
    drawTurned(c, latest.current, draft.rotation, shift.current);
    if (!grid.current) return;
    c.strokeStyle = '#bfe3f7aa';
    c.lineWidth = 1;
    c.beginPath();
    for (let x = 40; x < WIDTH; x += 40) { c.moveTo(x, 0); c.lineTo(x, HEIGHT); }
    for (let y = 40; y < HEIGHT; y += 40) { c.moveTo(0, y); c.lineTo(WIDTH, y); }
    c.stroke();
  };
  /** The rotation for the camera: a test photo has its own. */
  const own = useRef(state.peek()?.test_photo ? 0 : draft.rotation);
  const turn = (quarter: number, fine: number) => {
    draft.rotation = Math.round(((quarter + fine + 540) % 360 - 180) * 10) / 10;
    if (!state.peek()?.test_photo) own.current = draft.rotation;
    setQuarter(quarter);
    // Turned, the same picture has another sharpness.
    best.current = 0;
    change();
    draw();
  };
  /** Another picture is there: what straightened the one before would make it lean. */
  const changed = () => {
    const rotation = state.peek()?.test_photo ? 0 : own.current, quarter = Math.round(rotation / 90) * 90;
    turn(quarter, rotation - quarter);
  };
  const lines = useRef(0);
  /** Shows the lines of the grid for the time of the move. */
  const straighten = (fine: number) => {
    clearTimeout(lines.current);
    grid.current = true;
    turn(quarter, fine);
    lines.current = window.setTimeout(() => { grid.current = false; if (canvas.current) draw(); }, 2500);
  };
  const set = (part: Partial<Config['camera']>) => {
    Object.assign(camera, part);
    best.current = 0;
    change();
  };
  /** The settings of the camera change nothing to a test photo. */
  const testing = state.value?.test_photo || !!work.demo;
  /** By quarter turns. On its side, the camera takes photos that stand, to fill the picture once turned. Those that cannot zoom cannot do it either. */
  const rotate = (quarter: number, fine: number) => {
    if (!testing) {
      const portrait = quarter % 180 !== 0 && mostZoom(false) > 100;
      if (portrait !== camera.portrait) place.current++;
      set({ portrait, zoom: Math.min(camera.zoom, mostZoom(portrait)) });
    }
    turn(quarter, fine);
  };
  /** Reverses the picture as it is seen, along one side, and keeps showing the same place. */
  const [across, along] = quarter % 180 ? ['flip', 'mirror'] as const : ['mirror', 'flip'] as const;
  const reverse = (way: 'mirror' | 'flip') => {
    const center = way === 'mirror' ? 'zoom_x' : 'zoom_y';
    set({ [way]: !camera[way], [center]: 1000 - camera[center] });
  };

  const level = (label: string, key: 'exposure' | 'contrast' | 'saturation' | 'sharpness') =>
    <Range label={label} value={camera[key]} min={-2} max={2} step={1} set={value => set({ [key]: value })} format={v => v > 0 ? `+${v}` : String(v)} />;

  /** Moves what the zoom shows, by pixels of the page as it is turned. */
  const move = (x: number, y: number) => {
    const angle = -draft.rotation * Math.PI / 180;
    const [dx, dy] = [x * Math.cos(angle) - y * Math.sin(angle), x * Math.sin(angle) + y * Math.cos(angle)];
    const { portrait, zoom } = camera;
    /** `size` in pixels, `part` of the sensor without zoom. Returns by how many pixels the picture really moved. */
    const slide = (key: 'zoom_x' | 'zoom_y', by: number, size: number, part: number) => {
      const shown = part * 100000 / zoom, pixels = size / shown;
      // The center cannot go nearer to the edge than half of what is shown.
      const inside = (center: number) => Math.min(1000 - shown / 2, Math.max(shown / 2, center));
      const before = inside(camera[key]);
      camera[key] = inside(before - by / pixels);
      return (before - camera[key]) * pixels;
    };
    shift.current = [
      shift.current[0] + slide('zoom_x', dx, portrait ? HEIGHT : WIDTH, portrait ? (HEIGHT / WIDTH) ** 2 : 1),
      shift.current[1] + slide('zoom_y', dy, portrait ? WIDTH : HEIGHT, 1),
    ];
    place.current++;
    draw();
  };
  const added = draft.pins.some(pin => ['lamp', 'switched_lamp', 'strip'].includes(pin.role)), lit = !testing && (added || state.value?.device.lamp);
  const zoomed = (camera.zoom > 100 || camera.portrait) && !testing;
  // The device takes whole numbers.
  const pan = usePan(canvas, move, () => {
    Object.assign(camera, { zoom_x: Math.round(camera.zoom_x), zoom_y: Math.round(camera.zoom_y) });
  });

  const [paused, setPaused] = useState(false);
  const film = async () => {
    if (work.demo) {
      latest.current = await loadReference();
      setHint(null);
      setSharp(1);
      return draw();
    }
    running.current = true;
    setPaused(false);
    const start = Date.now();
    while (running.current) {
      try {
        if (Date.now() - start > LONGEST) {
          running.current = false;
          return setPaused(true);
        }
        await visible();
        if (!running.current) return;
        // Each move makes the camera adapt again: only the last one is worth it.
        while (pan.dragging()) await new Promise(done => setTimeout(done, 100));
        const wanted = place.current;
        const next = await image('POST', 'photo', camera);
        if (!running.current) return;
        // This photo is from before the last move.
        if (wanted !== place.current) continue;
        latest.current = next;
        shift.current = [0, 0];
        setHint(null);
        drawTurned(context(), next, draft.rotation);
        const now = sharpness(context());
        if (grid.current) draw();
        best.current = Math.max(best.current, now);
        setSharp(best.current ? now / best.current : 0);
      } catch (error) {
        if (!running.current) return;
        setHint((error as Error).message);
        await new Promise(done => setTimeout(done, 3000));
      }
    }
  };
  useEffect(() => { void film(); return () => { running.current = false; }; }, []);

  const use = async () => {
    running.current = false;
    try {
      await save(work);
      work.reference = await takeReference();
    } catch (error) {
      void film();
      throw error;
    }
    // The old markers may show nothing in the new photo.
    work.automatic ||= draft.markers.length > 0;
    next();
  };
  const good = sharp > .92;
  return <div class="work">
    <div class="view-side">{head}<div class="view">
      <canvas ref={canvas} {...zoomed ? pan.handlers : {}} class={zoomed ? 'pan' : undefined} width={WIDTH} height={HEIGHT} role="img" aria-label={t`What the camera sees now`} />
      {paused ? <p>{t`Paused, for the lamp not to stay on.`}<Button kind="light" act={() => { void film(); }}>{t`Go on`}</Button></p>
        : hint ? <p>{hint}</p> : !testing && <span class="live">{t`Live`}</span>}
    </div></div>
    <div class="panel">
      <p class="soft">{t`Move the device until the digits and needles fill the picture. Then turn the lens slowly, both ways, to find where the bar is the longest.`}</p>
      <div class="sharpness">
        <span>{t`Sharpness`}</span><strong>{sharp ? good ? t`the best so far` : t`it was better before` : ''}</strong>
        <div><i class={good ? 'good' : undefined} style={{ transform: `scaleX(${sharp})` }} /></div>
      </div>
      <section>
        {lit && <Range label={t`Lamp`} value={camera.lamp} min={0} max={100} step={5} set={lamp => set({ lamp })} format={v => v ? `${v} %` : t`off`} />}
        {lit && added && state.value?.device.lamp &&
          <Toggle label={t`Use the lamp of the board too`} value={camera.board_lamp} set={board_lamp => set({ board_lamp })} />}
        {!testing && mostZoom(camera.portrait) > 100 && <>
          <Range label={t`Zoom`} value={camera.zoom} min={100} max={mostZoom(camera.portrait)} step={10} set={zoom => set({ zoom })} format={v => `× ${number(v / 100, 1)}`} />
          {zoomed && <p class="soft">{camera.portrait && t`Turned like this, the camera leaves out the top and the bottom.`} {t`Drag the picture to choose what is shown.`}</p>}
        </>}
        <div class="three">
          <Button act={() => rotate((quarter + 90) % 360, fine)}>{t`Rotate`}</Button>
          {!testing && <>
            <Button aria-pressed={camera[across]} act={() => reverse(across)}>{t`Mirror`}</Button>
            <Button aria-pressed={camera[along]} act={() => reverse(along)}>{t`Upside down`}</Button>
          </>}
        </div>
        <Range label={t`Straighten`} value={fine} min={-45} max={45} step={.5} set={straighten} format={v => `${number(v, 1)}°`} />
        <Button disabled={draft.rotation === 0} act={() => rotate(0, 0)}>{t`Remove the rotation`}</Button>
        {!testing && <More title={t`More settings`}>
          {!camera.fixed_exposure && level(t`Brightness of the photo`, 'exposure')}
          {level(t`Contrast`, 'contrast')}
          {level(t`Colors`, 'saturation')}
          {level(t`Sharpening`, 'sharpness')}
          <Toggle label={t`Same exposure for each photo`} value={camera.fixed_exposure > 0} set={on => set({ fixed_exposure: on ? 300 : 0 })} />
          {camera.fixed_exposure > 0 && <>
            <Range label={t`Exposure`} value={camera.fixed_exposure} min={20} max={1200} step={20} set={fixed_exposure => set({ fixed_exposure })} format={String} />
            <Range label={t`Amplification`} value={camera.fixed_gain} min={0} max={30} step={1} set={fixed_gain => set({ fixed_gain })} format={String} />
          </>}
        </More>}
        {!work.demo && <More title={t`Try with a photo`}><Trial changed={changed} /></More>}
      </section>
      <div class="dock"><Button kind="main" act={use}>{t`Use this photo`}</Button></div>
    </div>
  </div>;
}
