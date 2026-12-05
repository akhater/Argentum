/**
 * A label cut short by an ellipsis shows its whole text as its tooltip.
 *
 * Slider labels end in an ellipsis when they do not fit (a long translation,
 * a narrow panel). The global tooltip (components/ui/GlobalTooltip.tsx) reads
 * `data-tooltip`, so a cut label gets one with its full text, and loses it
 * again once it fits.
 */

/** The part of a label element this reads and marks. */
export interface LabelBox {
  scrollWidth: number;
  clientWidth: number;
  textContent: string | null;
  dataset: DOMStringMap;
}

// RapidRAW 8e84c0aa3: src/components/ui/Slider.tsx `markTruncated`
export function markTruncated(label: LabelBox): void {
  if (label.scrollWidth > label.clientWidth) label.dataset.tooltip = label.textContent ?? '';
  else delete label.dataset.tooltip;
}

// RapidRAW 8e84c0aa3: src/components/ui/Slider.tsx `truncatedLabels` (one observer for every label)
const truncatedLabels =
  typeof ResizeObserver === 'undefined'
    ? null
    : new ResizeObserver((entries) => entries.forEach((entry) => markTruncated(entry.target as HTMLElement)));

/** Keeps `label`'s tooltip in step with whether it is cut; returns the cleanup. */
export function watchTruncation(label: HTMLElement): () => void {
  if (!truncatedLabels) return () => {};
  truncatedLabels.observe(label);
  return () => truncatedLabels.unobserve(label);
}
