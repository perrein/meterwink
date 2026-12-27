// A photo that replaces the camera, to try the device without a meter.

import { useEffect, useRef, useState } from 'preact/hooks';
import { HEIGHT, WIDTH, call } from '../base/api';
import { Pick } from '../device/care';
import { number, t } from '../base/i18n';
import { usePan } from './pan';
import { refresh, state } from '../base/store';
import { Button, Dialog, Range } from '../parts/ui';

/** Shows the part of the picture that the device will get. */
function Cut({ picture, close, done }: { picture: ImageBitmap; close: () => void; done: () => void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [zoom, setZoom] = useState(1);
  const [center, setCenter] = useState<[number, number]>([picture.width / 2, picture.height / 2]);
  // From the picture to the canvas. At 1, the canvas is just full.
  const scale = Math.max(WIDTH / picture.width, HEIGHT / picture.height) * zoom;
  const inside = (at: number, size: number, shown: number) => Math.min(size - shown / scale / 2, Math.max(shown / scale / 2, at));
  const x = inside(center[0], picture.width, WIDTH), y = inside(center[1], picture.height, HEIGHT);
  useEffect(() => {
    const context = canvas.current!.getContext('2d')!;
    context.imageSmoothingQuality = 'high';
    const width = WIDTH / scale, height = HEIGHT / scale;
    context.drawImage(picture, x - width / 2, y - height / 2, width, height, 0, 0, WIDTH, HEIGHT);
  }, [x, y, scale]);

  const pan = usePan(canvas, (dx, dy) => setCenter([x - dx / scale, y - dy / scale]));
  const send = async () => {
    const file = await new Promise<Blob | null>(got => canvas.current!.toBlob(got, 'image/jpeg', .9));
    if (!file) throw new Error(t`This picture cannot be used.`);
    await call('PUT', 'test.jpg', file);
    await refresh();
    done();
  };
  return <Dialog close={close}>
    <h2>{t`Which part?`}</h2>
    <p class="soft">{t`Drag the picture until the digits and needles fill it, as in front of the camera.`}</p>
    <div class="view">
      <canvas ref={canvas} class="pan" width={WIDTH} height={HEIGHT} role="img" aria-label={t`What the device will get`} {...pan.handlers} />
    </div>
    <Range label={t`Zoom`} value={zoom} min={1} max={8} step={.1} set={setZoom} format={v => `× ${number(v, 1)}`} />
    <div class="actions"><Button act={close}>{t`Cancel`}</Button><Button kind="main" act={send}>{t`Use this photo`}</Button></div>
  </Dialog>;
}

/** Starts and ends the use of a test photo. `changed` is called after both. */
export function Trial({ changed }: { changed: () => void }) {
  const [picture, setPicture] = useState<ImageBitmap | null>(null);
  const [failed, setFailed] = useState('');
  const pick = (file: File) => createImageBitmap(file).then(
    picture => { setFailed(''); setPicture(picture); },
    () => setFailed(t`This picture cannot be used.`),
  );
  const testing = state.value?.test_photo;
  return <>
    <p class="soft">{t`Without a meter at hand, the device can read a photo of one. The values are sent as usual.`}</p>
    <Pick accept="image/*" label={testing ? t`Choose another photo` : t`Choose a photo`} pick={pick} />
    {testing && <Button act={async () => { await call('DELETE', 'test.jpg'); await refresh(); changed(); }}>{t`Back to the camera`}</Button>}
    {failed && <p class="message">{failed}</p>}
    {picture && <Cut picture={picture} close={() => setPicture(null)} done={() => { setPicture(null); changed(); }} />}
  </>;
}
