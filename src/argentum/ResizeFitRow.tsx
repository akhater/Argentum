/**
 * The Resize to Fit row of the Export panel: the mode dropdown and the number
 * fields of the chosen mode. Ours.
 *
 * Today's four modes keep their one field in pixels. The four new ones are
 * RAWmakase's (mods/rm_resize_fit.rs): Dimensions (a box, either way round),
 * Megapixels, Percentage and Print size (cm, at the Resolution row). The mode
 * names come from the Rust type through the generated contract.
 */

import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import Dropdown from '../components/ui/Dropdown';
import Text from '../components/ui/Text';
import { TextVariants } from '../types/typography';
import type { ResizeMode } from './ag.generated';
import { cmToMm, FIT_MODES, mmToCm, mmToPx, type FitModeName, type FitNumbers } from './exportResize';
import { useAgTranslation } from './locales';

const EDGE_MODES = ['longEdge', 'shortEdge', 'width', 'height'] as const satisfies readonly ResizeMode[];

const FIELD =
  'bg-surface text-center rounded-md p-2 border border-surface focus:border-accent focus:ring-accent text-text-secondary focus:text-text-primary';

interface Props {
  mode: string;
  onModeChange: (mode: string) => void;
  /** The pixel value: an edge, or the box's width. */
  value: number;
  onValueChange: (value: number) => void;
  fit: FitNumbers;
  onFitChange: (fit: FitNumbers) => void;
  /** The resolution a print size is taken at. */
  ppi: number;
  disabled?: boolean;
}

function NumberField({
  value,
  onChange,
  width,
  disabled,
  label,
  min,
  step,
  whole,
}: {
  value: number;
  onChange: (value: number) => void;
  width: string;
  disabled?: boolean;
  label: string;
  min: string;
  step?: string;
  whole?: boolean;
}) {
  return (
    <input
      aria-label={label}
      className={`${width} ${FIELD}`}
      disabled={disabled}
      min={min}
      onChange={(e) => onChange(whole ? parseInt(e?.target?.value) : parseFloat(e?.target?.value))}
      step={step}
      type="number"
      value={Number.isNaN(value) ? '' : value}
    />
  );
}

export default function ResizeFitRow({
  mode,
  onModeChange,
  value,
  onValueChange,
  fit,
  onFitChange,
  ppi,
  disabled,
}: Props) {
  const { t } = useTranslation();
  const agT = useAgTranslation();

  const options = useMemo(() => {
    const names: Record<(typeof EDGE_MODES)[number] | FitModeName, string> = {
      longEdge: t('export.resize.modes.longEdge'),
      shortEdge: t('export.resize.modes.shortEdge'),
      width: t('export.resize.modes.width'),
      height: t('export.resize.modes.height'),
      dimensions: agT('exportFitDimensions'),
      megapixels: agT('exportFitMegapixels'),
      percent: agT('exportFitPercent'),
      printSize: agT('exportFitPrintSize'),
    };
    return [...EDGE_MODES, ...FIT_MODES].map((m) => ({ label: names[m], value: m as string }));
  }, [t, agT]);

  const by = <Text variant={TextVariants.label}>{agT('exportFitByWord')}</Text>;
  const set = (patch: Partial<FitNumbers>) => onFitChange({ ...fit, ...patch });
  const cmWidth = mmToCm(fit.widthMm);
  const cmHeight = mmToCm(fit.heightMm);
  const printPx = (cm: number) => Math.round(mmToPx(cmToMm(cm), ppi));

  const fields = (() => {
    switch (mode) {
      case 'dimensions':
        return (
          <>
            <NumberField
              label={agT('exportFitDimensions')}
              min="1"
              onChange={onValueChange}
              value={value}
              whole
              width="w-20"
              disabled={disabled}
            />
            {by}
            <NumberField
              label={agT('exportFitDimensions')}
              min="1"
              onChange={(v) => set({ heightPx: v })}
              value={fit.heightPx}
              whole
              width="w-20"
              disabled={disabled}
            />
            <Text variant={TextVariants.label}>{agT('exportFitPx')}</Text>
          </>
        );
      case 'megapixels':
        return (
          <>
            <NumberField
              label={agT('exportFitMegapixels')}
              min="0.01"
              step="any"
              onChange={(v) => set({ megapixels: v })}
              value={fit.megapixels}
              width="w-24"
              disabled={disabled}
            />
            <Text variant={TextVariants.label}>{agT('exportFitMp')}</Text>
          </>
        );
      case 'percent':
        return (
          <>
            <NumberField
              label={agT('exportFitPercent')}
              min="1"
              step="any"
              onChange={(v) => set({ percent: v })}
              value={fit.percent}
              width="w-24"
              disabled={disabled}
            />
            <Text variant={TextVariants.label}>{agT('exportFitPercentSign')}</Text>
          </>
        );
      case 'printSize':
        return (
          <>
            <NumberField
              label={agT('exportFitPrintSize')}
              min="0.1"
              step="any"
              onChange={(v) => set({ widthMm: cmToMm(v) })}
              value={cmWidth}
              width="w-16"
              disabled={disabled}
            />
            {by}
            <NumberField
              label={agT('exportFitPrintSize')}
              min="0.1"
              step="any"
              onChange={(v) => set({ heightMm: cmToMm(v) })}
              value={cmHeight}
              width="w-16"
              disabled={disabled}
            />
            <Text variant={TextVariants.label}>{agT('exportFitCm')}</Text>
          </>
        );
      default:
        return (
          <>
            <NumberField
              label={t('export.resize.pixels')}
              min="1"
              onChange={onValueChange}
              value={value}
              whole
              width="w-24"
              disabled={disabled}
            />
            <Text variant={TextVariants.label}>{t('export.resize.pixels')}</Text>
          </>
        );
    }
  })();

  const hint =
    mode === 'dimensions'
      ? agT('exportFitHintDimensions')
      : mode === 'percent'
        ? agT('exportFitHintPercent')
        : mode === 'printSize' && cmWidth > 0 && cmHeight > 0
          ? agT('exportFitHintPrint')
              .replace('{w}', String(Math.round(cmWidth * 100) / 100))
              .replace('{h}', String(Math.round(cmHeight * 100) / 100))
              .replace('{dpi}', String(ppi))
              .replace('{pw}', String(Math.max(printPx(cmWidth), printPx(cmHeight))))
              .replace('{ph}', String(Math.min(printPx(cmWidth), printPx(cmHeight))))
          : null;

  return (
    <>
      <div className="flex items-center gap-2" data-testid="resize-fit-row">
        <Dropdown options={options} value={mode} onChange={onModeChange} disabled={disabled} className="w-full" />
        {fields}
      </div>
      {hint && <Text variant={TextVariants.small}>{hint}</Text>}
    </>
  );
}
