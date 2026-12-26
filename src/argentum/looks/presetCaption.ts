/**
 * The line under the Looks list while a preset is pointed at: what it would
 * overwrite, which the photo's preview cannot say. Ours.
 *
 * "Highlights -48 · Shadows +34 · Contrast -22 · +8 more": the settings the
 * preset would change on this photo, with the value each would take. A LUT
 * changes no setting of the user's, so it has no line.
 */

import { sameValue } from '../history/historyRecord';
import { formatKey } from '../layout/historyNames';

/** How many settings the line names before it counts the rest. */
export const NAMED = 3;

/** Keys that come along with a setting and are none of their own. */
const UNNAMED = [
  'sectionVisibility',
  'activeTools',
  'rawToneCurve',
  'rawToneCurveMode',
  'whiteBalanceAuto',
  'lutData',
  'lutSize',
  'lutPath',
  'lutIsSceneReferred',
  'agLutDeclaredInput',
];

const signed = (value: number) => `${value > 0 ? '+' : ''}${Math.round(value * 100) / 100}`;

/** The settings `preset` would change on `now`: numbers with their new value first, then the rest by name. */
export function presetChanges(now: object, preset: object): string[] {
  const from = now as Record<string, unknown>;
  const changed = Object.entries(preset).filter(
    ([key, value]) => value !== undefined && !UNNAMED.includes(key) && !sameValue(from[key], value),
  );
  const numbers = changed.filter(([, value]) => typeof value === 'number');
  const others = changed.filter(([, value]) => typeof value !== 'number');
  return [
    ...numbers.map(([key, value]) => `${formatKey(key)} ${signed(value as number)}`),
    ...others.map(([key]) => formatKey(key)),
  ];
}

/** The line, with `more` naming how many it leaves out ("+{count} more"). */
export function captionOf(changes: readonly string[], more: string): string {
  const named = changes.slice(0, NAMED);
  if (changes.length > NAMED) named.push(more.replace('{count}', String(changes.length - NAMED)));
  return named.join(' · ');
}
