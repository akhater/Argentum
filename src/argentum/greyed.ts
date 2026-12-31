/** Why a choice on a selection is greyed out. Ours. */

import { Mask, type SubMask } from '../components/panel/right/Masks';
import type { AgKey } from './locales';
import { isRemovableKind } from './removals';

const NO_REMOVE: Partial<Record<Mask, AgKey>> = {
  [Mask.AiSky]: 'selectiveNoRemoveSky',
  [Mask.AiDepth]: 'selectiveNoRemoveDepth',
  [Mask.Color]: 'selectiveNoRemoveColor',
  [Mask.Luminance]: 'selectiveNoRemoveBrightness',
  [Mask.Flow]: 'selectiveNoRemoveFlow',
  [Mask.All]: 'selectiveNoRemoveWhole',
};

/** The reason Remove cannot work from these parts; nothing when it can. */
export function whyNoRemove(parts: ReadonlyArray<SubMask>): AgKey | undefined {
  const part = parts.find((candidate) => !isRemovableKind(candidate.type));
  return part && NO_REMOVE[part.type];
}

/** The reason a fill cannot be described: no connected AI service; nothing when one is. */
export const whyNoDescribe = (connector: boolean, connected: boolean): AgKey | undefined =>
  connector && connected ? undefined : 'selectiveNoDescribe';

/** The edge sliders a kind of part lacks, each with the reason shown on it. */
export const MISSING_EDGES: Partial<Record<Mask, Partial<Record<'grow' | 'feather', AgKey>>>> = {
  [Mask.Radial]: { grow: 'selectiveNoGrowShape' },
  [Mask.Linear]: { grow: 'selectiveNoGrowShape', feather: 'selectiveNoFeatherLinear' },
  [Mask.AiDepth]: { grow: 'selectiveNoGrowDepth' },
};
