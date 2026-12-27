// Places the frames on the reference photo, with a finger, a mouse or the keyboard.

import { HEIGHT, WIDTH, type Config, type Rect, type ValueConfig } from '../base/api';
import { COLOURS, around, drawTurned, outline, wholes } from '../base/photos';

type Kind = 'digit' | 'needle' | 'marker';
interface Item { area: Rect; kind: Kind; label?: number }
interface Drag { x: number; y: number; corner: boolean; item?: Item; from?: Rect; fresh: Rect | null }

const clamp = (value: number, min: number, max: number) => Math.round(Math.min(Math.max(value, min), max));

/** Modifies the `digits` and `needles` of a value, and the `markers` of the settings. */
export class FrameEditor {
  selected: Rect | null = null;
  count: number;
  separate = false;
  /** The needle just added: a tap on the photo brings it there, until something else is chosen. */
  fresh: Rect | null = null;
  private markers = false;
  /** One frame for all the digits, cut in equal parts. Existing digits are kept until it changes. */
  private frame: Rect;
  private drag: Drag | null = null;
  private readonly context: CanvasRenderingContext2D;
  private readonly watcher = new ResizeObserver(() => this.draw());

  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly photo: ImageBitmap,
    private readonly config: Config,
    private readonly value: ValueConfig,
    private readonly most: number,
    /** Called when something else is selected, or was moved. */
    private readonly changed: (moved?: Kind) => void,
  ) {
    this.context = canvas.getContext('2d')!;
    const { digits, needles } = value;
    this.frame = around(digits) ?? { x: 170, y: 190, width: 300, height: 72 };
    this.count = digits.length;
    if (!digits.length && !needles.length) { this.count = 5; this.avoid(); this.split(); }
    canvas.onpointerdown = event => this.press(event);
    canvas.onpointermove = event => this.pull(event);
    canvas.onpointerup = event => this.release(event);
    canvas.onpointercancel = () => { this.drag = null; };
    canvas.onkeydown = event => this.key(event);
    this.watcher.observe(canvas);
    this.select(this.count ? this.frame : needles[0] ?? null);
  }

  stop() {
    this.watcher.disconnect();
    this.canvas.onpointerdown = this.canvas.onpointermove = this.canvas.onpointerup = this.canvas.onpointercancel = this.canvas.onkeydown = null;
  }

  select(area: Rect | null) {
    this.selected = area;
    if (area !== this.fresh) this.fresh = null;
    this.draw();
    this.changed();
  }

  setCount(count: number) {
    // Digits placed one by one go back to one frame.
    if (this.separate) this.frame = around(this.value.digits) ?? this.frame;
    this.separate = false;
    this.count = clamp(count, 0, this.most);
    this.frame.width = clamp(this.frame.width, 12 * this.count, WIDTH);
    this.frame.x = clamp(this.frame.x, 0, WIDTH - this.frame.width);
    this.split();
    this.select(this.count ? this.frame : null);
  }

  setSeparate(separate: boolean) {
    this.separate = separate;
    const { digits } = this.value;
    if (!separate && digits.length) { this.frame = around(digits)!; this.split(); }
    this.select(separate ? digits[0] ?? null : this.count ? this.frame : null);
  }

  setMarkers(shown: boolean) {
    this.markers = shown;
    this.select(null);
  }

  /** Adds a dial where there is room, at once in sight. */
  addNeedle() {
    const { needles, digits } = this.value;
    if (needles.length >= this.most) return;
    // The dials of a meter mostly have the same size, and are next to each other.
    const last = needles.at(-1), size = last?.width ?? 110, near = last ?? around(digits) ?? { x: 0, y: 0, width: WIDTH, height: HEIGHT };
    const taken = this.config.values.flatMap(value => [...value.digits, ...value.needles]);
    const covered = (x: number, y: number) => taken.reduce((sum, area) => sum
      + Math.max(0, Math.min(x + size, area.x + area.width) - Math.max(x, area.x)) * Math.max(0, Math.min(y + size, area.y + area.height) - Math.max(y, area.y)), 0);
    let best = { x: 0, y: 0, cost: Infinity };
    for (let y = 0; y <= HEIGHT - size; y += 10) for (let x = 0; x <= WIDTH - size; x += 10) {
      const away = Math.hypot(x + size / 2 - near.x - near.width / 2, y + size / 2 - near.y - near.height / 2);
      const cost = covered(x, y) * 1000 + away;
      if (cost < best.cost) best = { x, y, cost };
    }
    const area = { x: best.x, y: best.y, width: size, height: size, reversed: false };
    needles.push(area);
    this.markers = false;
    this.fresh = area;
    this.select(area);
  }

  private get others() { return this.config.values.filter(value => value !== this.value); }

  /** Puts the first frame of a new value where no other one is. */
  private avoid() {
    const taken = this.others.map(({ digits }) => around(digits)).filter(area => area !== null);
    const free = (y: number) => taken.every(area => y + this.frame.height < area.y || y > area.y + area.height);
    for (let y = this.frame.y; y + this.frame.height <= HEIGHT; y += 20) if (free(y)) { this.frame.y = y; return; }
    for (let y = this.frame.y; y >= 0; y -= 20) if (free(y)) { this.frame.y = y; return; }
  }

  private split() {
    const { x, y, width, height } = this.frame;
    const at = (side: number) => Math.round(x + width * side / this.count);
    this.value.digits = Array.from({ length: this.count }, (_, i) => ({ x: at(i), y, width: at(i + 1) - at(i), height }));
  }

  private items(): Item[] {
    const { markers } = this.config, { digits, needles } = this.value;
    return [
      ...this.separate ? digits.map((area, i): Item => ({ area, kind: 'digit', label: i + 1 }))
        : this.count ? [{ area: this.frame, kind: 'digit' } as Item] : [],
      ...needles.map((area, i): Item => ({ area, kind: 'needle', label: i + 1 })),
      ...this.markers ? markers.map((area): Item => ({ area, kind: 'marker' })) : [],
    ];
  }

  private moved({ area, kind }: Item) {
    if (area === this.frame) this.split();
    this.draw();
    this.changed(kind);
  }

  private move(item: Item, x: number, y: number) {
    item.area.x = clamp(x, 0, WIDTH - item.area.width);
    item.area.y = clamp(y, 0, HEIGHT - item.area.height);
    this.moved(item);
  }

  private resize(item: Item, width: number, height: number) {
    const { area, kind } = item;
    const right = WIDTH - area.x, bottom = HEIGHT - area.y;
    if (kind === 'digit') {
      area.width = clamp(width, area === this.frame ? 12 * this.count : 12, right);
      area.height = clamp(height, 12, bottom);
    } else {
      // Dials and markers are square.
      const most = Math.min(right, bottom, kind === 'marker' ? 160 : WIDTH);
      area.width = area.height = clamp(Math.max(width, height), 24, most);
    }
    this.moved(item);
  }

  // --- Input ---

  /** Pixels of the photo in one pixel of the screen. */
  private scale() { return WIDTH / (this.canvas.getBoundingClientRect().width || WIDTH); }

  private at(event: PointerEvent): [number, number] {
    const box = this.canvas.getBoundingClientRect(), k = this.scale();
    return [(event.clientX - box.left) * k, (event.clientY - box.top) * k];
  }

  private press(event: PointerEvent) {
    const [x, y] = this.at(event), chosen = this.selected, items = this.items();
    const corner = !!chosen && Math.hypot(x - chosen.x - chosen.width, y - chosen.y - chosen.height) < 22 * this.scale();
    const hits = items.filter(({ area }) => x >= area.x && x <= area.x + area.width && y >= area.y && y <= area.y + area.height);
    const item = corner ? items.find(({ area }) => area === chosen) : hits.find(({ area }) => area === chosen) ?? hits.at(-1);
    this.drag = { x, y, corner, item, from: item && { ...item.area }, fresh: this.fresh };
    if (item && item.area !== chosen) this.select(item.area);
    this.canvas.setPointerCapture(event.pointerId);
  }

  private pull(event: PointerEvent) {
    const { item, from, x, y, corner } = this.drag ?? {};
    if (!item || !from) return;
    const [toX, toY] = this.at(event), dx = toX - x!, dy = toY - y!;
    if (corner) this.resize(item, from.width + dx, from.height + dy);
    else this.move(item, from.x + dx, from.y + dy);
  }

  private release(event: PointerEvent) {
    const { drag } = this;
    this.drag = null;
    if (!drag?.fresh || drag.corner) return;
    const { item, from, fresh } = drag, [x, y] = this.at(event);
    if (Math.hypot(x - drag.x, y - drag.y) >= 10 * this.scale() || item?.kind === 'needle' && item.area !== fresh) return;
    // A tap shows where the new dial is, even on the frame of the digits, that must not move then.
    if (item && item.area !== fresh) { Object.assign(item.area, from); this.moved(item); }
    this.fresh = fresh;
    this.select(fresh);
    this.move({ area: fresh, kind: 'needle' }, x - fresh.width / 2, y - fresh.height / 2);
  }

  private key(event: KeyboardEvent) {
    const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
    const item = this.items().find(({ area }) => area === this.selected);
    if (!by || !item) return;
    event.preventDefault();
    if (event.shiftKey) this.resize(item, item.area.width + by[0]!, item.area.height + by[1]!);
    else this.move(item, item.area.x + by[0]!, item.area.y + by[1]!);
  }

  // --- Drawing ---

  draw() {
    const { context } = this, k = this.scale();
    drawTurned(context, this.photo, this.config.rotation);
    // The places of the other values, only to be seen.
    context.strokeStyle = COLOURS.other;
    context.lineWidth = 1.5 * k;
    for (const { x, y, width, height } of this.others.flatMap(({ digits, needles }) => [...digits, ...needles])) context.strokeRect(x, y, width, height);
    for (const { area, kind, label } of this.items()) {
      const { x, y, width, height } = area, active = area === this.selected, line = (active ? 3 : 2) * k;
      const digitColour = (i: number) => i < wholes(this.value) ? COLOURS.digit : COLOURS.fraction;
      const colour = kind === 'digit' ? digitColour((label ?? 1) - 1) : COLOURS[kind];
      if (area === this.frame) this.value.digits.forEach((digit, i) => outline(context, digit, digitColour(i), line));
      else outline(context, area, colour, line, kind === 'needle');
      if (kind === 'marker') {
        // Where it is searched.
        const { reach } = this.config;
        context.setLineDash([6 * k, 5 * k]);
        context.lineWidth = 1.5 * k;
        context.strokeStyle = colour;
        context.strokeRect(x - reach, y - reach, width + 2 * reach, height + 2 * reach);
        context.setLineDash([]);
      }
      context.fillStyle = colour;
      if (label) {
        const r = 10 * k, cx = Math.max(r, x + r / 2), cy = Math.max(r, y + r / 2);
        context.beginPath();
        context.arc(cx, cy, r, 0, 7);
        context.fill();
        context.fillStyle = '#0e1b33';
        context.font = `600 ${13 * k}px sans-serif`;
        context.textAlign = 'center';
        context.textBaseline = 'middle';
        context.fillText(String(label), cx, cy + k);
      }
      if (active) {
        context.beginPath();
        context.arc(x + width, y + height, 8 * k, 0, 7);
        context.fillStyle = '#17479e';
        context.fill();
        context.strokeStyle = '#fff';
        context.lineWidth = 3 * k;
        context.stroke();
      }
    }
  }
}
