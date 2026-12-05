import {
  Folder,
  FolderOpen,
  ChevronRight,
  ChevronUp,
  ChevronDown,
  Search,
  X,
  Plus,
  Plane,
  Mountain,
  Sun,
  Camera,
  Map,
  Heart,
  Star,
  Users,
  User,
  Car,
  Briefcase,
  Check,
  MoveRight,
  ArrowLeft,
  ArrowRight,
  FolderPlus,
  RefreshCw,
  Menu,
  HardDrive,
  Usb,
} from 'lucide-react';
import clsx from 'clsx';
import { motion, AnimatePresence, LayoutGroup } from 'framer-motion';
import { useState, useMemo, useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { useDroppable } from '@dnd-kit/core';
import Text from '../../ui/Text';
import { TextColors, TextVariants, TextWeights } from '../../../types/typography';
import { useShallow } from 'zustand/react/shallow';
import { useLibraryStore } from '../../../store/useLibraryStore';
import { useSettingsStore } from '../../../store/useSettingsStore';
import { useModernLayout } from '../../../argentum/layout/editorLayout';
import { driveName, readFoldedDisks, refreshModernTrees, useModernFolders } from '../../../argentum/modern/folders';
import RecentFolders, { RECENT_FOLDED } from '../../../argentum/modern/RecentFolders';
import { rowWantsCount, useFolderCount } from '../../../argentum/modern/folderCounts';
import { FOLD_CONTROL, treeRow, useTreeKeys } from '../../../argentum/modern/treeKeys';
import { formatSize } from '../../../argentum/formatSize';
import { useAgTranslation } from '../../../argentum/locales';
import { FolderTreeSort, SortDirection } from '../../ui/AppProperties';
import { useLibraryActions } from '../../../hooks/useLibraryActions';

export interface FolderTree {
  children: FolderTree[];
  isDir: boolean;
  name: string;
  path: string;
  imageCount?: number;
  hasSubdirs?: boolean;
  /** Listed but not looked inside: the arrow is a guess until it is opened. */
  unread?: boolean;
  modified?: number;
  created?: number;
}

interface FolderTreeProps {
  isResizing: boolean;
  onContextMenu(event: any, path: string | null, isPinned?: boolean): void;
  onFolderSelect(folder: string, skipHistory?: boolean): void;
  onToggleFolder(folder: string): void;
  onOpenFolder(): void;
  onNavBack(): void;
  onNavForward(): void;
  style: any;
  isInstantTransition: boolean;
}

interface TreeNodeProps {
  sectionId: string;
  expandedFolders: Set<string>;
  isExpanded: boolean;
  node: FolderTree;
  onContextMenu(event: any, path: string, isPinned?: boolean): void;
  onFolderSelect(folder: string): void;
  onToggle(path: string): void;
  selectedPath: string | null;
  pinnedFolders: string[];
  showImageCounts: boolean;
  isInstantTransition: boolean;
  folderIcons: Record<string, string>;
  /** Argentum: how deep the row sits, for the Modern tree's keys. */
  depth?: number;
}

interface VisibleProps {
  index: number;
  total: number;
}

const FOLDER_ICONS: Record<string, React.ElementType> = {
  plane: Plane,
  mountain: Mountain,
  sun: Sun,
  camera: Camera,
  map: Map,
  heart: Heart,
  star: Star,
  users: Users,
  user: User,
  car: Car,
  briefcase: Briefcase,
};

const filterTree = (node: FolderTree | null, query: string): FolderTree | null => {
  if (!node) {
    return null;
  }

  const lowerCaseQuery = query.toLowerCase();
  const isMatch = node.name.toLowerCase().includes(lowerCaseQuery);

  if (!node.children || node.children.length === 0) {
    return isMatch ? node : null;
  }

  const filteredChildren = node.children
    .map((child: FolderTree) => filterTree(child, query))
    .filter((child: FolderTree | null): child is FolderTree => child !== null);

  if (isMatch || filteredChildren.length > 0) {
    return { ...node, children: filteredChildren };
  }

  return null;
};

const getAutoExpandedPaths = (node: FolderTree, paths: Set<string>) => {
  if (node.children && node.children.length > 0) {
    paths.add(node.path);
    node.children.forEach((child: FolderTree) => getAutoExpandedPaths(child, paths));
  }
};

const sortFolderTree = (nodes: FolderTree[], sort: FolderTreeSort): FolderTree[] => {
  if (!nodes) return [];
  const sorted = [...nodes].sort((a, b) => {
    let comparison = 0;
    if (sort.key === 'name') comparison = a.name.localeCompare(b.name);
    else if (sort.key === 'modified') comparison = (a.modified || 0) - (b.modified || 0);
    else if (sort.key === 'created') comparison = (a.created || 0) - (b.created || 0);
    else if (sort.key === 'imageCount') comparison = (a.imageCount || 0) - (b.imageCount || 0);
    return sort.order === SortDirection.Ascending ? comparison : -comparison;
  });
  return sorted.map((node) => ({
    ...node,
    children: node.children && node.children.length > 0 ? sortFolderTree(node.children, sort) : node.children,
  }));
};

function FolderOptionsMenu({
  sort,
  onChange,
  onAddFolder,
  onRefresh,
}: {
  sort: FolderTreeSort;
  onChange: (s: FolderTreeSort) => void;
  /** Absent in Modern, which lists every disk instead. */
  onAddFolder?: () => void;
  onRefresh: () => void;
}) {
  const [isOpen, setIsOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);
  const { t } = useTranslation();

  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) setIsOpen(false);
    };
    if (isOpen) {
      document.addEventListener('mousedown', handleClickOutside);
    }
    return () => document.removeEventListener('mousedown', handleClickOutside);
  }, [isOpen]);

  // Argentum: Modern's counts arrive after the rows, so it does not sort by them.
  const modern = useModernLayout();
  const options = [
    { key: 'name', label: t('library.folders.sort.name') },
    { key: 'created', label: t('library.folders.sort.created') },
    { key: 'modified', label: t('library.folders.sort.modified') },
    { key: 'imageCount', label: t('library.folders.sort.imageCount') },
  ].filter((option) => !modern || option.key !== 'imageCount');

  return (
    <div className="relative" ref={menuRef}>
      <button
        className={clsx(
          'flex items-center justify-center shrink-0 w-9 h-9 bg-surface rounded-md hover:bg-card-active transition-colors text-text-secondary hover:text-text-primary',
          isOpen && 'bg-card-active',
        )}
        onClick={() => setIsOpen(!isOpen)}
        data-tooltip={t('library.folders.tooltips.moreOptions')}
      >
        <Menu size={16} />
      </button>
      <AnimatePresence>
        {isOpen && (
          <motion.div
            initial={{ opacity: 0, scale: 0.95 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.95 }}
            transition={{ duration: 0.1, ease: 'easeOut' }}
            className="absolute right-0 top-full mt-2 z-50 origin-top-right"
          >
            <div
              className="bg-surface/95 backdrop-blur-md rounded-lg shadow-xl p-2 w-64 border border-border-color/50 flex flex-col"
              role="menu"
            >
              <div className="px-3 py-2 relative flex items-center justify-between">
                <Text
                  as="div"
                  variant={TextVariants.small}
                  weight={TextWeights.semibold}
                  className="uppercase text-text-secondary"
                >
                  {t('library.header.viewOptions.sortBy')}
                </Text>
                <button
                  onClick={(e) => {
                    e.stopPropagation();
                    onChange({
                      ...sort,
                      order:
                        sort.order === SortDirection.Ascending ? SortDirection.Descending : SortDirection.Ascending,
                    });
                  }}
                  data-tooltip={
                    sort.order === SortDirection.Ascending
                      ? t('library.header.viewOptions.sortDescending')
                      : t('library.header.viewOptions.sortAscending')
                  }
                  className="p-1 bg-transparent border-none text-text-secondary hover:text-text-primary transition-colors"
                >
                  {sort.order === SortDirection.Ascending ? <ChevronUp size={16} /> : <ChevronDown size={16} />}
                </button>
              </div>

              {options.map((opt) => {
                const isSelected = sort.key === opt.key;
                return (
                  <button
                    key={opt.key}
                    className="w-full text-left px-3 py-2 text-sm rounded-md flex items-center gap-3 justify-between transition-colors duration-150 text-text-primary hover:bg-bg-primary"
                    onClick={() => {
                      if (sort.key !== opt.key) {
                        onChange({ key: opt.key as any, order: sort.order });
                      }
                      setIsOpen(false);
                    }}
                    role="menuitem"
                  >
                    <div className="flex items-center gap-3 capitalize">
                      <span>{opt.label}</span>
                    </div>
                    {isSelected && <Check size={16} className="text-text-primary" />}
                  </button>
                );
              })}
              <div className="h-px bg-text-secondary/20 my-1 mx-2" />
              {onAddFolder && (
                <button
                  className="w-full text-left px-3 py-2 text-sm rounded-md flex items-center gap-3 justify-between transition-colors duration-150 text-text-primary hover:bg-bg-primary"
                  onClick={() => {
                    onAddFolder();
                    setIsOpen(false);
                  }}
                  role="menuitem"
                >
                  <div className="flex items-center gap-3 capitalize">
                    <FolderPlus size={16} />
                    <span>{t('library.folders.addFolder')}</span>
                  </div>
                </button>
              )}

              <button
                className="w-full text-left px-3 py-2 text-sm rounded-md flex items-center gap-3 justify-between transition-colors duration-150 text-text-primary hover:bg-bg-primary"
                onClick={() => {
                  onRefresh();
                  setIsOpen(false);
                }}
                role="menuitem"
              >
                <div className="flex items-center gap-3 capitalize">
                  <RefreshCw size={16} />
                  <span>{t('contextMenus.folders.refresh')}</span>
                </div>
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

function SectionHeader({ title, isOpen, onToggle }: { title: string; isOpen: boolean; onToggle: () => void }) {
  return (
    <div
      className="flex items-center justify-between w-full px-1 py-1.5 cursor-pointer group rounded-md hover:bg-surface/30 transition-colors"
      onClick={onToggle}
    >
      <Text as="div" variant={TextVariants.small} weight={TextWeights.bold} className="flex items-center min-w-0">
        <div className="p-0.5 rounded-md transition-colors">
          {isOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
        </div>
        <span className="ml-1 uppercase tracking-wider select-none truncate">{title}</span>
      </Text>
    </div>
  );
}

function TreeNode({
  sectionId,
  expandedFolders,
  isExpanded,
  node,
  onContextMenu,
  onFolderSelect,
  onToggle,
  selectedPath,
  pinnedFolders,
  showImageCounts,
  isInstantTransition,
  folderIcons,
  depth = 0,
}: TreeNodeProps) {
  const hasChildren = node.hasSubdirs || (node.children && node.children.length > 0);
  // RapidRAW b407d3482: src/components/panel/right/FolderTree.tsx. A folder with nothing under it
  // never shows as open, even when it is the expanded one.
  const isOpen = isExpanded && hasChildren;
  const isSelected = node.path === selectedPath;
  const isPinned = pinnedFolders.includes(node.path);
  // Argentum: a disk at the top of the Modern window's This computer, and a star for a favourite there.
  // Its photo count, and the keys, come from argentum/modern too.
  const drive = useModernFolders((s) => s.drives.find((d) => d.path === node.path));
  const modern = useModernLayout();
  const modernFavourite = modern && sectionId === 'pinned' && isPinned;
  const modernCount = useFolderCount(
    node.path,
    modern && !drive && rowWantsCount({ unread: node.unread, open: isExpanded, selected: isSelected }),
  );
  const agT = useAgTranslation();

  const { setNodeRef, isOver, active } = useDroppable({
    id: `folder-${sectionId}-${node.path}`,
    data: { type: 'folder', path: node.path },
  });

  const isImageDrag = active?.data?.current?.type === 'library-image';
  const isDropTarget = isOver && isImageDrag;

  const handleFolderIconClick = (e: any) => {
    e.stopPropagation();
    if (hasChildren) {
      onToggle(node.path);
    }
  };

  const handleNameClick = () => {
    onFolderSelect(node.path);
  };

  const handleNameDoubleClick = () => {
    if (hasChildren) {
      onToggle(node.path);
    }
  };

  const containerVariants: any = {
    closed: { height: 0, opacity: 0, transition: { duration: 0.2, ease: 'easeInOut' } },
    open: { height: 'auto', opacity: 1, transition: { duration: 0.25, ease: 'easeInOut' } },
  };

  const itemVariants = {
    hidden: { opacity: 0, x: -15 },
    visible: ({ index, total }: VisibleProps) => ({
      opacity: 1,
      x: 0,
      transition: {
        duration: 0.25,
        delay: total < 8 ? index * 0.05 : 0,
      },
    }),
    exit: { opacity: 0, x: -15, transition: { duration: 0.2 } },
  };

  const currentFolderIconKey = folderIcons[node.path];
  let ResolvedIcon = isOpen ? FolderOpen : Folder;

  if (currentFolderIconKey && FOLDER_ICONS[currentFolderIconKey]) {
    ResolvedIcon = FOLDER_ICONS[currentFolderIconKey];
  }

  if (drive) {
    ResolvedIcon = drive.removable ? Usb : HardDrive;
  } else if (modernFavourite) {
    ResolvedIcon = Star;
  }

  if (isDropTarget) {
    ResolvedIcon = MoveRight;
  }

  const iconKey = isDropTarget
    ? 'drop-target'
    : drive
      ? 'drive'
      : currentFolderIconKey || (isOpen ? 'folder-open' : 'folder-closed');

  return (
    <Text as="div" color={TextColors.primary} weight={TextWeights.medium}>
      <div
        ref={setNodeRef}
        className={clsx('flex items-center gap-2 p-1.5 rounded-md transition-colors cursor-pointer', {
          'bg-surface': isSelected && !isDropTarget,
          'hover:bg-card-active': !isSelected && !isDropTarget,
          'bg-accent/20': isDropTarget,
        })}
        onClick={handleNameClick}
        onContextMenu={(e: any) => onContextMenu(e, node.path, isPinned)}
        {...(modern
          ? treeRow({
              depth,
              opens: !!hasChildren,
              open: isExpanded,
              onlyOnEnter: !!drive || !!node.unread,
              selected: isSelected,
            })
          : {})}
      >
        <div
          className={clsx(
            'relative w-5 h-5 flex items-center justify-center p-0.5 rounded-sm text-text-secondary transition-colors shrink-0',
            {
              'hover:bg-surface-hover': !isSelected && hasChildren && !isDropTarget,
            },
          )}
          onClick={handleFolderIconClick}
          {...FOLD_CONTROL}
        >
          <AnimatePresence mode="wait" initial={false}>
            <motion.div
              key={iconKey}
              initial={{ opacity: 0, scale: 0.5 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.5 }}
              transition={{ duration: 0.15 }}
              className="absolute flex items-center justify-center"
            >
              <ResolvedIcon size={16} />
            </motion.div>
          </AnimatePresence>
        </div>

        <span onDoubleClick={handleNameDoubleClick} className="min-w-0 flex-1 select-none">
          <span className="block truncate">{drive ? driveName(drive) : node.name}</span>
        </span>

        {drive && drive.totalBytes > 0 && (
          <Text
            as="span"
            variant={TextVariants.small}
            color={TextColors.secondary}
            className="ml-auto shrink-0 tabular-nums"
          >
            {agT('modernFree').replace('{size}', formatSize(drive.freeBytes))}
          </Text>
        )}

        {modern && !drive && !!modernCount && (
          <Text
            as="span"
            variant={TextVariants.small}
            color={TextColors.secondary}
            className="ml-auto min-w-8 shrink-0 text-right tabular-nums"
          >
            {modernCount.toLocaleString()}
          </Text>
        )}

        {!modern && !drive && typeof node.imageCount === 'number' && node.imageCount > 0 && (
          <Text
            as="span"
            variant={TextVariants.small}
            color={TextColors.secondary}
            className={clsx(
              'ml-auto min-w-8 shrink-0 text-right tabular-nums transition-opacity ease-in-out duration-300',
              showImageCounts ? 'opacity-100' : 'opacity-0',
            )}
          >
            {node.imageCount}
          </Text>
        )}

        {hasChildren && (
          <Text
            as="div"
            color={TextColors.secondary}
            className="p-0.5 rounded-sm hover:bg-surface/50"
            onClick={handleFolderIconClick}
          >
            {isExpanded ? <ChevronUp size={16} className="shrink-0" /> : <ChevronDown size={16} className="shrink-0" />}
          </Text>
        )}
        {!hasChildren && <div className="w-5 h-5 shrink-0" aria-hidden="true" />}
      </div>

      <AnimatePresence initial={false}>
        {hasChildren && isExpanded && node.children && node.children.length > 0 && (
          <motion.div
            animate="open"
            className="pl-1 border-l-[1.5px] border-border-color/50 ml-3.75 overflow-hidden"
            exit="closed"
            initial={isInstantTransition ? 'open' : 'closed'}
            key="children-container"
            variants={containerVariants}
          >
            <div className="py-1">
              <AnimatePresence>
                {node?.children?.map((childNode: any, index: number) => (
                  <motion.div
                    animate="visible"
                    custom={{ index, total: node.children.length }}
                    exit="exit"
                    initial={isInstantTransition ? 'visible' : 'hidden'}
                    key={`${sectionId}-${childNode.path}`}
                    layout={isInstantTransition ? false : 'position'}
                    variants={itemVariants}
                  >
                    <TreeNode
                      sectionId={sectionId}
                      expandedFolders={expandedFolders}
                      isExpanded={expandedFolders.has(childNode.path)}
                      node={childNode}
                      onContextMenu={onContextMenu}
                      onFolderSelect={onFolderSelect}
                      onToggle={onToggle}
                      selectedPath={selectedPath}
                      pinnedFolders={pinnedFolders}
                      showImageCounts={showImageCounts}
                      isInstantTransition={isInstantTransition}
                      folderIcons={folderIcons}
                      depth={depth + 1}
                    />
                  </motion.div>
                ))}
              </AnimatePresence>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </Text>
  );
}

export default function FolderTree({
  isResizing,
  onContextMenu,
  onFolderSelect,
  onToggleFolder,
  onOpenFolder,
  onNavBack,
  onNavForward,
  style,
  isInstantTransition,
}: FolderTreeProps) {
  const { t } = useTranslation();
  // Argentum: the Modern window names the groups its own way, lists Recent and
  // every disk, and has no Add folder or header of its own.
  const modern = useModernLayout();
  const agT = useAgTranslation();
  const hasRecent = useModernFolders((s) => s.recent.length > 0);
  const [modernSearch, setModernSearch] = useState(false);
  const treeKeys = useTreeKeys(modern);
  const { appSettings, handleSettingsChange } = useSettingsStore(
    useShallow((state) => ({
      appSettings: state.appSettings,
      handleSettingsChange: state.handleSettingsChange,
    })),
  );

  const {
    folderTrees,
    pinnedFolderTrees,
    currentFolderPath: selectedPath,
    expandedFolders,
    isTreeLoading: isLoading,
    navHistory,
    navIndex,
  } = useLibraryStore(
    useShallow((state) => ({
      folderTrees: state.folderTrees,
      pinnedFolderTrees: state.pinnedFolderTrees,
      currentFolderPath: state.currentFolderPath,
      expandedFolders: state.expandedFolders,
      isTreeLoading: state.isTreeLoading,
      navHistory: state.navHistory,
      navIndex: state.navIndex,
    })),
  );

  const [searchQuery, setSearchQuery] = useState('');
  const [isHovering, setIsHovering] = useState(false);
  const pinnedFolders = appSettings?.pinnedFolders || [];
  const openSections = appSettings?.openTreeSections ?? ['current'];
  const showImageCounts = appSettings?.enableFolderImageCounts ?? false;
  const folderIcons = appSettings?.folderIcons || {};
  const folderTreeSort: FolderTreeSort = appSettings?.folderTreeSort || { key: 'name', order: SortDirection.Ascending };

  const { refreshAllFolderTrees } = useLibraryActions();

  const toggleSection = (section: string) => {
    if (appSettings) {
      const isOpen = openSections.includes(section);
      const newSections = isOpen ? openSections.filter((s) => s !== section) : [...openSections, section];

      handleSettingsChange({ ...appSettings, openTreeSections: newSections });
    }
  };

  const handleEmptyAreaContextMenu = (e: any) => {
    if (e.target === e.currentTarget) {
      onContextMenu(e, null, false);
    }
  };

  const trimmedQuery = searchQuery.trim();
  const isSearching = trimmedQuery.length > 1;

  useEffect(() => {
    if (isSearching) readFoldedDisks();
  }, [isSearching]);

  const filteredTrees = useMemo(() => {
    let base = folderTrees;
    if (isSearching) {
      base = base.map((tree: any) => filterTree(tree, trimmedQuery)).filter((t: any) => t !== null);
    }
    return sortFolderTree(base, folderTreeSort);
  }, [folderTrees, trimmedQuery, isSearching, folderTreeSort]);

  const filteredPinnedTrees = useMemo(() => {
    let base = pinnedFolderTrees;
    if (isSearching) {
      base = base.map((pinnedTree) => filterTree(pinnedTree, trimmedQuery)).filter((t): t is FolderTree => t !== null);
    }
    return sortFolderTree(base, folderTreeSort);
  }, [pinnedFolderTrees, trimmedQuery, isSearching, folderTreeSort]);

  const searchAutoExpandedFolders = useMemo(() => {
    if (!isSearching) return new Set<string>();
    const newExpanded = new Set<string>();
    filteredTrees.forEach((t: any) => getAutoExpandedPaths(t, newExpanded));
    filteredPinnedTrees.forEach((pinned) => getAutoExpandedPaths(pinned, newExpanded));
    return newExpanded;
  }, [isSearching, filteredTrees, filteredPinnedTrees]);

  const effectiveExpandedFolders = useMemo(() => {
    return new Set([...expandedFolders, ...searchAutoExpandedFolders]);
  }, [expandedFolders, searchAutoExpandedFolders]);

  useEffect(() => {
    if (isSearching && appSettings) {
      const hasPinnedResults = filteredPinnedTrees && filteredPinnedTrees.length > 0;
      const hasBaseResults = filteredTrees && filteredTrees.length > 0;

      const newSections = [...openSections];
      let changed = false;

      if (hasPinnedResults && !newSections.includes('pinned')) {
        newSections.push('pinned');
        changed = true;
      }
      if (hasBaseResults && !newSections.includes('current')) {
        newSections.push('current');
        changed = true;
      }

      if (changed) {
        handleSettingsChange({ ...appSettings, openTreeSections: newSections });
      }
    }
  }, [isSearching, filteredTrees, filteredPinnedTrees, openSections, handleSettingsChange, appSettings]);

  const isPinnedOpen = openSections.includes('pinned');
  const isCurrentOpen = openSections.includes('current');

  const hasVisiblePinnedTrees = filteredPinnedTrees && filteredPinnedTrees.length > 0;

  return (
    <div
      className={clsx(
        'relative bg-bg-secondary shrink-0 flex flex-col h-full',
        modern ? 'agm-tree' : 'rounded-lg',
        !isResizing && !modern && 'transition-[width] duration-300 ease-in-out',
      )}
      style={style}
      onMouseEnter={() => setIsHovering(true)}
      onMouseLeave={() => setIsHovering(false)}
    >
      {modern && (
        <div className="agm-sec-head">
          <span>{agT('modernFolders')}</span>
          <span className="agm-sec-tools">
            <button
              className="agm-btn"
              onClick={() => setModernSearch((v) => !v)}
              data-tooltip={t('library.folders.searchPlaceholder')}
            >
              <Search size={13} />
            </button>
            <FolderOptionsMenu
              sort={folderTreeSort}
              onChange={(newSort) => {
                if (appSettings) handleSettingsChange({ ...appSettings, folderTreeSort: newSort });
              }}
              onRefresh={refreshModernTrees}
            />
          </span>
        </div>
      )}
      <div
        className={clsx('p-3 flex justify-between items-center shrink-0 border-b border-surface', modern && 'hidden')}
      >
        <Text variant={TextVariants.title}>{t('library.folders.sourcesTitle')}</Text>
        <div className="flex items-center gap-1">
          <button
            className="p-1.5 rounded-full hover:bg-surface transition-colors disabled:opacity-50 disabled:cursor-not-allowed text-text-secondary hover:text-text-primary"
            disabled={navIndex <= 0}
            onClick={onNavBack}
            data-tooltip={t('library.folders.tooltips.navBack')}
          >
            <ArrowLeft size={16} />
          </button>
          <button
            className="p-1.5 rounded-full hover:bg-surface transition-colors disabled:opacity-50 disabled:cursor-not-allowed text-text-secondary hover:text-text-primary"
            disabled={navIndex >= navHistory.length - 1}
            onClick={onNavForward}
            data-tooltip={t('library.folders.tooltips.navForward')}
          >
            <ArrowRight size={16} />
          </button>
        </div>
      </div>
      <div className={clsx('flex flex-col flex-1 min-h-0', modern ? 'px-1' : 'p-2')}>
        <div className={clsx('pt-1 pb-2 flex items-center gap-1', modern && !modernSearch && 'hidden')}>
          <div className="relative flex-1 min-w-0">
            <Search size={16} className="absolute left-3 top-1/2 -translate-y-1/2 text-text-secondary" />
            <input
              type="text"
              placeholder={t('library.folders.searchPlaceholder')}
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              className="w-full h-9 bg-surface border border-transparent rounded-md pl-9 pr-8 py-2 text-sm focus:outline-hidden truncate"
            />
            {searchQuery && (
              <button
                onClick={() => setSearchQuery('')}
                className="absolute right-2 top-1/2 -translate-y-1/2 p-1 rounded-full hover:bg-card-active"
                data-tooltip={t('library.folders.tooltips.clearSearch')}
              >
                <X size={16} className="text-text-secondary" />
              </button>
            )}
          </div>

          {!modern && (
            <FolderOptionsMenu
              sort={folderTreeSort}
              onChange={(newSort) => {
                if (appSettings) handleSettingsChange({ ...appSettings, folderTreeSort: newSort });
              }}
              onAddFolder={onOpenFolder}
              onRefresh={refreshAllFolderTrees}
            />
          )}
        </div>

        <LayoutGroup id="folder-tree">
          <div className="flex-1 overflow-y-auto" onContextMenu={handleEmptyAreaContextMenu} {...treeKeys}>
            {modern && !hasVisiblePinnedTrees && !isSearching && (
              <>
                <SectionHeader title={agT('modernFavourites')} isOpen onToggle={() => {}} />
                <div className="agm-hint">{agT('mwFavouritesHint')}</div>
              </>
            )}
            {hasVisiblePinnedTrees && (
              <>
                <div>
                  <SectionHeader
                    title={modern ? agT('modernFavourites') : t('library.folders.sections.pinned')}
                    isOpen={isPinnedOpen}
                    onToggle={() => toggleSection('pinned')}
                  />
                </div>
                <AnimatePresence initial={false}>
                  {isPinnedOpen && (
                    <motion.div
                      initial={{ height: 0, opacity: 0 }}
                      animate={{ height: 'auto', opacity: 1 }}
                      exit={{ height: 0, opacity: 0 }}
                      transition={{ duration: 0.2, ease: 'easeInOut' }}
                      className="overflow-hidden"
                    >
                      <div className="pt-1 pb-2">
                        <AnimatePresence>
                          {filteredPinnedTrees.map((pinnedTree, index) => (
                            <motion.div
                              key={`pinned-${pinnedTree.path}`}
                              animate="visible"
                              custom={{ index, total: filteredPinnedTrees.length }}
                              exit="exit"
                              initial={isInstantTransition ? 'visible' : 'hidden'}
                              layout={isInstantTransition ? false : 'position'}
                              variants={{
                                hidden: { opacity: 0, x: -15 },
                                visible: ({ index, total }: VisibleProps) => ({
                                  opacity: 1,
                                  x: 0,
                                  transition: { duration: 0.25, delay: total < 8 ? index * 0.05 : 0 },
                                }),
                                exit: { opacity: 0, x: -15, transition: { duration: 0.2 } },
                              }}
                            >
                              <TreeNode
                                sectionId="pinned"
                                expandedFolders={effectiveExpandedFolders}
                                isExpanded={effectiveExpandedFolders.has(pinnedTree.path)}
                                node={pinnedTree}
                                onContextMenu={onContextMenu}
                                onFolderSelect={onFolderSelect}
                                onToggle={onToggleFolder}
                                selectedPath={selectedPath}
                                pinnedFolders={pinnedFolders}
                                showImageCounts={showImageCounts && isHovering}
                                isInstantTransition={isInstantTransition}
                                folderIcons={folderIcons}
                              />
                            </motion.div>
                          ))}
                        </AnimatePresence>
                      </div>
                    </motion.div>
                  )}
                </AnimatePresence>
              </>
            )}

            {modern && hasRecent && !isSearching && (
              <>
                <div>
                  <SectionHeader
                    title={agT('modernRecent')}
                    isOpen={!openSections.includes(RECENT_FOLDED)}
                    onToggle={() => toggleSection(RECENT_FOLDED)}
                  />
                </div>
                {!openSections.includes(RECENT_FOLDED) && (
                  <RecentFolders onFolderSelect={onFolderSelect} selectedPath={selectedPath} />
                )}
              </>
            )}

            {filteredTrees && filteredTrees.length > 0 && (
              <>
                <div>
                  <SectionHeader
                    title={modern ? agT('modernThisComputer') : t('library.folders.sections.folders')}
                    isOpen={isCurrentOpen}
                    onToggle={() => toggleSection('current')}
                  />
                </div>
                <AnimatePresence initial={false}>
                  {isCurrentOpen && (
                    <motion.div
                      initial={{ height: 0, opacity: 0 }}
                      animate={{ height: 'auto', opacity: 1 }}
                      exit={{ height: 0, opacity: 0 }}
                      transition={{ duration: 0.2, ease: 'easeInOut' }}
                      className="overflow-hidden"
                    >
                      <div className="pt-1">
                        <AnimatePresence>
                          {filteredTrees.map((tree: any, index: number) => (
                            <motion.div
                              key={`current-${tree.path}`}
                              animate="visible"
                              custom={{ index, total: filteredTrees.length }}
                              exit="exit"
                              initial={isInstantTransition ? 'visible' : 'hidden'}
                              layout={isInstantTransition ? false : 'position'}
                              variants={{
                                hidden: { opacity: 0, x: -15 },
                                visible: ({ index, total }: VisibleProps) => ({
                                  opacity: 1,
                                  x: 0,
                                  transition: { duration: 0.25, delay: total < 8 ? index * 0.05 : 0 },
                                }),
                                exit: { opacity: 0, x: -15, transition: { duration: 0.2 } },
                              }}
                            >
                              <TreeNode
                                sectionId="current"
                                expandedFolders={effectiveExpandedFolders}
                                isExpanded={effectiveExpandedFolders.has(tree.path)}
                                node={tree}
                                onContextMenu={onContextMenu}
                                onFolderSelect={onFolderSelect}
                                onToggle={onToggleFolder}
                                selectedPath={selectedPath}
                                pinnedFolders={pinnedFolders}
                                showImageCounts={showImageCounts && isHovering}
                                isInstantTransition={isInstantTransition}
                                folderIcons={folderIcons}
                              />
                            </motion.div>
                          ))}
                        </AnimatePresence>

                        <AnimatePresence initial={false}>
                          {!modern && isHovering && !isSearching && (
                            <motion.div
                              layout="position"
                              initial={{ opacity: 0, height: 0, overflow: 'hidden' }}
                              animate={{ opacity: 1, height: 'auto', overflow: 'hidden' }}
                              exit={{ opacity: 0, height: 0, overflow: 'hidden' }}
                              transition={{ duration: 0.2 }}
                            >
                              <Text
                                as="div"
                                weight={TextWeights.medium}
                                className="flex items-center gap-2 p-2 mt-1 rounded-md transition-colors transition-opacity opacity-70 hover:opacity-100 hover:bg-card-active cursor-pointer hover:text-text-primary"
                                onClick={(e: React.MouseEvent) => {
                                  e.stopPropagation();
                                  onOpenFolder();
                                }}
                              >
                                <div className="relative w-4 h-4 ml-1 shrink-0 flex items-center justify-center">
                                  <Plus size={16} />
                                </div>
                                <span className="select-none">{t('library.folders.addFolder')}</span>
                              </Text>
                            </motion.div>
                          )}
                        </AnimatePresence>
                      </div>
                    </motion.div>
                  )}
                </AnimatePresence>
              </>
            )}

            {!filteredTrees?.length && !hasVisiblePinnedTrees && isSearching && (
              <Text className="p-2 text-center">{t('library.folders.noFoldersFound')}</Text>
            )}

            {folderTrees.length === 0 && pinnedFolderTrees.length === 0 && !isSearching && (
              <div className="pt-1">
                {isLoading ? (
                  <Text className="animate-pulse p-2">{t('library.folders.loading')}</Text>
                ) : (
                  <Text className="p-2">{t('library.folders.openFolderInstruction')}</Text>
                )}
              </div>
            )}
          </div>
        </LayoutGroup>
      </div>
    </div>
  );
}
