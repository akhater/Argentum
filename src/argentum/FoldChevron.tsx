/**
 * The arrow that says whether a section of the right panel is open, at the
 * right end of its heading: down when folded, up when open, as their
 * CollapsibleSection draws it on the Edit tab. Ours.
 */

import { ChevronDown } from 'lucide-react';
import clsx from 'clsx';

export default function FoldChevron({ open, size = 13 }: { open: boolean; size?: number }) {
  return <ChevronDown size={size} className={clsx('shrink-0', open && 'rotate-180')} />;
}
