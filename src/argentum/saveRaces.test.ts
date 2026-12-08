/* eslint-disable @typescript-eslint/no-explicit-any */
// A command that reads, copies, moves or deletes a sidecar is not sent while a save is still writing:
// it would take the edit from before, or the save would write the file back where it was.
import { createElement } from 'react';
import { renderToString } from 'react-dom/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const backend = vi.hoisted(() => ({ calls: [] as string[], menu: [] as any[] }));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string) => {
    backend.calls.push(command);
    return Promise.resolve(undefined);
  },
}));
vi.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (key: string) => key }) }));
vi.mock('react-toastify', () => ({ toast: { error: vi.fn(), info: vi.fn(), success: vi.fn() } }));
vi.mock('../context/ContextMenuContext', () => ({
  useContextMenu: () => ({ showContextMenu: (_x: number, _y: number, options: any[]) => (backend.menu = options) }),
}));

import { useAppContextMenus } from '../hooks/useAppContextMenus';
import { useEditorActions } from '../hooks/useEditorActions';
import { useFileOperations } from '../hooks/useFileOperations';
import { useEditorStore } from '../store/useEditorStore';
import { useLibraryStore } from '../store/useLibraryStore';
import { useProcessStore } from '../store/useProcessStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useUIStore } from '../store/useUIStore';
import { Invokes } from '../components/ui/AppProperties';
import { inSaveOrder, savesSettled } from './savesInFlight';

const sources = import.meta.glob<string>(['../**/*.{ts,tsx}', '!../**/*.test.ts'], {
  query: '?raw',
  import: 'default',
  eager: true,
});

function hook<T>(use: () => T): T {
  let result!: T;
  renderToString(
    createElement(() => {
      result = use();
      return null;
    }),
  );
  return result;
}

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));
const nothing = async () => {};
const photo = '/p/a.CR2';
const files = () => hook(() => useFileOperations(nothing, nothing, nothing, nothing, [{ path: photo }]));

/** The command is held back while a save of `saving` is writing, and sent once it has. */
async function waitsForSave(saving: string, command: string, act: () => unknown) {
  let finish = () => {};
  void inSaveOrder([saving], () => new Promise<void>((resolve) => (finish = resolve)));
  const done = act();
  await settled();
  const early = backend.calls.includes(command);
  finish();
  await done;
  await savesSettled();
  await settled();
  expect(early, `${command} was sent while the save was writing`).toBe(false);
  expect(backend.calls).toContain(command);
}

/** An entry of the thumbnail's menu, by the translation keys down to it. */
function menuEntry(...labels: string[]) {
  const menus = hook(() => useAppContextMenus({ refreshImageList: nothing } as any));
  menus.handleThumbnailContextMenu({ preventDefault() {}, stopPropagation() {}, clientX: 0, clientY: 0 }, photo);
  let options = backend.menu;
  let entry: any;
  for (const label of labels) {
    entry = options.find((option) => option.label === label);
    options = entry.submenu;
  }
  return entry.onClick as () => unknown;
}

beforeEach(() => {
  backend.calls.length = 0;
  useUIStore.setState({ activeView: 'library', renameTargetPaths: [photo], folderActionTarget: '/p' });
  useEditorStore.setState({ selectedImage: null });
  useLibraryStore.setState({ currentFolderPath: '/dest', multiSelectedPaths: [photo], libraryActivePath: null });
  useProcessStore.setState({ copiedFilePaths: [photo] });
  useSettingsStore.setState({ appSettings: {} as never, handleSettingsChange: nothing as never });
});

describe('an action on a photo that is still being saved', () => {
  // A save of a virtual copy is a save of the photo's files too: a rename or delete takes both.
  const copy = `${photo}?vc=a1b2c3`;

  it.each<[string, string, () => unknown]>([
    ['delete', 'delete_files_from_disk', () => files().executeDelete([photo])],
    ['rename', Invokes.RenameFiles, () => files().handleSaveRename('trip')],
    ['folder rename', Invokes.RenameFolder, () => files().handleRenameFolder('rome')],
    ['move', Invokes.MoveFiles, () => files().handlePasteFiles('move')],
    ['file copy', Invokes.CopyFiles, () => files().handlePasteFiles('copy')],
  ])('%s waits', async (_name, command, act) => {
    await waitsForSave(copy, command, act);
  });

  it.each<[string, string, string[]]>([
    [
      'virtual copy',
      Invokes.CreateVirtualCopy,
      ['contextMenus.thumbnail.duplicateImage', 'contextMenus.thumbnail.virtualCopy'],
    ],
    [
      'duplicate',
      Invokes.DuplicateFile,
      ['contextMenus.thumbnail.duplicateImage', 'contextMenus.thumbnail.physicalCopy'],
    ],
  ])('%s waits', async (_name, command, labels) => {
    await waitsForSave(photo, command, menuEntry(...labels));
  });

  it.each<[string, string, () => unknown]>([
    [
      'batch lens correction',
      'apply_auto_lens_correction_to_paths',
      () => hook(useEditorActions).handleAutoLensCorrection([photo]),
    ],
    [
      'batch straighten',
      Invokes.ApplyAutoStraightenToPaths,
      () => hook(useEditorActions).handleAutoStraightenPaths([photo]),
    ],
  ])('%s waits', async (_name, command, act) => {
    await waitsForSave(photo, command, act);
  });
});

// These live inside components, which have no DOM to be clicked in here: the wait is asked for in
// the source, a few lines above the command.
describe('the same, where the action is inside a component', () => {
  it.each([
    ['components/panel/right/ExportPanel.tsx', 'await savedFirst(', 'invoke(Invokes.ExportImages'],
    ['components/panel/SettingsPanel.tsx', 'await savesWritten()', 'invoke(Invokes.ClearAllSidecars'],
    ['App.tsx', 'savesWritten()', 'invoke(Invokes.MoveFiles'],
    ['components/modals/CollageModal.tsx', 'await savedFirst(', 'invoke(Invokes.LoadMetadata'],
    ['argentum/SuperResolutionModal.tsx', 'await savedFirst(', "ag('batch_super_resolution'"],
    ['hooks/useAppContextMenus.ts', 'savesWritten()', 'invoke(Invokes.DeleteFolder'],
    ['hooks/useAppContextMenus.ts', 'savedFirst(', 'invoke(Invokes.ApplyAutoAdjustmentsToPaths'],
    [
      'argentum/looks/LooksPanel.tsx',
      'await savedFirst(',
      "invoke<{ adjustments?: Partial<Adjustments> | null }>('load_metadata'",
    ],
    ['argentum/looks/LooksPanel.tsx', 'inSaveOrder(', 'invoke(Invokes.ApplyAdjustmentsToPaths, group)'],
    ['hooks/useImageProcessing.ts', 'inSaveOrder(', 'invoke(Invokes.ApplyAdjustmentsToPaths'],
  ])('%s: %s before %s', (file, wait, command) => {
    const source = sources[file.startsWith('argentum/') ? `./${file.slice(9)}` : `../${file}`];
    const at = source.indexOf(command);
    expect(at).toBeGreaterThan(0);
    expect(
      source
        .slice(0, at + command.length)
        .split('\n')
        .slice(-12)
        .join('\n'),
    ).toContain(wait);
  });
});
