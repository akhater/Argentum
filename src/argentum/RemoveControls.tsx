/**
 * How an area is filled in: the prompt, the built-in fill or a connected AI
 * service, and the button. One set for a mask with Remove and for Quick Eraser.
 * The controls are RapidRAW's, moved here from its AI panel.
 */

import { useEffect, useState } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import { Loader2, Send, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import Button from '../components/ui/Button';
import Input from '../components/ui/Input';
import Text from '../components/ui/Text';
import { Mask, type SubMask } from '../components/panel/right/Masks';
import { useAiMasking } from '../hooks/useAiMasking';
import { useEditorActions } from '../hooks/useEditorActions';
import { useEditorStore } from '../store/useEditorStore';
import { useProcessStore } from '../store/useProcessStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { TextColors, TextVariants, TextWeights } from '../types/typography';
import type { Adjustments, AiPatch } from '../utils/adjustments';
import { useAgTranslation } from './locales';

/** Whether the fill is ready, as a dot; the rest on hover. */
function FillStatus({ connector, connected }: { connector: boolean; connected: boolean }) {
  const { t } = useTranslation();
  const ready = !connector || connected;
  return (
    <div
      className="flex items-center gap-2"
      data-tooltip={t(
        !connector
          ? 'editor.ai.connection.builtinDesc'
          : connected
            ? 'editor.ai.connection.connectorConnectedDesc'
            : 'editor.ai.connection.connectorDisconnectedDesc',
      )}
    >
      <div className={`w-2 h-2 rounded-full ${ready ? 'bg-green-500' : 'bg-red-500'}`} />
      <Text variant={TextVariants.small}>
        {t(connector ? 'editor.ai.connection.connectorLabel' : 'editor.ai.connection.builtinLabel')}{' '}
        {t(ready ? 'editor.ai.connection.ready' : 'editor.ai.connection.notDetected')}
      </Text>
    </div>
  );
}

export default function RemoveControls({ patch }: { patch: AiPatch }) {
  const { t } = useTranslation();
  const ag = useAgTranslation();
  const { setAdjustments } = useEditorActions();
  const { handleGenerativeReplace, handleCancelAiTask } = useAiMasking();
  const connector = useSettingsStore((s) => s.appSettings?.aiProvider === 'ai-connector');
  const connected = useEditorStore((s) => s.isAIConnectorConnected);
  const activeAiTasks = useProcessStore((s) => s.activeAiTasks);
  const aiModelDownloadStatus = useProcessStore((s) => s.aiModelDownloadStatus);
  const isGenerativeAvailable = connector && connected;
  const isQuickErasePatch = patch.subMasks.some((sm: SubMask) => sm.type === Mask.QuickEraser);
  const running = Boolean(activeAiTasks[patch.id]) || Boolean(patch.isLoading);

  const [prompt, setPrompt] = useState(patch.prompt || '');
  // Argentum: the built-in fill unless this one was described.
  const [wantsBasic, setWantsBasic] = useState(isQuickErasePatch || !patch.prompt);
  const useFastInpaint = !isGenerativeAvailable || wantsBasic;

  useEffect(() => {
    setPrompt(patch.prompt || '');
    setWantsBasic(isQuickErasePatch || !patch.prompt);
  }, [patch.id, patch.prompt, isQuickErasePatch]);

  const savePrompt = () =>
    setAdjustments((prev: Adjustments) => ({
      ...prev,
      aiPatches: prev.aiPatches.map((p) => (p.id === patch.id ? { ...p, prompt } : p)),
    }));
  const run = () => {
    // Argentum: a saved prompt says the fill was described, which only its button repeats (useRefill.ts).
    handleGenerativeReplace(patch.id, useFastInpaint ? '' : prompt, useFastInpaint);
  };

  return (
    <div className="space-y-4 pt-2">
      <FillStatus connector={connector} connected={connected} />
      {aiModelDownloadStatus && aiModelDownloadStatus.includes('Inpainting') && (
        <Text
          as="div"
          variant={TextVariants.small}
          color={TextColors.accent}
          weight={TextWeights.medium}
          className="p-3 bg-card-active rounded-md border border-surface flex items-center gap-3"
        >
          <Loader2 size={16} className="animate-spin shrink-0" />
          <div className="leading-relaxed">
            <Text variant={TextVariants.small}>{t('editor.ai.settings.downloading')}</Text>
            <span>{aiModelDownloadStatus}</span>
          </div>
        </Text>
      )}

      <Text variant={TextVariants.small}>
        {isQuickErasePatch
          ? t('editor.ai.settings.quickEraseDesc')
          : useFastInpaint
            ? t('editor.ai.settings.fastInpaintDesc')
            : t('editor.ai.settings.generativeDesc')}
      </Text>

      <div>
        {/* Argentum: the two fills side by side, the built-in one first. */}
        <div
          className="space-y-1"
          role="radiogroup"
          data-tooltip={isGenerativeAvailable ? undefined : t('editor.ai.settings.basicInpaintTooltipDisabled')}
        >
          {(
            [
              [true, t('editor.ai.settings.useBasicInpaint')],
              [false, ag('selectiveDescribe')],
            ] as const
          ).map(([basic, label]) => (
            <label key={label} className="flex items-center gap-2 text-sm cursor-pointer">
              <input
                type="radio"
                className="accent-accent"
                name={`fill-${patch.id}`}
                checked={useFastInpaint === basic}
                disabled={running || (!basic && !isGenerativeAvailable)}
                onChange={() => setWantsBasic(basic)}
              />
              {label}
            </label>
          ))}
        </div>

        <AnimatePresence>
          {!useFastInpaint && (
            <motion.div
              animate={{ opacity: 1, height: 'auto', marginTop: '0.75rem' }}
              className="overflow-hidden"
              exit={{ opacity: 0, height: 0, marginTop: 0 }}
              initial={{ opacity: 0, height: 0, marginTop: 0 }}
              transition={{ duration: 0.2 }}
            >
              <div className="flex items-center gap-2">
                <Input
                  className="grow"
                  disabled={running}
                  onChange={(e: React.ChangeEvent<HTMLInputElement>) => setPrompt(e.target.value)}
                  onBlur={savePrompt}
                  onKeyDown={(e: React.KeyboardEvent) => {
                    if (e.key === 'Enter' && !running) run();
                  }}
                  placeholder={t('editor.ai.settings.placeholder')}
                  type="text"
                  value={prompt}
                />
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </div>

      {running ? (
        <Button
          className="group w-full bg-red-500/15 hover:bg-red-500/25 text-red-400 border border-red-500/30 transition-colors"
          onClick={() => handleCancelAiTask(patch.id)}
        >
          <span className="flex items-center justify-center group-hover:hidden">
            <Loader2 size={16} className="animate-spin mr-2" />
            {t('editor.ai.settings.generating')}
          </span>
          <span className="hidden items-center justify-center group-hover:flex">
            <X size={16} className="mr-2" />
            {t('editor.ai.settings.cancelGeneration')}
          </span>
        </Button>
      ) : (
        <Button className="w-full" disabled={patch.subMasks.length === 0} onClick={run}>
          <Send size={16} />
          <span className="ml-2">
            {patch.agStale
              ? ag('selectiveRunAgain')
              : useFastInpaint
                ? t('editor.ai.settings.inpaintSelectionButton')
                : t('editor.ai.settings.generateWithAiButton')}
          </span>
        </Button>
      )}
    </div>
  );
}
