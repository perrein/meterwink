// What the steps of the setup share.

import type { ComponentChildren } from 'preact';
import { put, type Config } from '../base/api';
import { t } from '../base/i18n';
import { ownPlaces, placesOf } from '../base/demo';
import { findMarkers, onMoving } from '../base/photos';
import { config, loadConfig } from '../base/store';
import { Segments } from '../parts/ui';

/** What the steps work on. The device only gets it when a step ends. */
export interface Work {
  draft: Config;
  reference: ImageBitmap | null;
  /** The place in the settings of the value being worked on. */
  current: number;
  /** The markers are chosen here, unless someone placed them or does not want any. */
  automatic: boolean;
  /** On the meter of a demonstration: its places are kept apart, and those on the own meter stay. */
  demo?: boolean;
}

/** `head` is the title with the steps. `change` shows a part of the draft again after it was modified. */
export interface StepProps {
  head: ComponentChildren;
  work: Work;
  change: () => void;
  /** Whether this device was never set up. */
  first: boolean;
  /** The last one leaves the setup. */
  next: () => void;
  show: (step: 'frames' | 'check') => Promise<void>;
}

export async function save({ draft, demo }: Work) {
  await put('config', demo ? ownPlaces(draft, config.peek()!) : draft);
  if (demo) await put('demo/places', placesOf(draft));
  await loadConfig();
}

export const hasPlaces = ({ values }: Config) => values.some(({ digits, needles }) => digits.length + needles.length > 0);

/** Chooses the markers, now that the places to avoid are known, and stores everything. */
export async function finishFraming(work: Work) {
  if (work.reference && (work.automatic || onMoving(work.draft))) work.draft.markers = findMarkers(work.reference, work.draft);
  await save(work);
}

/** Chooses between the values, when there are several. */
export function ValueChips({ work, choose }: { work: Work; choose: (place: number) => void }) {
  const { values } = work.draft;
  return <Segments label={t`Value`} names={Object.fromEntries(values.map(({ id, name }) => [id, name]))}
    value={values[work.current]!.id} set={id => choose(values.findIndex(value => value.id === id))} />;
}
