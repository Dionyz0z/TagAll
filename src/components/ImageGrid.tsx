import React from "react";
import { Check, FileText, Loader2, Maximize2 } from "lucide-react";
import { toAssetUrl } from "../lib/tauri";
import type { ImageSummary } from "../types/models";

interface ImageGridProps {
  images: ImageSummary[];
  activeImageId: number | null;
  selectedIds: Set<number>;
  thumbSize: number;
  blurNsfw: boolean;
  onSelectImage: (img: ImageSummary, multiToggle: boolean) => void;
  onOpenCanvas: (img: ImageSummary) => void;
  onAddFolder: () => void;
}

export const ImageGrid: React.FC<ImageGridProps> = ({
  images,
  activeImageId,
  selectedIds,
  thumbSize,
  blurNsfw,
  onSelectImage,
  onOpenCanvas,
  onAddFolder,
}) => {
  if (images.length === 0) {
    return (
      <div className="flex-1 flex flex-col items-center justify-center text-center p-8 text-zinc-400">
        <div className="max-w-sm space-y-3">
          <div className="text-sm font-medium text-zinc-200">
            Keine Bilder in dieser Ansicht
          </div>
          <p className="text-xs text-zinc-500 leading-relaxed">
            Füge links einen deiner Bildordner hinzu (Memes, Screenshots, Art
            oder Anime) oder passe deinen Suchfilter oben an.
          </p>
          <button
            type="button"
            onClick={onAddFolder}
            className="mt-2 px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-xs font-medium text-white transition-colors cursor-pointer"
          >
            Ordner hinzufügen
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="flex-1 overflow-y-auto p-3.5">
      <div
        className="grid gap-3"
        style={{
          gridTemplateColumns: `repeat(auto-fill, minmax(${thumbSize}px, 1fr))`,
        }}
      >
        {images.map((img) => {
          const isSelected = selectedIds.has(img.id);
          const isActive = activeImageId === img.id;
          const isNsfw =
            img.rating === "explicit" || img.rating === "questionable";
          const shouldBlur = blurNsfw && isNsfw;
          const src = toAssetUrl(img.thumbnailPath || img.filePath);

          return (
            <div
              key={img.id}
              onClick={(e) => onSelectImage(img, e.ctrlKey || e.metaKey)}
              onDoubleClick={() => onOpenCanvas(img)}
              className={`group relative rounded-lg overflow-hidden bg-[#18191e] border transition-all cursor-pointer flex flex-col ${
                isActive
                  ? "border-indigo-500 ring-2 ring-indigo-500/30"
                  : isSelected
                  ? "border-indigo-400/70 bg-[#1e2029]"
                  : "border-[#23252d] hover:border-[#363a47]"
              }`}
            >
              {/* Thumbnail Viewport */}
              <div
                className="relative w-full overflow-hidden bg-[#131418] flex items-center justify-center"
                style={{ height: `${Math.round(thumbSize * 0.88)}px` }}
              >
                <img
                  src={src}
                  alt={img.fileName}
                  loading="lazy"
                  className={`w-full h-full object-cover transition-transform duration-200 group-hover:scale-[1.03] ${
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
                  title="Für Batch-Aktion markieren"
                  className={`absolute top-2 left-2 w-5 h-5 rounded flex items-center justify-center border transition-opacity cursor-pointer ${
                    isSelected
                      ? "opacity-100 bg-indigo-600 border-indigo-400 text-white"
                      : "opacity-0 group-hover:opacity-100 bg-black/60 border-white/30 text-transparent hover:border-white/60"
                  }`}
                >
                  <Check className="w-3 h-3" />
                </button>

                {/* Expand to Refern Detail Canvas */}
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onOpenCanvas(img);
                  }}
                  title="Große Detailansicht öffnen (Doppelklick)"
                  className="absolute top-2 right-2 p-1 rounded bg-black/60 text-zinc-200 opacity-0 group-hover:opacity-100 hover:bg-black/80 transition-opacity cursor-pointer"
                >
                  <Maximize2 className="w-3.5 h-3.5" />
                </button>

                {/* Badges: Processing / OCR / NSFW / Similarity Score */}
                <div className="absolute bottom-1.5 left-1.5 right-1.5 flex items-center justify-between pointer-events-none">
                  <div className="flex items-center gap-1">
                    {img.tagStatus === "processing" && (
                      <span className="px-1.5 py-0.5 rounded bg-indigo-600/90 text-[10px] text-white flex items-center gap-1">
                        <Loader2 className="w-2.5 h-2.5 animate-spin" />
                        KI
                      </span>
                    )}
                    {img.hasOcr && (
                      <span className="px-1.5 py-0.5 rounded bg-black/75 text-sky-300 border border-sky-400/30 text-[9px] font-semibold flex items-center gap-0.5">
                        <FileText className="w-2.5 h-2.5" />
                        OCR
                      </span>
                    )}
                    {isNsfw && (
                      <span className="px-1.5 py-0.5 rounded bg-rose-950/85 text-rose-300 border border-rose-500/30 text-[9px] font-semibold uppercase">
                        NSFW
                      </span>
                    )}
                  </div>
                  {typeof img.score === "number" && img.score > 0 && (
                    <span className="px-1.5 py-0.5 rounded bg-black/75 text-violet-300 text-[9px] font-mono">
                      {img.score.toFixed(2)}
                    </span>
                  )}
                </div>
              </div>

              {/* Footer Filename & Top Tag Chips */}
              <div className="px-2.5 py-2 space-y-1">
                <div
                  className="text-[11px] text-zinc-200 truncate font-medium"
                  title={img.fileName}
                >
                  {img.fileName}
                </div>
                {img.topTags.length > 0 ? (
                  <div className="flex flex-wrap gap-1 overflow-hidden max-h-5">
                    {img.topTags.slice(0, 3).map((t) => (
                      <span
                        key={t}
                        className="px-1.5 py-0.2 rounded bg-[#232630] text-[10px] text-zinc-400 font-mono truncate max-w-[95px]"
                      >
                        {t}
                      </span>
                    ))}
                  </div>
                ) : (
                  <div className="text-[10px] text-zinc-600">
                    {img.width}×{img.height}
                  </div>
                )}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
};
