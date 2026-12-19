/**
 * "Sharpen for" and "Amount" in the Export panel's Image Sizing section. Ours.
 *
 * The setting lives in the panel's own export settings (so it is kept for the
 * session and travels in presets, like the others); this is only the control.
 * Amount shows when something is chosen. Looks like the format buttons above.
 */

import type { SharpenSetting } from './outputSharpening';
import { useAgTranslation } from './locales';
import {
  SHARPEN_AMOUNTS,
  SHARPEN_MEDIA,
  chosenAmount,
  chosenMedia,
  isPaper,
  withAmount,
  withMedia,
  type SharpenMediaChoice,
} from './outputSharpening';
import Text from '../components/ui/Text';
import { TextColors, TextVariants } from '../types/typography';

interface Props {
  value: SharpenSetting;
  onChange: (next: SharpenSetting) => void;
  disabled?: boolean;
}

function Choices<T extends string>({
  items,
  lit,
  label,
  onPick,
  disabled,
  testId,
}: {
  items: readonly { id: T; text: string }[];
  lit: T | null;
  label: string;
  onPick: (id: T) => void;
  disabled?: boolean;
  testId: string;
}) {
  return (
    <div
      className="grid gap-2"
      data-testid={testId}
      role="group"
      aria-label={label}
      style={{ gridTemplateColumns: `repeat(${items.length}, 1fr)` }}
    >
      {items.map((item) => (
        <button
          aria-pressed={lit === item.id}
          className={`px-2 py-1.5 rounded-md transition-colors ${lit === item.id ? 'bg-accent' : 'bg-surface hover:bg-card-active'} disabled:opacity-50`}
          disabled={disabled}
          key={item.id}
          onClick={() => onPick(item.id)}
        >
          <Text color={lit === item.id ? TextColors.button : TextColors.secondary}>{item.text}</Text>
        </button>
      ))}
    </div>
  );
}

export default function OutputSharpeningRow({ value, onChange, disabled }: Props) {
  const t = useAgTranslation();
  const media = chosenMedia(value);
  const mediaText: Record<SharpenMediaChoice, string> = {
    Screen: t('exportSharpenScreen'),
    MattePaper: t('exportSharpenMattePaper'),
    GlossyPaper: t('exportSharpenGlossyPaper'),
  };
  const amountText = { Low: t('exportSharpenLow'), Standard: t('exportSharpenStandard'), High: t('exportSharpenHigh') };
  const mediaItems = [
    { id: 'Off' as const, text: t('exportSharpenOff') },
    ...SHARPEN_MEDIA.map((id) => ({ id, text: mediaText[id] })),
  ];
  return (
    <div className="space-y-2 pt-1">
      <div className="flex flex-col gap-1">
        <Text variant={TextVariants.label} className="cursor-default" data-tooltip={t('exportSharpenForTip')}>
          {t('exportSharpenFor')}
        </Text>
        <Choices
          disabled={disabled}
          items={mediaItems}
          label={t('exportSharpenFor')}
          lit={media ?? 'Off'}
          onPick={(id) => onChange(withMedia(value, id === 'Off' ? null : id))}
          testId="sharpen-media"
        />
      </div>
      {media && (
        <>
          <div className="flex flex-col gap-1">
            <Text variant={TextVariants.label}>{t('exportSharpenAmount')}</Text>
            <Choices
              disabled={disabled}
              items={SHARPEN_AMOUNTS.map((id) => ({ id, text: amountText[id] }))}
              label={t('exportSharpenAmount')}
              lit={chosenAmount(value)}
              onPick={(id) => onChange(withAmount(value, id))}
              testId="sharpen-amount"
            />
          </div>
          <Text variant={TextVariants.small}>
            {isPaper(media) ? t('exportSharpenHintPaper') : t('exportSharpenHintScreen')}
          </Text>
        </>
      )}
    </div>
  );
}
