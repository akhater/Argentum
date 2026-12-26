/** What the folded Profile section says it is set to. Ours. */

const RENDERING_NAMES = {
  default: 'rawToneDefault',
  baseCurve: 'rawToneBaseCurve',
  autoMatched: 'rawToneAutoMatched',
  dngStandard: 'rawToneDngStandard',
  linear: 'rawToneLinear',
} as const;

/** The string naming a RAW rendering; any that is not one of the five is a camera look. */
export const renderingNameKey = (rendering: string) =>
  RENDERING_NAMES[rendering as keyof typeof RENDERING_NAMES] ?? 'rawToneCameraLook';

interface ProfileValues {
  /** The rendering's name as its menu writes it, or null for a photo that has none. */
  rendering: string | null;
  /** A film look's own name, over the menu's. */
  fujiName: string | null;
  toneMapper: string | null;
}

/** "DNG Standard · Basic": the names without what their menu adds in brackets. */
export function profileSummary({ rendering, fujiName, toneMapper }: ProfileValues): string {
  return [fujiName ?? rendering?.replace(/\s*[(（].*$/, ''), toneMapper].filter(Boolean).join(' · ');
}
