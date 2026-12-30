import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Check, FileText, Loader2, Maximize2 } from "lucide-react";
import { toAssetUrl } from "../lib/tauri";
import { useI18n } from "../i18n";
import type { ImageSummary } from "../types/models";

interface ImageGridProps {
  images: ImageSummary[];
  hasFolders: boolean;
  hasActiveSearch: boolean;
  activeImageId: number | null;
  selectedIds: Set<number>;
  thumbSize: number;
  blurNsfw: boolean;
  mediaVersion: number;
  isScanning?: boolean;
  isCanvasOpen?: boolean;
  onSelectImage: (img: ImageSummary, multiToggle: boolean) => void;
  onOpenCanvas: (img: ImageSummary) => void;
  onContextMenuImage: (clientX: number, clientY: number, img: ImageSummary) => void;
  onDeselectAll?: () => void;
  onAddFolder: () => void;
  onClearSearch: () => void;
}

const GAP = 12;
const FOOTER_HEIGHT = 30;
const OVERSCAN_PX = 720;

interface PositionedCard {
  img: ImageSummary;
  left: number;
  top: number;
  width: number;
  height: number;
  imgHeight: number;
}

export const ImageGrid: React.FC<ImageGridProps> = ({
  images,
  hasFolders,
  hasActiveSearch,
  activeImageId,
  selectedIds,
  thumbSize,
  blurNsfw,
  mediaVersion,
  isScanning = false,
  isCanvasOpen = false,
  onSelectImage,
  onOpenCanvas,
  onContextMenuImage,
  onDeselectAll,
  onAddFolder,
  onClearSearch,
}) => {
  const { t } = useI18n();
  const containerRef = useRef<HTMLDivElement>(null);
  const rafRef = useRef<number | null>(null);
  const wasCanvasOpenRef = useRef<boolean>(isCanvasOpen);
  const [innerWidth, setInnerWidth] = useState<number>(960);
  const [viewportHeight, setViewportHeight] = useState<number>(800);
  const [scrollTop, setScrollTop] = useState<number>(0);

  const hasImages = images.length > 0;

  useEffect(() => {
    if (!hasImages) {
      setScrollTop(0);
      return;
    }
    const el = containerRef.current;
    if (!el) return;
    const updateSize = () => {
      // p-3.5 = 14px horizontal padding on each side (28px total)
      setInnerWidth(Math.max(200, el.clientWidth - 28));
      setViewportHeight(Math.max(300, el.clientHeight));
    };
    updateSize();
    setScrollTop(el.scrollTop);
    const ro = new ResizeObserver(updateSize);
    ro.observe(el);
    return () => ro.disconnect();
  }, [hasImages]);

  const handleScroll = useCallback((e: React.UIEvent<HTMLDivElement>) => {
    const nextTop = e.currentTarget.scrollTop;
    if (rafRef.current !== null) {
      cancelAnimationFrame(rafRef.current);
    }
    rafRef.current = requestAnimationFrame(() => {
      setScrollTop(nextTop);
      rafRef.current = null;
    });
  }, []);

  useEffect(() => {
    return () => {
      if (rafRef.current !== null) cancelAnimationFrame(rafRef.current);
    };
  }, []);

  const layout = useMemo(() => {
    const cols = Math.max(
      1,
      Math.floor((innerWidth + GAP) / (thumbSize + GAP))
    );
    const colW = (innerWidth - GAP * (cols - 1)) / cols;
    const colHeights = new Float64Array(cols);
    const items: PositionedCard[] = new Array(images.length);

    for (let idx = 0; idx < images.length; idx++) {
      const img = images[idx];
      let shortest = 0;
      for (let c = 1; c < cols; c++) {
        if (colHeights[c] < colHeights[shortest]) {
          shortest = c;
        }
      }
      const rawRatio =
        img.width > 0 && img.height > 0 ? img.height / img.width : 1;
      const ratio = Math.min(4, Math.max(0.25, rawRatio));
      const imgHeight = Math.round(colW * ratio);
      const cardHeight = imgHeight + FOOTER_HEIGHT;
      const left = Math.round(shortest * (colW + GAP));
      const top = Math.round(colHeights[shortest]);

      items[idx] = {
        img,
        left,
        top,
        width: Math.round(colW),
        height: cardHeight,
        imgHeight,
      };
      colHeights[shortest] = top + cardHeight + GAP;
    }

    let maxH = 0;
    for (let c = 0; c < cols; c++) {
      if (colHeights[c] > maxH) maxH = colHeights[c];
    }

    return { items, totalHeight: Math.max(0, maxH - GAP) };
  }, [images, innerWidth, thumbSize]);

  // Keep React scrollTop synchronized when container resizes or filter shrinks totalHeight
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const maxScroll = Math.max(0, layout.totalHeight - viewportHeight);
    if (el.scrollTop > maxScroll) {
      el.scrollTop = maxScroll;
    }
    setScrollTop(el.scrollTop);
  }, [layout.totalHeight, viewportHeight]);

  // When returning from full-screen Canvas view, preserve exact scroll position if the active image
  // is still visible, or smoothly bring it into view if the user navigated off-screen via ← / →
  useEffect(() => {
    const wasOpen = wasCanvasOpenRef.current;
    wasCanvasOpenRef.current = isCanvasOpen;
    if (wasOpen && !isCanvasOpen && activeImageId !== null) {
      const el = containerRef.current;
      if (!el) return;
      const card = layout.items.find((c) => c.img.id === activeImageId);
      if (!card) return;
      const TOP_PADDING = 14;
      const cardTop = card.top + TOP_PADDING;
      const cardBottom = cardTop + card.height;
      const viewTop = el.scrollTop;
      const viewBottom = viewTop + el.clientHeight;
      if (cardBottom > viewBottom || cardTop < viewTop) {
        const targetTop = Math.max(
          0,
          Math.round(cardTop - (el.clientHeight - card.height) / 2)
        );
        el.scrollTop = targetTop;
        setScrollTop(targetTop);
      }
    }
  }, [isCanvasOpen, activeImageId, layout.items]);

  const visibleItems = useMemo(() => {
    const minY = scrollTop - OVERSCAN_PX;
    const maxY = scrollTop + viewportHeight + OVERSCAN_PX;
    const out: PositionedCard[] = [];
    for (let i = 0; i < layout.items.length; i++) {
      const card = layout.items[i];
      if (card.top + card.height >= minY && card.top <= maxY) {
        out.push(card);
      }
    }
    return out;
  }, [layout.items, scrollTop, viewportHeight]);

  if (images.length === 0) {
    if (isScanning) {
      return (
        <div className="flex-1 flex flex-col items-center justify-center text-center p-8 text-zinc-400">
          <Loader2 className="w-6 h-6 text-indigo-400 animate-spin mb-2.5" />
          <div className="text-xs text-zinc-400">{t("common.loading")}</div>
        </div>
      );
    }
    return (
      <div className="flex-1 flex flex-col items-center justify-center text-center p-8 text-zinc-400">
        {!hasFolders ? (
          <div className="max-w-sm space-y-3">
            <div className="text-sm font-medium text-zinc-200">
              {t("grid.emptyTitle")}
            </div>
            <p className="text-xs text-zinc-500 leading-relaxed">
              {t("grid.emptyBody")}
            </p>
            <button
              type="button"
              onClick={onAddFolder}
              className="mt-2 px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-xs font-medium text-white transition-colors cursor-pointer"
            >
              {t("grid.addFolder")}
            </button>
          </div>
        ) : (
          <div className="max-w-sm space-y-3">
            <div className="text-sm font-medium text-zinc-200">
              {t("grid.noResultsTitle")}
            </div>
            <p className="text-xs text-zinc-500 leading-relaxed">
              {t("grid.noResultsBody")}
            </p>
            {hasActiveSearch && (
              <button
                type="button"
                onClick={onClearSearch}
                className="mt-2 px-4 py-2 rounded-lg bg-white/[0.08] hover:bg-white/[0.12] text-xs font-medium text-zinc-100 transition-colors cursor-pointer"
              >
                {t("grid.clearSearch")}
              </button>
            )}
          </div>
        )}
      </div>
    );
  }

  return (
    <div
      ref={containerRef}
      onScroll={handleScroll}
      onClick={(e) => {
        if (e.target === e.currentTarget) {
          onDeselectAll?.();
        }
      }}
      className={`flex-1 overflow-y-auto p-3.5 pb-20 ${
        isCanvasOpen ? "invisible pointer-events-none" : ""
      }`}
      aria-hidden={isCanvasOpen}
    >
      <div
        onClick={(e) => {
          if (e.target === e.currentTarget) {
            onDeselectAll?.();
          }
        }}
        className="relative w-full"
        style={{ height: `${layout.totalHeight}px` }}
      >
        {visibleItems.map((card) => {
          const { img } = card;
          const isSelected = selectedIds.has(img.id);
          const isActive = activeImageId === img.id;
          const isNsfw =
            img.rating === "explicit" || img.rating === "questionable";
          const shouldBlur = blurNsfw && isNsfw;
          const src = toAssetUrl(
            img.thumbnailPath || img.filePath,
            mediaVersion
          );

          return (
            <div
              key={img.id}
              style={{
                position: "absolute",
                left: `${card.left}px`,
                top: `${card.top}px`,
                width: `${card.width}px`,
                height: `${card.height}px`,
              }}
              onClick={(e) => onSelectImage(img, e.ctrlKey || e.metaKey)}
              onDoubleClick={() => onOpenCanvas(img)}
              onContextMenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                onContextMenuImage(e.clientX, e.clientY, img);
              }}
              className={`group rounded-lg overflow-hidden bg-[#17171a] transition-shadow cursor-pointer flex flex-col ${
                isActive
                  ? "ring-2 ring-indigo-500"
                  : isSelected
                  ? "ring-2 ring-indigo-400/70"
                  : "ring-1 ring-white/[0.05] hover:ring-white/[0.15]"
              }`}
            >
              {/* Uncropped aspect-ratio WebP thumbnail viewport */}
              <div
                className="relative w-full overflow-hidden bg-[#111113]"
                style={{ height: `${card.imgHeight}px` }}
              >
                <img
                  src={src}
                  alt={img.fileName}
                  decoding="async"
                  draggable={false}
                  className={`w-full h-full object-cover transition-transform duration-200 group-hover:scale-[1.02] ${
                    shouldBlur ? "blur-xl scale-110" : ""
                  }`}
                />

                {/* Multi-select checkbox */}
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onSelectImage(img, true);
                  }}
                  title={t("grid.select")}
                  className={`absolute top-2 left-2 w-5 h-5 rounded-md flex items-center justify-center border transition-opacity cursor-pointer ${
                    isSelected
                      ? "opacity-100 bg-indigo-600 border-indigo-400 text-white"
                      : "opacity-0 group-hover:opacity-100 bg-black/60 border-white/30 text-transparent hover:border-white/70"
                  }`}
                >
                  <Check className="w-3 h-3" />
                </button>

                {/* Expand to Detail Canvas */}
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onOpenCanvas(img);
                  }}
                  title={t("grid.openCanvas")}
                  className="absolute top-2 right-2 p-1 rounded-md bg-black/60 text-zinc-200 opacity-0 group-hover:opacity-100 hover:bg-black/80 transition-opacity cursor-pointer"
                >
                  <Maximize2 className="w-3.5 h-3.5" />
                </button>

                {/* Quiet Overlaid Badges */}
                <div className="absolute bottom-1.5 left-1.5 right-1.5 flex items-center justify-between pointer-events-none">
                  <div className="flex items-center gap-1">
                    {img.tagStatus === "processing" && (
                      <span className="px-1.5 py-0.5 rounded bg-indigo-600/90 text-[10px] text-white flex items-center gap-1">
                        <Loader2 className="w-2.5 h-2.5 animate-spin" />
                        {t("grid.processing")}
                      </span>
                    )}
                    {img.hasOcr && (
                      <span className="px-1.5 py-0.5 rounded bg-black/70 text-sky-300 text-[9px] font-semibold flex items-center gap-0.5">
                        <FileText className="w-2.5 h-2.5" />
                        OCR
                      </span>
                    )}
                    {isNsfw && (
                      <span className="px-1.5 py-0.5 rounded bg-black/75 text-rose-300 text-[9px] font-semibold uppercase">
                        NSFW
                      </span>
                    )}
                  </div>
                  {typeof img.score === "number" && img.score > 0 && (
                    <span className="px-1.5 py-0.5 rounded bg-black/75 text-violet-200 text-[9px] font-mono">
                      {img.score.toFixed(2)}
                    </span>
                  )}
                </div>
              </div>

              {/* Clean single-line filename footer */}
              <div
                className="px-2.5 h-[30px] flex items-center text-[11px] text-zinc-300 truncate"
                title={img.fileName}
              >
                <span className="truncate">{img.fileName}</span>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
};
