import React, { useCallback, useEffect, useRef } from 'react';
import {
  RotateCcw,
  Copy,
  ClipboardPaste,
  PencilSparkles,
  LayoutList,
  MoreHorizontal,
  Check,
  RefreshCw,
  SlidersHorizontal,
} from 'lucide-react';
import clsx from 'clsx';
import { useTranslation } from 'react-i18next';
import BasicAdjustments from '../../adjustments/Basic';
import CurveGraph from '../../adjustments/Curves';
import ColorPanel from '../../adjustments/Color';
import DetailsPanel from '../../adjustments/Details';
import EffectsPanel from '../../adjustments/Effects';
import CollapsibleSection from '../../ui/CollapsibleSection';
import AdjustmentSectionsSubMenu from './AdjustmentSectionsSubMenu';
import { Adjustments, INITIAL_ADJUSTMENTS, getVisibleAdjustmentSections } from '../../../utils/adjustments';
import {
  EDIT_PAGES,
  EDIT_SECTION_KEYS,
  initialValues,
  PROFILE_KEYS,
  PROFILE_SECTION,
  SECTION_EYES_OPEN,
  type SectionVisibility,
} from '../../../argentum/editSections';
import ProfileSection from '../../../argentum/ProfileSection';
import EditedDot from '../../../argentum/EditedDot';
import { isSectionEdited, type PhotoStart } from '../../../argentum/editedSections';
import { useCameraDefaultProfile } from '../../../argentum/useCameraDefaultProfile';
import { useAgTranslation } from '../../../argentum/locales';
import EditPageRow from '../../../argentum/EditPageRow';
import VisibilityToggle from '../../ui/VisibilityToggle';
import { currentPage, openEditPage, pageOf, pagesShown } from '../../../argentum/editPages';
import { useContextMenu } from '../../../context/ContextMenuContext';
import { OPTION_SEPARATOR } from '../../ui/AppProperties';
import Text from '../../ui/Text';
import { TextVariants, TextColors, TextWeights } from '../../../types/typography';
import { useShallow } from 'zustand/react/shallow';
import { useEditorStore } from '../../../store/useEditorStore';
import { useSettingsStore } from '../../../store/useSettingsStore';
import { useUIStore } from '../../../store/useUIStore';
import { useEditorActions } from '../../../hooks/useEditorActions';

/**
 * Argentum: the Modern window's grid shows the selected photo's settings here,
 * read-only, without opening it: its values come in `readOnly`, nothing can be
 * changed, and Enter opens the photo to edit it.
 */
export interface ReadOnlyAdjustments {
  adjustments: Adjustments;
}

export default function Controls({ readOnly }: { readOnly?: ReadOnlyAdjustments }) {
  const { t } = useTranslation();
  const { showContextMenu } = useContextMenu();
  const {
    setAdjustments: setLiveAdjustments,
    handleAutoAdjustments,
    handleCopyAdjustments,
    handlePasteAdjustments,
    handleLutSelect,
    setLutPreviewOverride,
  } = useEditorActions();
  const setAdjustments = readOnly ? () => {} : setLiveAdjustments;

  const agT = useAgTranslation();
  const { appSettings, theme, handleSettingsChange } = useSettingsStore(
    useShallow((state) => ({
      appSettings: state.appSettings,
      theme: state.theme,
      handleSettingsChange: state.handleSettingsChange,
    })),
  );

  const visibleSections = getVisibleAdjustmentSections(appSettings?.adjustmentLayout);

  const { collapsibleSectionsState, setUI } = useUIStore(
    useShallow((state) => ({
      collapsibleSectionsState: state.collapsibleSectionsState,
      setUI: state.setUI,
    })),
  );

  const { liveAdjustments, copiedSectionAdjustments, histogram, selectedImage, isWbPickerActive, setEditor } =
    useEditorStore(
      useShallow((state) => ({
        liveAdjustments: state.adjustments,
        copiedSectionAdjustments: state.copiedSectionAdjustments,
        histogram: state.histogram,
        selectedImage: state.selectedImage,
        isWbPickerActive: state.isWbPickerActive,
        setEditor: state.setEditor,
      })),
    );

  const adjustments = readOnly?.adjustments ?? liveAdjustments;

  const setCopiedSectionAdjustments = useCallback(
    (val: any) => setEditor({ copiedSectionAdjustments: val }),
    [setEditor],
  );

  const toggleWbPicker = useCallback(
    () => setEditor((state) => ({ isWbPickerActive: !state.isWbPickerActive })),
    [setEditor],
  );

  const onDragStateChange = useCallback(
    (isDragging: boolean) => setEditor({ isSliderDragging: isDragging }),
    [setEditor],
  );

  const setCollapsibleState = useCallback(
    (updater: any) =>
      setUI((state) => ({
        collapsibleSectionsState: typeof updater === 'function' ? updater(state.collapsibleSectionsState) : updater,
      })),
    [setUI],
  );

  const handleToggleVisibility = (sectionName: string) => {
    setAdjustments((prev: Adjustments) => {
      const currentVisibility: SectionVisibility = prev.sectionVisibility || SECTION_EYES_OPEN;
      return {
        ...prev,
        sectionVisibility: {
          ...currentVisibility,
          [sectionName]: !currentVisibility[sectionName],
        },
      };
    });
  };

  // Argentum: every section as the panel arranges them, Profile included (argentum/editSections.ts).
  const handleResetAdjustments = () => {
    // RapidRAW caeb9940: src/components/panel/right/ControlsPanel.tsx - Reset is a step of its own.
    setAdjustments(
      (prev: Adjustments) => ({
        ...prev,
        ...initialValues([...Object.values(EDIT_SECTION_KEYS).flat(), ...PROFILE_KEYS]),
        // The Edit panel's eyes; the Crop tab's Lens Correction eye stays as it is.
        sectionVisibility: { ...prev.sectionVisibility, ...SECTION_EYES_OPEN },
      }),
      true,
    );
  };

  const handleToggleSection = (section: string) => {
    setCollapsibleState((prev: any) => {
      const isOpening = !prev[section];
      if (appSettings?.enableFocusMode && isOpening) {
        const newState = { ...prev };
        Object.keys(newState).forEach((key) => {
          newState[key] = false;
        });
        newState[section] = true;
        return newState;
      }
      return { ...prev, [section]: !prev[section] };
    });
  };

  // Argentum: a section that differs from how the photo starts has a dot beside its heading.
  // In the grid nothing is open, so nothing is known of the photo beyond its edit.
  const open = readOnly ? null : selectedImage;
  const isRaw = open?.isRaw === true;
  const photoStart: PhotoStart = {
    isRaw,
    asShot: open?.asShotWhiteBalance,
    cameraProfile: useCameraDefaultProfile(open?.exif?.Model, isRaw),
  };
  const edited = (id: string) => isSectionEdited(adjustments, id, photoStart);

  // Argentum: the section menu's Reset, also the reset button in a section's
  // header in the Modern look.
  const resetSection = (sectionName: string) => {
    const sectionKeys = EDIT_SECTION_KEYS[sectionName];
    if (!sectionKeys) {
      return;
    }
    setAdjustments((prev: Adjustments) => ({
      ...prev,
      ...initialValues(sectionKeys),
      sectionVisibility: {
        ...(prev.sectionVisibility || SECTION_EYES_OPEN),
        [sectionName]: true,
      },
    }));
  };

  // Argentum: the header's ⋯, what acts on the whole photo (modern-spec, Edit header).
  const moreMenu = (event: React.MouseEvent<HTMLButtonElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    const sync = appSettings?.copyPasteSettings;
    showContextMenu(rect.left, rect.bottom, [
      { label: t('ui.bottomBar.tooltips.copySettings'), icon: Copy, onClick: () => handleCopyAdjustments() },
      {
        label: t('ui.bottomBar.tooltips.pasteSettings'),
        icon: ClipboardPaste,
        onClick: () => handlePasteAdjustments(),
      },
      {
        label: `${t('modals.copyPaste.title')}…`,
        icon: SlidersHorizontal,
        onClick: () => setUI({ isCopyPasteSettingsModalOpen: true }),
      },
      { type: OPTION_SEPARATOR },
      {
        label: t('modals.copyPaste.autoSyncTitle'),
        // A tick while it is on.
        icon: sync?.autoSync ? Check : RefreshCw,
        disabled: !appSettings || !sync,
        onClick: () =>
          appSettings &&
          sync &&
          handleSettingsChange({ ...appSettings, copyPasteSettings: { ...sync, autoSync: !sync.autoSync } }),
      },
      { type: OPTION_SEPARATOR },
      // A section alone in its group has no header to hold its reset.
      ...(loneControls
        ? [
            {
              label: t('editor.adjustments.actions.resetSectionSettings', {
                section: t(`editor.adjustments.sections.${loneControls}` as 'editor.adjustments.title'),
              }),
              icon: RotateCcw,
              onClick: () => resetSection(loneControls),
            },
          ]
        : []),
      {
        label: t('editor.adjustments.actions.customizePanels'),
        icon: LayoutList,
        submenu: [{ customComponent: AdjustmentSectionsSubMenu }],
      },
    ]);
  };

  // Argentum: one group of sections shows at a time, picked in the row under the tabs. The others stay
  // mounted and only the Modern look hides them, so the Classic panel is as it was.
  const askedPage = useUIStore((state) => state.editPage);
  const listed = [...(selectedImage && !readOnly ? [PROFILE_SECTION] : []), ...visibleSections];
  // 'profile' in EDIT_PAGES is the Profile section, whatever its fold is kept under.
  const onPages = listed.map((id: string) => (id === PROFILE_SECTION ? 'profile' : id));
  const page = currentPage(askedPage, onPages);
  const pageTitle = (id: (typeof EDIT_PAGES)[number]['id']) =>
    String(t(`editor.adjustments.sections.${id === 'detail' ? 'details' : id}` as 'editor.adjustments.title'));
  // A group's name has the dot when any section on it has one.
  const pageEdited = (id: string) =>
    listed.some((section: string, at: number) => pageOf(onPages[at]) === id && edited(section));
  // A group of one section has no header for it: the row names it, and its eye and reset sit there.
  const onPage = EDIT_PAGES.find((entry) => entry.id === page)!.sections;
  const lone: string | null = onPage.length === 1 ? onPage[0] : null;
  const loneControls = lone && selectedImage && !readOnly && visibleSections.includes(lone) ? lone : null;
  // Its fold opens with it: the handles on the photo follow that (effects/onPhoto.tsx).
  const loneFolded = !!loneControls && !collapsibleSectionsState[loneControls as keyof typeof collapsibleSectionsState];
  useEffect(() => {
    if (loneFolded)
      setCollapsibleState((prev: typeof collapsibleSectionsState) => ({ ...prev, [loneControls!]: true }));
  }, [loneFolded, loneControls, setCollapsibleState]);
  const offPage = (section: string) => (pageOf(section) === page ? undefined : true);
  const scroller = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (scroller.current) scroller.current.scrollTop = 0;
  }, [page]);

  const handleSectionContextMenu = (event: any, sectionName: string) => {
    event.preventDefault();
    event.stopPropagation();

    const sectionKeys = EDIT_SECTION_KEYS[sectionName];
    if (!sectionKeys) {
      return;
    }

    const handleCopy = () => {
      const adjustmentsToCopy: any = {};
      for (const key of sectionKeys) {
        if (Object.prototype.hasOwnProperty.call(adjustments, key)) {
          adjustmentsToCopy[key] = JSON.parse(JSON.stringify(adjustments[key as keyof Adjustments]));
        }
      }
      setCopiedSectionAdjustments({ section: sectionName, values: adjustmentsToCopy });
    };

    const handlePaste = () => {
      if (!copiedSectionAdjustments || copiedSectionAdjustments.section !== sectionName) {
        return;
      }
      setAdjustments((prev: Adjustments) => ({
        ...prev,
        ...copiedSectionAdjustments.values,
        sectionVisibility: {
          ...(prev.sectionVisibility || SECTION_EYES_OPEN),
          [sectionName]: true,
        },
      }));
    };

    const isPasteAllowed = copiedSectionAdjustments && copiedSectionAdjustments.section === sectionName;
    const translatedSection = t(`editor.adjustments.sections.${sectionName}`);

    const pasteLabel = copiedSectionAdjustments
      ? t('editor.adjustments.actions.pasteLabel', { section: translatedSection })
      : t('editor.adjustments.actions.pasteSettings');

    const options: any = [
      {
        label: t('editor.adjustments.actions.copySectionSettings', { section: translatedSection }),
        icon: Copy,
        onClick: handleCopy,
      },
      { label: pasteLabel, icon: ClipboardPaste, onClick: handlePaste, disabled: !isPasteAllowed },
      { type: OPTION_SEPARATOR },
      {
        label: t('editor.adjustments.actions.resetSectionSettings', { section: translatedSection }),
        icon: RotateCcw,
        onClick: () => resetSection(sectionName),
      },
      { type: OPTION_SEPARATOR },
      {
        label: t('editor.adjustments.actions.customizePanels'),
        icon: LayoutList,
        submenu: [{ customComponent: AdjustmentSectionsSubMenu }],
      },
    ];

    showContextMenu(event.clientX, event.clientY, options);
  };

  return (
    // Argentum: data-ag-adjustments is what the Modern look (modern/modern.css) restyles.
    <div className="flex flex-col h-full" data-ag-adjustments>
      <div className="p-3 flex justify-between items-center shrink-0 border-b border-surface" data-ag-page-head>
        <Text variant={TextVariants.title}>{t('editor.adjustments.title')}</Text>
        {(selectedImage || readOnly) && (
          <EditPageRow
            label={t('editor.adjustments.title')}
            pages={pagesShown(onPages).map(({ id }) => ({ id, title: pageTitle(id), edited: pageEdited(id) }))}
            current={page}
            onPick={openEditPage}
          />
        )}
        <div className="flex items-center gap-1">
          {loneControls && (
            <VisibilityToggle
              isVisible={(adjustments.sectionVisibility || SECTION_EYES_OPEN)[loneControls as keyof SectionVisibility]}
              onToggle={() => handleToggleVisibility(loneControls)}
            />
          )}
          <button
            className="p-2 rounded-full hover:bg-surface disabled:opacity-50 disabled:cursor-not-allowed transition-colors"
            disabled={!selectedImage}
            onClick={handleAutoAdjustments}
            data-tooltip={t('editor.adjustments.tooltips.autoAdjust')}
          >
            <PencilSparkles size={18} />
          </button>
          <button
            className="p-2 rounded-full hover:bg-surface disabled:opacity-50 disabled:cursor-not-allowed transition-colors"
            disabled={!selectedImage}
            onClick={handleResetAdjustments}
            data-tooltip={t('editor.adjustments.tooltips.resetAdjustments')}
          >
            <RotateCcw size={18} />
          </button>
          <button
            className="p-2 rounded-full hover:bg-surface disabled:opacity-50 disabled:cursor-not-allowed transition-colors"
            disabled={!selectedImage}
            onClick={moreMenu}
            data-tooltip={agT('editMoreTip')}
          >
            <MoreHorizontal size={18} />
          </button>
        </div>
      </div>

      <div
        ref={scroller}
        data-ag-page={page}
        className={clsx('grow overflow-y-scroll p-3 flex flex-col gap-2', readOnly && 'agm-readonly')}
        inert={!!readOnly}
      >
        {/* Argentum: Profile first, ahead of the sections the Customise menu orders. */}
        {selectedImage && !readOnly && (
          <ProfileSection
            adjustments={adjustments}
            setAdjustments={setAdjustments}
            tonemapperOverride={!!appSettings?.tonemapperOverrideEnabled}
            onToggle={() => handleToggleSection(PROFILE_SECTION)}
            edited={edited(PROFILE_SECTION)}
          />
        )}
        {selectedImage || readOnly ? (
          visibleSections.map((sectionName: string) => {
            const SectionComponent: any = {
              basic: BasicAdjustments,
              curves: CurveGraph,
              color: ColorPanel,
              details: DetailsPanel,
              effects: EffectsPanel,
            }[sectionName];

            const title = t(`editor.adjustments.sections.${sectionName}`);
            const sectionVisibility = adjustments.sectionVisibility || SECTION_EYES_OPEN;

            return (
              <div className="shrink-0 group relative" key={sectionName} data-ag-off-page={offPage(sectionName)}>
                <CollapsibleSection
                  isContentVisible={sectionVisibility[sectionName as keyof SectionVisibility]}
                  headless={sectionName === lone}
                  isOpen={
                    sectionName === lone ||
                    collapsibleSectionsState[sectionName as keyof typeof collapsibleSectionsState]
                  }
                  onContextMenu={(e: any) => handleSectionContextMenu(e, sectionName)}
                  onToggle={() => handleToggleSection(sectionName)}
                  onToggleVisibility={() => handleToggleVisibility(sectionName)}
                  title={title}
                  mark={edited(sectionName) && <EditedDot />}
                >
                  <SectionComponent
                    adjustments={adjustments}
                    setAdjustments={setAdjustments}
                    histogram={histogram}
                    theme={theme}
                    handleLutSelect={handleLutSelect}
                    onLutHover={setLutPreviewOverride}
                    appSettings={appSettings}
                    asShotWhiteBalance={readOnly ? undefined : selectedImage?.asShotWhiteBalance}
                    isWbPickerActive={isWbPickerActive}
                    toggleWbPicker={toggleWbPicker}
                    onDragStateChange={onDragStateChange}
                  />
                </CollapsibleSection>
                {/* Argentum: over the header's right end, shown only in the Modern look (modernLook.css). */}
                {sectionName !== lone && (
                  <button
                    className="ag-section-reset"
                    onClick={() => resetSection(sectionName)}
                    data-tooltip={t('editor.adjustments.actions.resetSectionSettings', { section: title })}
                    aria-label={t('editor.adjustments.actions.resetSectionSettings', { section: title })}
                  >
                    <RotateCcw size={13} />
                  </button>
                )}
              </div>
            );
          })
        ) : (
          <div className="flex items-center justify-center h-full">
            <Text
              variant={TextVariants.heading}
              color={TextColors.secondary}
              weight={TextWeights.normal}
              className="text-center"
            >
              {t('editor.ai.noImageSelected')}
            </Text>
          </div>
        )}
      </div>
    </div>
  );
}
