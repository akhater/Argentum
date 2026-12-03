import React, { useState, useEffect, useRef, useCallback, useMemo } from 'react';
import { List, useListCallbackRef } from 'react-window';
import debounce from 'lodash.debounce';
import { Row } from './LibraryItems';
import { useLibraryStore } from '../../../store/useLibraryStore';
import { LibraryViewMode, ThumbnailAspectRatio, ImageFile } from '../../ui/AppProperties';
import { useProcessStore } from '../../../store/useProcessStore';
import { gridRowsOf } from '../../../argentum/modern/gridRows';
import { physicalPathOf } from '../../../argentum/paths';

const groupImagesByFolder = (images: any[], baseFolderPath: string | null) => {
  const groups: Record<string, any[]> = {};

  images.forEach((img) => {
    const physicalPath = physicalPathOf(img.path);
    const separator = physicalPath.includes('/') ? '/' : '\\';
    const lastSep = physicalPath.lastIndexOf(separator);
    const dir = lastSep > -1 ? physicalPath.substring(0, lastSep) : physicalPath;

    if (!groups[dir]) {
      groups[dir] = [];
    }
    groups[dir].push(img);
  });

  const sortedKeys = Object.keys(groups).sort((a, b) => {
    if (a === baseFolderPath) return -1;
    if (b === baseFolderPath) return 1;
    return a.localeCompare(b);
  });

  return sortedKeys.map((dir) => ({
    path: dir,
    images: groups[dir],
  }));
};

export function buildJustifiedRows(
  images: any[],
  ratioMap: Record<string, number>,
  containerWidth: number,
  targetHeight: number,
  gap: number,
) {
  const rows: any[] = [];
  let currentRow: { image: any; ratio: number }[] = [];
  let currentWidth = 0;

  for (const img of images) {
    const ratio = ratioMap[img.path] || 1.5;
    currentRow.push({ image: img, ratio });
    currentWidth += ratio * targetHeight;

    const totalGaps = (currentRow.length - 1) * gap;

    if (currentWidth + totalGaps >= containerWidth) {
      const availableForImages = containerWidth - totalGaps;
      const totalRatio = currentRow.reduce((sum, item) => sum + item.ratio, 0);
      const computedHeight = Math.floor(availableForImages / totalRatio);

      let usedWidth = 0;
      const justifiedWidths = currentRow.map((item, index) => {
        if (index === currentRow.length - 1) {
          return availableForImages - usedWidth;
        }
        const w = Math.floor(item.ratio * computedHeight);
        usedWidth += w;
        return w;
      });

      rows.push({
        type: 'images',
        rowHeight: computedHeight,
        images: currentRow.map((item) => item.image),
        justifiedWidths,
      });

      currentRow = [];
      currentWidth = 0;
    }
  }

  if (currentRow.length > 0) {
    rows.push({
      type: 'images',
      rowHeight: targetHeight,
      images: currentRow.map((item) => item.image),
      justifiedWidths: currentRow.map((item) => Math.floor(item.ratio * targetHeight)),
    });
  }

  return rows;
}

export default function LibraryGrid(props: any) {
  const {
    imageList,
    libraryViewMode,
    thumbnailSize,
    currentFolderPath,
    activePath,
    multiSelectedPaths,
    onContextMenu,
    onImageClick,
    onImageDoubleClick,
    thumbnailAspectRatio,
    imageRatings,
    onRequestThumbnails,
    thumbnailSizeOptions,
    onThumbnailSizeChange,
    groupBadgeInfo,
  } = props;
  const setLibrary = useLibraryStore((state) => state.setLibrary);

  const [gridSize, setGridSize] = useState({ height: 0, width: 0 });
  const [listHandle, setListHandle] = useListCallbackRef();
  const [collapsedRecursiveFolders, setCollapsedRecursiveFolders] = useState<Set<string>>(new Set());
  const libraryContainerRef = useRef<HTMLDivElement>(null);
  const gridObserverRef = useRef<ResizeObserver | null>(null);
  const loadedThumbnailsRef = useRef(new Set<string>());
  const requestQueueRef = useRef<Set<string>>(new Set());
  const requestTimeoutRef = useRef<any>(null);

  const isClickSelectionRef = useRef(false);
  const clickTimerRef = useRef<any>(null);

  const handleImageDoubleClick = useCallback(
    (path: string) => {
      isClickSelectionRef.current = true;
      if (clickTimerRef.current) clearTimeout(clickTimerRef.current);
      clickTimerRef.current = setTimeout(() => {
        isClickSelectionRef.current = false;
      }, 300);
      onImageDoubleClick?.(path);
    },
    [onImageDoubleClick],
  );

  useEffect(() => {
    return () => {
      if (clickTimerRef.current) clearTimeout(clickTimerRef.current);
    };
  }, []);

  const ratioMapRef = useRef<Record<string, number>>({});
  const [ratioMapVersion, setRatioMapVersion] = useState(0);
  const ratioTimeoutRef = useRef<any>(null);

  const handleAspectRatioLoaded = useCallback(
    (path: string, ratio: number) => {
      if (Math.abs((ratioMapRef.current[path] || 0) - ratio) > 0.01) {
        ratioMapRef.current[path] = ratio;

        if (!ratioTimeoutRef.current) {
          ratioTimeoutRef.current = setTimeout(() => {
            if (listHandle && typeof (listHandle as any).resetAfterIndex === 'function') {
              (listHandle as any).resetAfterIndex(0);
            }
            setRatioMapVersion((v) => v + 1);
            ratioTimeoutRef.current = null;
          }, 150);
        }
      }
    },
    [listHandle],
  );

  useEffect(() => {
    return () => {
      if (ratioTimeoutRef.current) clearTimeout(ratioTimeoutRef.current);
    };
  }, []);

  useEffect(() => {
    const el = libraryContainerRef.current;
    if (gridObserverRef.current) {
      gridObserverRef.current.disconnect();
      gridObserverRef.current = null;
    }
    if (el) {
      const ro = new ResizeObserver((entries) => {
        const entry = entries[0];
        if (entry) {
          const height = Math.round(entry.contentRect.height);
          const width = Math.round(entry.contentRect.width);

          setGridSize((prev) => (prev.height === height && prev.width === width ? prev : { height, width }));
        }
      });
      ro.observe(el);
      gridObserverRef.current = ro;
    }
    return () => gridObserverRef.current?.disconnect();
  }, [libraryContainerRef]);

  useEffect(() => {
    const handleWheel = (event: any) => {
      const container = libraryContainerRef.current;
      if (!container || !container.contains(event.target)) {
        return;
      }

      if (event.ctrlKey || event.metaKey) {
        event.preventDefault();
        const currentIndex = thumbnailSizeOptions.findIndex((o: any) => o.id === thumbnailSize);
        if (currentIndex === -1) {
          return;
        }

        const nextIndex =
          event.deltaY < 0
            ? Math.min(currentIndex + 1, thumbnailSizeOptions.length - 1)
            : Math.max(currentIndex - 1, 0);
        if (nextIndex !== currentIndex) {
          onThumbnailSizeChange(thumbnailSizeOptions[nextIndex].id);
        }
      }
    };

    window.addEventListener('wheel', handleWheel, { passive: false });
    return () => {
      window.removeEventListener('wheel', handleWheel);
    };
  }, [thumbnailSize, onThumbnailSizeChange, thumbnailSizeOptions]);

  const handleScroll = useMemo(
    () =>
      debounce((top: number) => {
        setLibrary({ libraryScrollTop: top });
      }, 200),
    [setLibrary],
  );

  useEffect(() => () => handleScroll.cancel(), [handleScroll]);

  const queueThumbnailRequest = useCallback(
    (path: string) => {
      if (!onRequestThumbnails) return;
      if (useProcessStore.getState().thumbnails[path]) return;
      requestQueueRef.current.add(path);
      if (!requestTimeoutRef.current) {
        requestTimeoutRef.current = setTimeout(() => {
          const paths = Array.from(requestQueueRef.current);
          if (paths.length > 0) {
            onRequestThumbnails(paths);
            requestQueueRef.current.clear();
          }
          requestTimeoutRef.current = null;
        }, 50);
      }
    },
    [onRequestThumbnails],
  );

  const handleToggleRecursiveFolder = useCallback((path: string) => {
    setCollapsedRecursiveFolders((prev) => {
      const next = new Set(prev);
      next.has(path) ? next.delete(path) : next.add(path);
      return next;
    });
  }, []);

  const handleImageLoad = useCallback((path: string) => {
    loadedThumbnailsRef.current.add(path);
  }, []);

  const gridData = useMemo(() => {
    if (gridSize.width === 0 || imageList.length === 0) return null;

    const OUTER_PADDING = 12;
    const ITEM_GAP = 12;
    const minThumbWidth = thumbnailSizeOptions.find((o: any) => o.id === thumbnailSize)?.size || 240;

    const availableWidth = gridSize.width - OUTER_PADDING * 2;
    const columnCount = Math.max(1, Math.floor((availableWidth + ITEM_GAP) / (minThumbWidth + ITEM_GAP)));
    const itemWidth = (availableWidth - ITEM_GAP * (columnCount - 1)) / columnCount;
    const rowHeight = itemWidth + ITEM_GAP;
    const headerHeight = 40;

    const rows: any[] = [];
    const isJustified = thumbnailAspectRatio === ThumbnailAspectRatio.Justified;

    if (libraryViewMode === LibraryViewMode.Recursive) {
      const groups = groupImagesByFolder(imageList, currentFolderPath);
      groups.forEach((group) => {
        if (group.images.length === 0) return;

        const isExpanded = !collapsedRecursiveFolders.has(group.path);
        rows.push({ type: 'header', path: group.path, count: group.images.length, isExpanded });

        if (isExpanded) {
          if (isJustified) {
            rows.push(
              ...buildJustifiedRows(group.images, ratioMapRef.current, availableWidth, minThumbWidth, ITEM_GAP),
            );
          } else {
            for (let i = 0; i < group.images.length; i += columnCount) {
              rows.push({
                type: 'images',
                images: group.images.slice(i, i + columnCount),
                startIndex: i,
              });
            }
          }
        }
      });
    } else {
      if (isJustified) {
        rows.push(...buildJustifiedRows(imageList, ratioMapRef.current, availableWidth, minThumbWidth, ITEM_GAP));
      } else {
        for (let i = 0; i < imageList.length; i += columnCount) {
          rows.push({
            type: 'images',
            images: imageList.slice(i, i + columnCount),
            startIndex: i,
          });
        }
      }
    }

    rows.push({ type: 'footer' });

    return {
      rows,
      itemWidth,
      rowHeight,
      OUTER_PADDING,
      ITEM_GAP,
      columnCount,
      headerHeight,
    };
  }, [
    gridSize.width,
    imageList,
    libraryViewMode,
    collapsedRecursiveFolders,
    thumbnailSize,
    currentFolderPath,
    thumbnailSizeOptions,
    thumbnailAspectRatio,
    ratioMapVersion,
  ]);

  const visibleImagePaths = useMemo(
    () =>
      gridData
        ? gridData.rows.flatMap((row) =>
            row.type === 'images' ? row.images.map((image: ImageFile) => image.path) : [],
          )
        : [],
    [gridData],
  );

  // RapidRAW ecf7730f: src/components/panel/library/LibraryGrid.tsx. The rows as laid out, for Up and Down.
  useEffect(() => {
    setLibrary({
      libraryGridRows: gridData ? gridRowsOf(gridData.rows, gridData.itemWidth, gridData.ITEM_GAP) : [],
    });
  }, [gridData, setLibrary]);

  useEffect(() => () => setLibrary({ libraryGridRows: [] }), [setLibrary]);

  const handleImageClick = useCallback(
    (path: string, e: any) => {
      isClickSelectionRef.current = true;
      if (clickTimerRef.current) clearTimeout(clickTimerRef.current);
      clickTimerRef.current = setTimeout(() => {
        isClickSelectionRef.current = false;
      }, 300);
      onImageClick?.(path, e, visibleImagePaths);
    },
    [onImageClick, visibleImagePaths],
  );

  useEffect(() => {
    if (!listHandle?.element || !gridData) return;

    const savedTop = useLibraryStore.getState().libraryScrollTop;
    const element = listHandle.element as HTMLElement;

    if (savedTop > 0) {
      element.scrollTop = savedTop;
    }
  }, [listHandle, currentFolderPath]);

  const getItemSize = useCallback(
    (index: number) => {
      if (!gridData) return 0;
      const row = gridData.rows[index];
      if (!row) return 0;
      if (row.type === 'footer') return gridData.OUTER_PADDING;
      if (row.type === 'header') return gridData.headerHeight;
      return (row.rowHeight || gridData.itemWidth) + gridData.ITEM_GAP;
    },
    [gridData],
  );

  const prevActivePath = useRef<string | null>(null);
  const prevListElement = useRef<HTMLElement | null>(null);

  useEffect(() => {
    const isClick = isClickSelectionRef.current;
    isClickSelectionRef.current = false;

    if (!listHandle?.element || !gridData || multiSelectedPaths.length > 1) {
      prevActivePath.current = activePath;
      if (listHandle?.element) prevListElement.current = listHandle.element as HTMLElement;
      return;
    }

    const element = listHandle.element as HTMLElement;
    const isPathSame = activePath === prevActivePath.current;
    const isElementSame = element === prevListElement.current;

    if (isPathSame && isElementSame) return;

    prevActivePath.current = activePath;
    prevListElement.current = element;

    if (isClick && isElementSame) {
      return;
    }

    let targetTop = 0;
    let targetRowHeight = gridData.rowHeight;
    let found = false;

    for (let i = 0; i < gridData.rows.length; i++) {
      const row = gridData.rows[i];
      const currentRowHeight = getItemSize(i);

      if (row.type === 'images' && row.images) {
        const hasImage = row.images.some((img: ImageFile) => img.path === activePath);
        if (hasImage) {
          targetRowHeight = currentRowHeight;
          found = true;
          break;
        }
      }

      targetTop += currentRowHeight;
    }

    if (found) {
      const clientHeight = element.clientHeight;
      const scrollTop = element.scrollTop;
      const itemBottom = targetTop + targetRowHeight;
      const SCROLL_OFFSET = 120;

      if (!isElementSame) {
        element.scrollTo({
          top: Math.max(0, targetTop - clientHeight / 2 + targetRowHeight / 2),
          behavior: 'instant',
        });
      } else if (itemBottom > scrollTop + clientHeight) {
        element.scrollTo({
          top: Math.min(targetTop, itemBottom - clientHeight + SCROLL_OFFSET),
          behavior: 'smooth',
        });
      } else if (targetTop < scrollTop) {
        element.scrollTo({
          top: Math.max(0, targetTop - SCROLL_OFFSET),
          behavior: 'smooth',
        });
      }
    }
  }, [activePath, gridData, getItemSize, multiSelectedPaths.length, listHandle]);

  const memoizedRowProps = useMemo(() => {
    if (!gridData) return {};

    return {
      rows: gridData.rows,
      activePath,
      multiSelectedSet: new Set(multiSelectedPaths),
      onContextMenu,
      onImageClick: handleImageClick,
      onImageDoubleClick: handleImageDoubleClick,
      thumbnailAspectRatio,
      onImageLoad: handleImageLoad,
      imageRatings,
      baseFolderPath: currentFolderPath,
      itemWidth: gridData.itemWidth,
      itemHeight: gridData.itemWidth,
      outerPadding: gridData.OUTER_PADDING,
      gap: gridData.ITEM_GAP,
      queueThumbnailRequest,
      onToggleRecursiveFolder: handleToggleRecursiveFolder,
      groupBadgeInfo,
      onAspectRatioLoaded: handleAspectRatioLoaded,
      selectionModeActive: props.selectionModeActive,
    };
  }, [
    gridData,
    activePath,
    multiSelectedPaths,
    onContextMenu,
    handleImageClick,
    handleImageDoubleClick,
    props.selectionModeActive,
    thumbnailAspectRatio,
    handleImageLoad,
    imageRatings,
    currentFolderPath,
    queueThumbnailRequest,
    handleToggleRecursiveFolder,
    groupBadgeInfo,
    handleAspectRatioLoaded,
  ]);

  if (!gridData) {
    return (
      <div
        ref={libraryContainerRef}
        className="flex-1 w-full min-h-0 overflow-hidden"
        onClick={props.selectionModeActive ? undefined : props.onClearSelection}
        onContextMenu={props.onEmptyAreaContextMenu}
      />
    );
  }

  return (
    <div
      ref={libraryContainerRef}
      className="flex-1 w-full min-h-0 overflow-hidden"
      onClick={props.selectionModeActive ? undefined : props.onClearSelection}
      onContextMenu={props.onEmptyAreaContextMenu}
    >
      <div className="flex flex-col w-full h-full min-h-0">
        <div style={{ height: gridSize.height, width: gridSize.width }}>
          <List
            listRef={setListHandle}
            rowCount={gridData.rows.length}
            rowHeight={getItemSize}
            onScroll={(e: React.UIEvent<HTMLElement>) => handleScroll(e.currentTarget.scrollTop)}
            className="custom-scrollbar"
            rowComponent={Row}
            rowProps={memoizedRowProps}
          />
        </div>
      </div>
    </div>
  );
}
