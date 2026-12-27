// Work on the photos.

import { HEIGHT, WIDTH, type Config, type Rect, type ValueConfig } from './api';

/** Around a photo that is turned, as behind it in the pages. */
const AROUND = '#0e1b33';

/** Whole units are white as their drums are black, the others are red, and needles are brass. */
export const COLOURS = { digit: '#ffffff', fraction: '#ff6b5e', needle: '#f0b429', marker: '#37c98b', other: '#9aa7b4' };

/** How many digits of a value are whole units. */
export const wholes = ({ digits, meter }: ValueConfig) => Math.max(1, digits.length + Math.min(0, meter.decimal_shift));

/** Draws a frame that can be seen on any photo. */
export function outline(context: CanvasRenderingContext2D, { x, y, width, height }: Rect, colour: string, line: number, round = false) {
  context.beginPath();
  if (round) context.ellipse(x + width / 2, y + height / 2, width / 2, height / 2, 0, 0, 7);
  else context.rect(x, y, width, height);
  context.strokeStyle = '#0e1b33aa';
  context.lineWidth = line * 1.8;
  context.stroke();
  context.strokeStyle = colour;
  context.lineWidth = line;
  context.stroke();
}

/** Sets a context so that a photo drawn at 0, 0 is seen as the reference photo. */
export function align(context: CanvasRenderingContext2D, transform: number[]) {
  const { a, b, c, d, e, f } = new DOMMatrix(transform).inverse();
  context.transform(a, b, c, d, e, f);
}

/** Draws a photo as the camera took it, turned as the settings say, and moved by `shift` pixels before. */
export function drawTurned(context: CanvasRenderingContext2D, photo: ImageBitmap | null, rotation: number, shift: [number, number] = [0, 0]) {
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.fillStyle = AROUND;
  context.fillRect(0, 0, WIDTH, HEIGHT);
  if (!photo) return;
  context.translate(WIDTH / 2 + .5, HEIGHT / 2 + .5);
  context.rotate(rotation * Math.PI / 180);
  context.translate(-photo.width / 2 - .5, -photo.height / 2 - .5);
  context.drawImage(photo, ...shift);
  context.setTransform(1, 0, 0, 1, 0, 0);
}

/** Grows with the number of fine details: mean squared difference between neighbours. */
export function sharpness(context: CanvasRenderingContext2D) {
  const { data } = context.getImageData(WIDTH / 4, HEIGHT / 4, WIDTH / 2, HEIGHT / 2);
  let sum = 0;
  for (let i = 1; i + 8 < data.length; i += 8) sum += (data[i]! - data[i + 8]!) ** 2;
  return Math.sqrt(sum / data.length);
}

/** The smallest frame around several areas. */
export function around(areas: Rect[]): Rect | null {
  if (!areas.length) return null;
  const x = Math.min(...areas.map(area => area.x)), y = Math.min(...areas.map(area => area.y));
  return {
    x, y,
    width: Math.max(...areas.map(area => area.x + area.width)) - x,
    height: Math.max(...areas.map(area => area.y + area.height)) - y,
  };
}

/** Whether a marker shows something that moves. */
export const onMoving = ({ values, markers }: Config) => markers.some(marker =>
  values.flatMap(({ digits, needles }) => [...digits, ...needles]).some(area =>
    marker.x < area.x + area.width && area.x < marker.x + marker.width && marker.y < area.y + area.height && area.y < marker.y + marker.height));

const MARKER = 48;

/**
 * Two details easy to find again: with edges in all directions, far from each other, and
 * outside of what moves. Returns none when the photo has no such details.
 */
export function findMarkers(reference: ImageBitmap, config: Config): Rect[] {
  const found = markersWithin(reference, config, config.reach + 4);
  // Better near an edge than none.
  return found.length || config.reach <= 20 ? found : markersWithin(reference, config, 24);
}

function markersWithin(reference: ImageBitmap, { values, rotation }: Config, edge: number): Rect[] {
  const context = new OffscreenCanvas(WIDTH, HEIGHT).getContext('2d')!;
  drawTurned(context as unknown as CanvasRenderingContext2D, reference, rotation);
  const { data } = context.getImageData(0, 0, WIDTH, HEIGHT);
  const light = new Float32Array(WIDTH * HEIGHT);
  for (let i = 0; i < light.length; i++) light[i] = (data[i * 4]! + 2 * data[i * 4 + 1]! + data[i * 4 + 2]!) / 4;

  // The photo itself, without the black corners of the rotation.
  const angle = -rotation * Math.PI / 180, cos = Math.cos(angle), sin = Math.sin(angle);
  const inPhoto = (x: number, y: number) => {
    const dx = x - WIDTH / 2, dy = y - HEIGHT / 2;
    return Math.abs(dx * cos - dy * sin) < reference.width / 2 - 4 && Math.abs(dx * sin + dy * cos) < reference.height / 2 - 4;
  };
  const moving = values.flatMap(({ digits, needles }) => [...digits, ...needles]);
  const free = (x: number, y: number) => moving.every(area =>
    x + MARKER + 6 < area.x || x > area.x + area.width + 6 || y + MARKER + 6 < area.y || y > area.y + area.height + 6);

  const found: { x: number; y: number; score: number }[] = [];
  // Far enough from the edges to stay in the photo wherever the device searches them.
  for (let y = edge; y + MARKER + edge <= HEIGHT; y += 8) {
    for (let x = edge; x + MARKER + edge <= WIDTH; x += 8) {
      const inside = inPhoto(x, y) && inPhoto(x + MARKER, y) && inPhoto(x, y + MARKER) && inPhoto(x + MARKER, y + MARKER);
      if (!inside || !free(x, y)) continue;
      let xx = 0, yy = 0, xy = 0, glare = 0;
      for (let v = y; v < y + MARKER; v += 2) {
        for (let u = x; u < x + MARKER; u += 2) {
          const i = v * WIDTH + u;
          const dx = light[i + 1]! - light[i - 1]!, dy = light[i + WIDTH]! - light[i - WIDTH]!;
          xx += dx * dx; yy += dy * dy; xy += dx * dy;
          if (light[i]! > 250) glare++;
        }
      }
      const pixels = (MARKER / 2) ** 2;
      // The weakest direction: a single straight edge could slide along itself.
      const weakest = (xx + yy - Math.hypot(xx - yy, 2 * xy)) / 2 / pixels;
      if (weakest > 40 && glare < pixels / 10) found.push({ x, y, score: Math.sqrt(weakest) });
    }
  }
  found.sort((a, b) => b.score - a.score);
  let best: { x: number; y: number }[] = [], most = 0;
  // Every fourth: neighbours show nearly the same detail.
  const some = found.filter((_, i) => i < 40 || i % 4 === 0).slice(0, 400);
  for (const a of some) {
    for (const b of some) {
      if (Math.max(Math.abs(a.x - b.x), Math.abs(a.y - b.y)) < 120) continue;
      const score = Math.min(a.score, b.score) * Math.min(Math.hypot(a.x - b.x, a.y - b.y), 300);
      if (score > most) { most = score; best = [a, b]; }
    }
  }
  return best.map(({ x, y }) => ({ x, y, width: MARKER, height: MARKER }));
}
