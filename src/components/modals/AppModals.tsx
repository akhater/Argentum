import { lazy } from 'react';
import { useShallow } from 'zustand/react/shallow';
import { useUIStore } from '../../store/useUIStore';
import { useSettingsStore } from '../../store/useSettingsStore';
import { useProcessStore } from '../../store/useProcessStore';
import { useEditorStore } from '../../store/useEditorStore';
import CopyPasteSettingsModal from './CopyPasteSettingsModal';
import type { DenoiseMethod } from './DenoiseModal';
import CreateFolderModal from './CreateFolderModal';
import RenameFolderModal from './RenameFolderModal';
import RenameFileModal from './RenameFileModal';
import ConfirmModal from './ConfirmModal';
import { LazyDialog } from './LazyDialog';
import { AppSettings, ImageFlag } from '../ui/AppProperties';
import { CopyPasteSettings } from '../../utils/adjustments';
import { fileNameOf } from '../../argentum/paths';

// Big, rarely opened dialogs: their code loads on first open (see LazyDialog).
const PanoramaModal = lazy(() => import('./PanoramaModal'));
const HdrModal = lazy(() => import('./HdrModal'));
const FocusStackModal = lazy(() => import('./FocusStackModal'));
const NegativeConversionModal = lazy(() => import('./NegativeConversionModal'));
const DenoiseModal = lazy(() => import('./DenoiseModal'));
const CullingModal = lazy(() => import('./CullingModal'));
const CollageModal = lazy(() => import('./CollageModal'));

export interface AppModalsProps {
  handleImageSelect: (path: string) => void;
  handleSavePanorama: () => Promise<string>;
  handleStartPanorama: (paths: string[]) => void;
  handleSaveHdr: () => Promise<string>;
  handleStartHdr: (paths: string[]) => void;
  handleStartFocusStack: (paths: string[]) => void;
  handleSaveFocusStack: () => Promise<string>;
  refreshImageList: () => Promise<void>;
  handleApplyDenoise: (intensity: number, method: DenoiseMethod) => Promise<void>;
  handleBatchDenoise: (intensity: number, method: DenoiseMethod, paths: string[]) => Promise<string[]>;
  handleSaveDenoisedImage: () => Promise<string>;
  handleCreateFolder: (folderName: string) => Promise<void>;
  handleRenameFolder: (newName: string) => Promise<void>;
  handleSaveRename: (nameTemplate: string) => Promise<void>;
  handleSetFlag: (flag: ImageFlag | null, paths?: string[]) => void;
  handleRate: (rating: number, paths?: string[]) => void;
  executeDelete: (paths: string[], options: any) => Promise<void>;
  handleSaveCollage: (base64Data: string, firstPath: string) => Promise<string>;
}

export default function AppModals(props: AppModalsProps) {
  const { appSettings, handleSettingsChange } = useSettingsStore(
    useShallow((state) => ({
      appSettings: state.appSettings,
      handleSettingsChange: state.handleSettingsChange,
    })),
  );

  const {
    isCreateFolderModalOpen,
    isRenameFolderModalOpen,
    isRenameFileModalOpen,
    isCopyPasteSettingsModalOpen,
    folderActionTarget,
    renameTargetPaths,
    confirmModalState,
    panoramaModalState,
    hdrModalState,
    focusStackModalState,
    negativeModalState,
    denoiseModalState,
    cullingModalState,
    collageModalState,
    setUI,
  } = useUIStore(
    useShallow((state) => ({
      isCreateFolderModalOpen: state.isCreateFolderModalOpen,
      isRenameFolderModalOpen: state.isRenameFolderModalOpen,
      isRenameFileModalOpen: state.isRenameFileModalOpen,
      isCopyPasteSettingsModalOpen: state.isCopyPasteSettingsModalOpen,
      folderActionTarget: state.folderActionTarget,
      renameTargetPaths: state.renameTargetPaths,
      confirmModalState: state.confirmModalState,
      panoramaModalState: state.panoramaModalState,
      hdrModalState: state.hdrModalState,
      focusStackModalState: state.focusStackModalState,
      negativeModalState: state.negativeModalState,
      denoiseModalState: state.denoiseModalState,
      cullingModalState: state.cullingModalState,
      collageModalState: state.collageModalState,
      setUI: state.setUI,
    })),
  );

  const { thumbnails, aiModelDownloadStatus } = useProcessStore(
    useShallow((state) => ({
      thumbnails: state.thumbnails,
      aiModelDownloadStatus: state.aiModelDownloadStatus,
    })),
  );

  const { selectedImage, finalPreviewUrl } = useEditorStore(
    useShallow((state) => ({
      selectedImage: state.selectedImage,
      finalPreviewUrl: state.finalPreviewUrl,
    })),
  );

  const closeConfirmModal = () => {
    setUI((state) => ({ confirmModalState: { ...state.confirmModalState, isOpen: false } }));
  };

  const closePanorama = () =>
    setUI({
      panoramaModalState: {
        isOpen: false,
        isProcessing: false,
        progressMessage: '',
        finalImageBase64: null,
        error: null,
        stitchingSourcePaths: [],
      },
    });
  const closeHdr = () =>
    setUI({
      hdrModalState: {
        isOpen: false,
        isProcessing: false,
        progressMessage: '',
        finalImageBase64: null,
        error: null,
        stitchingSourcePaths: [],
      },
    });
  const closeFocusStack = () =>
    setUI({
      focusStackModalState: {
        isOpen: false,
        isProcessing: false,
        progressMessage: '',
        finalImageBase64: null,
        depthMapBase64: null,
        error: null,
        sourcePaths: [],
      },
    });
  const closeNegative = () =>
    setUI((state) => ({ negativeModalState: { ...state.negativeModalState, isOpen: false } }));
  const closeDenoise = () => setUI((state) => ({ denoiseModalState: { ...state.denoiseModalState, isOpen: false } }));
  const closeCulling = () =>
    setUI({ cullingModalState: { isOpen: false, progress: null, suggestions: null, error: null, pathsToCull: [] } });
  const closeCollage = () => setUI({ collageModalState: { isOpen: false, sourceImages: [] } });

  return (
    <>
      <CopyPasteSettingsModal
        isOpen={isCopyPasteSettingsModalOpen}
        onClose={() => setUI({ isCopyPasteSettingsModalOpen: false })}
        settings={appSettings?.copyPasteSettings as CopyPasteSettings}
        onSave={(newSettings) =>
          handleSettingsChange({ ...appSettings, copyPasteSettings: newSettings } as AppSettings)
        }
      />
      <LazyDialog isOpen={panoramaModalState.isOpen} onClose={closePanorama}>
        <PanoramaModal
          error={panoramaModalState.error}
          finalImageBase64={panoramaModalState.finalImageBase64}
          imageCount={panoramaModalState.stitchingSourcePaths.length}
          isOpen={panoramaModalState.isOpen}
          isProcessing={panoramaModalState.isProcessing}
          loadingImageUrl={
            panoramaModalState.stitchingSourcePaths.length > 0
              ? thumbnails[
                  panoramaModalState.stitchingSourcePaths[
                    Math.floor(panoramaModalState.stitchingSourcePaths.length / 2)
                  ]
                ] || null
              : null
          }
          onClose={closePanorama}
          onOpenFile={(path: string) => props.handleImageSelect(path)}
          onSave={props.handleSavePanorama}
          onStitch={() => props.handleStartPanorama(panoramaModalState.stitchingSourcePaths)}
          progressMessage={panoramaModalState.progressMessage}
        />
      </LazyDialog>
      <LazyDialog isOpen={hdrModalState.isOpen} onClose={closeHdr}>
        <HdrModal
          error={hdrModalState.error}
          finalImageBase64={hdrModalState.finalImageBase64}
          imageCount={hdrModalState.stitchingSourcePaths.length}
          isOpen={hdrModalState.isOpen}
          isProcessing={hdrModalState.isProcessing}
          loadingImageUrl={
            hdrModalState.stitchingSourcePaths.length > 0
              ? thumbnails[
                  hdrModalState.stitchingSourcePaths[Math.floor(hdrModalState.stitchingSourcePaths.length / 2)]
                ] || null
              : null
          }
          onClose={closeHdr}
          onOpenFile={(path: string) => props.handleImageSelect(path)}
          onSave={props.handleSaveHdr}
          onMerge={() => props.handleStartHdr(hdrModalState.stitchingSourcePaths)}
          progressMessage={hdrModalState.progressMessage}
        />
      </LazyDialog>
      <LazyDialog isOpen={focusStackModalState.isOpen} onClose={closeFocusStack}>
        <FocusStackModal
          error={focusStackModalState.error}
          finalImageBase64={focusStackModalState.finalImageBase64}
          imageCount={focusStackModalState.sourcePaths.length}
          isOpen={focusStackModalState.isOpen}
          isProcessing={focusStackModalState.isProcessing}
          loadingImageUrl={
            focusStackModalState.sourcePaths.length > 0
              ? thumbnails[focusStackModalState.sourcePaths[Math.floor(focusStackModalState.sourcePaths.length / 2)]] ||
                null
              : null
          }
          depthMapBase64={focusStackModalState.depthMapBase64}
          onClose={closeFocusStack}
          onOpenFile={(path: string) => props.handleImageSelect(path)}
          onSave={props.handleSaveFocusStack}
          onMerge={() => props.handleStartFocusStack(focusStackModalState.sourcePaths)}
          progressMessage={focusStackModalState.progressMessage}
        />
      </LazyDialog>
      <LazyDialog isOpen={negativeModalState.isOpen} onClose={closeNegative}>
        <NegativeConversionModal
          isOpen={negativeModalState.isOpen}
          onClose={closeNegative}
          targetPaths={negativeModalState.targetPaths}
          onSave={(savedPaths) => {
            props.refreshImageList().then(() => {
              if (
                selectedImage &&
                negativeModalState.targetPaths.includes(selectedImage.path) &&
                savedPaths.length > 0
              ) {
                props.handleImageSelect(savedPaths[0]);
              }
            });
          }}
        />
      </LazyDialog>
      <LazyDialog isOpen={denoiseModalState.isOpen} onClose={closeDenoise}>
        <DenoiseModal
          isOpen={denoiseModalState.isOpen}
          onClose={closeDenoise}
          onDenoise={props.handleApplyDenoise}
          onBatchDenoise={props.handleBatchDenoise}
          onSave={props.handleSaveDenoisedImage}
          onOpenFile={props.handleImageSelect}
          previewBase64={denoiseModalState.previewBase64}
          originalBase64={denoiseModalState.originalBase64 || null}
          isProcessing={denoiseModalState.isProcessing}
          error={denoiseModalState.error}
          progressMessage={denoiseModalState.progressMessage}
          aiModelDownloadStatus={aiModelDownloadStatus}
          isRaw={denoiseModalState.isRaw}
          targetPaths={denoiseModalState.targetPaths}
          loadingImageUrl={
            denoiseModalState.targetPaths.length > 0
              ? thumbnails[denoiseModalState.targetPaths[0]] ||
                (selectedImage?.path === denoiseModalState.targetPaths[0] ? finalPreviewUrl : null)
              : null
          }
        />
      </LazyDialog>
      <CreateFolderModal
        isOpen={isCreateFolderModalOpen}
        onClose={() => setUI({ isCreateFolderModalOpen: false })}
        onSave={props.handleCreateFolder}
      />
      <RenameFolderModal
        currentName={folderActionTarget ? fileNameOf(folderActionTarget) : ''}
        isOpen={isRenameFolderModalOpen}
        onClose={() => setUI({ isRenameFolderModalOpen: false })}
        onSave={props.handleRenameFolder}
      />
      <RenameFileModal
        filesToRename={renameTargetPaths}
        isOpen={isRenameFileModalOpen}
        onClose={() => setUI({ isRenameFileModalOpen: false })}
        onSave={props.handleSaveRename}
      />
      <ConfirmModal {...confirmModalState} onClose={closeConfirmModal} />
      <LazyDialog isOpen={cullingModalState.isOpen} onClose={closeCulling}>
        <CullingModal
          isOpen={cullingModalState.isOpen}
          onClose={closeCulling}
          progress={cullingModalState.progress}
          suggestions={cullingModalState.suggestions}
          error={cullingModalState.error}
          imagePaths={cullingModalState.pathsToCull}
          thumbnails={thumbnails}
          onApply={(action, paths) => {
            if (action === 'reject') {
              props.handleSetFlag(ImageFlag.Reject, paths);
            } else if (action === 'rate_zero') {
              props.handleRate(1, paths);
            } else if (action === 'delete') {
              props.executeDelete(paths, { includeAssociated: false });
            }
            setUI({
              cullingModalState: { isOpen: false, progress: null, suggestions: null, error: null, pathsToCull: [] },
            });
          }}
          onError={(err) => {
            setUI((state) => ({ cullingModalState: { ...state.cullingModalState, error: err, progress: null } }));
          }}
        />
      </LazyDialog>
      <LazyDialog isOpen={collageModalState.isOpen} onClose={closeCollage}>
        <CollageModal
          isOpen={collageModalState.isOpen}
          onClose={closeCollage}
          onSave={props.handleSaveCollage}
          sourceImages={collageModalState.sourceImages}
          thumbnails={thumbnails}
        />
      </LazyDialog>
    </>
  );
}
