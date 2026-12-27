// Moves what a canvas shows, with a finger, a mouse or the arrow keys.

import type { RefObject } from 'preact';
import { useRef } from 'preact/hooks';
import { WIDTH } from '../base/api';

const KEYS: Record<string, [number, number]> = { ArrowLeft: [40, 0], ArrowRight: [-40, 0], ArrowUp: [0, 40], ArrowDown: [0, -40] };

/** `move` gets pixels of the canvas. `done` is called at the end of each movement. */
export function usePan(canvas: RefObject<HTMLCanvasElement | null>, move: (x: number, y: number) => void, done?: () => void) {
  const from = useRef<[number, number] | null>(null);
  const end = () => { from.current = null; done?.(); };
  return {
    dragging: () => from.current !== null,
    handlers: {
      tabIndex: 0,
      onPointerDown: (e: PointerEvent) => { from.current = [e.clientX, e.clientY]; canvas.current!.setPointerCapture(e.pointerId); },
      onPointerMove: (e: PointerEvent) => {
        if (!from.current) return;
        const scale = WIDTH / canvas.current!.getBoundingClientRect().width;
        move((e.clientX - from.current[0]) * scale, (e.clientY - from.current[1]) * scale);
        from.current = [e.clientX, e.clientY];
      },
      onPointerUp: end,
      onPointerCancel: end,
      onKeyDown: (e: KeyboardEvent) => {
        const by = KEYS[e.key];
        if (by) { e.preventDefault(); move(...by); end(); }
      },
    },
  };
}
