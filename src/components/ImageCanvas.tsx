import React, { useEffect, useRef, useState } from "react";
import {
  ChevronLeft,
  ChevronRight,
  Contrast,
  Eye,
  FlipHorizontal2,
  Grid,
  Maximize,
  RotateCcw,
  ScanText,
  ZoomIn,
} from "lucide-react";
import { toAssetUrl } from "../lib/tauri";
import { useI18n } from "../i18n";
import type { ImageDetail } from "../types/models";

interface ImageCanvasProps {
  detail: ImageDetail;
  onBackToGrid: () => void;
  onPrev: () => void;
  onNext: () => void;
  hasPrev: boolean;
  hasNext: boolean;
  modalOpen?: boolean;
  onContextMenuImage: (clientX: number, clientY: number) => void;
  onToast: (msg: string) => void;
}

export const ImageCanvas: React.FC<ImageCanvasProps> = ({
  detail,
  onBackToGrid,
  onPrev,
  onNext,
  hasPrev,
  hasNext,
  modalOpen = false,
  onContextMenuImage,
  onToast,
}) => {
  const { t } = useI18n();
  const [zoom, setZoom] = useState<number>(95);
  const [pan, setPan] = useState<{ x: number; y: number }>({ x: 0, y: 0 });
  const [dragging, setDragging] = useState(false);
  const [flipped, setFlipped] = useState(false);
  const [grayscale, setGrayscale] = useState(false);
  const [checkerboard, setCheckerboard] = useState(false);
  const [showOcrOverlay, setShowOcrOverlay] = useState(false);
  const canvasRef = useRef<HTMLDivElement>(null);
  const dragStart = useRef<{ x: number; y: number }>({ x: 0, y: 0 });

  useEffect(() => {
    setZoom(95);
    setPan({ x: 0, y: 0 });
    setFlipped(false);
  }, [detail.id]);

  useEffect(() => {
    if (modalOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (
        document.activeElement?.tagName === "INPUT" ||
        document.activeElement?.tagName === "TEXTAREA"
      ) {
        return;
      }
      if (e.key === "Escape") onBackToGrid();
      if (e.key === "ArrowLeft" && hasPrev) onPrev();
      if (e.key === "ArrowRight" && hasNext) onNext();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [modalOpen, onBackToGrid, onPrev, onNext, hasPrev, hasNext]);

  useEffect(() => {
    const el = canvasRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const delta = e.deltaY < 0 ? 12 : -12;
      setZoom((z) => Math.min(400, Math.max(15, z + delta)));
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);

  const handleMouseDown = (e: React.MouseEvent) => {
    if (e.button !== 0) return;
    setDragging(true);
    dragStart.current = { x: e.clientX - pan.x, y: e.clientY - pan.y };
  };

  const handleMouseMove = (e: React.MouseEvent) => {
    if (!dragging) return;
    setPan({
      x: e.clientX - dragStart.current.x,
      y: e.clientY - dragStart.current.y,
    });
  };

  const handleMouseUp = () => setDragging(false);

  const resetView = () => {
    setZoom(95);
    setPan({ x: 0, y: 0 });
    setFlipped(false);
    setGrayscale(false);
  };

  return (
    <div
      ref={canvasRef}
      onMouseDown={handleMouseDown}
      onMouseMove={handleMouseMove}
      onMouseUp={handleMouseUp}
      onMouseLeave={handleMouseUp}
      className={`relative flex-1 h-full overflow-hidden flex items-center justify-center select-none ${
        checkerboard ? "checkerboard-bg" : "bg-[#111113]"
      } ${dragging ? "cursor-grabbing" : "cursor-grab"}`}
    >
      {/* Top-Left Back to Gallery Pill */}
      <div
        onMouseDown={(e) => e.stopPropagation()}
        className="absolute top-3.5 left-3.5 z-20 flex items-center gap-1.5"
      >
        <button
          type="button"
          onClick={onBackToGrid}
          className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[#1b1b20]/90 hover:bg-[#24242b] border border-white/[0.08] text-xs text-zinc-200 shadow-lg backdrop-blur cursor-pointer"
        >
          <Grid className="w-3.5 h-3.5 text-indigo-400" />
          {t("canvas.backToGrid")}
        </button>

        <div className="flex items-center rounded-lg bg-[#1b1b20]/90 border border-white/[0.08] overflow-hidden shadow-lg">
          <button
            type="button"
            disabled={!hasPrev}
            onClick={onPrev}
            title={t("canvas.prev")}
            className="p-1.5 text-zinc-300 hover:bg-white/[0.07] disabled:opacity-30 cursor-pointer"
          >
            <ChevronLeft className="w-4 h-4" />
          </button>
          <button
            type="button"
            disabled={!hasNext}
            onClick={onNext}
            title={t("canvas.next")}
            className="p-1.5 text-zinc-300 hover:bg-white/[0.07] disabled:opacity-30 cursor-pointer"
          >
            <ChevronRight className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Main Image + Optional OCR Box Overlay */}
      <div
        style={{
          transform: `translate(${pan.x}px, ${pan.y}px) scale(${
            zoom / 100
          }) scaleX(${flipped ? -1 : 1})`,
          transition: dragging ? "none" : "transform 90ms ease-out",
        }}
        className="relative max-w-[92%] max-h-[88%] flex items-center justify-center"
      >
        <img
          src={toAssetUrl(detail.filePath)}
          alt={detail.fileName}
          draggable={false}
          onContextMenu={(e) => {
            e.preventDefault();
            e.stopPropagation();
            onContextMenuImage(e.clientX, e.clientY);
          }}
          className={`max-w-full max-h-[82vh] object-contain rounded shadow-2xl ${
            grayscale ? "grayscale" : ""
          }`}
        />

        {showOcrOverlay &&
          detail.width > 0 &&
          detail.height > 0 &&
          detail.ocrBlocks.map((b) => {
            if (b.bbox.length < 4) return null;
            const xs = b.bbox.map((p) => p[0]);
            const ys = b.bbox.map((p) => p[1]);
            const minX = Math.min(...xs);
            const minY = Math.min(...ys);
            const maxX = Math.max(...xs);
            const maxY = Math.max(...ys);

            const leftPct = (minX / detail.width) * 100;
            const topPct = (minY / detail.height) * 100;
            const widthPct = ((maxX - minX) / detail.width) * 100;
            const heightPct = ((maxY - minY) / detail.height) * 100;

            return (
              <button
                key={b.id}
                type="button"
                onMouseDown={(e) => e.stopPropagation()}
                onClick={(e) => {
                  e.stopPropagation();
                  navigator.clipboard.writeText(b.text);
                  onToast(t("canvas.ocrCopied", { text: b.text }));
                }}
                title={t("canvas.ocrClickCopy", {
                  text: b.text,
                  conf: Math.round(b.confidence * 100),
                })}
                style={{
                  left: `${leftPct}%`,
                  top: `${topPct}%`,
                  width: `${widthPct}%`,
                  height: `${heightPct}%`,
                }}
                className="absolute border-2 border-sky-400/80 bg-sky-500/15 hover:bg-sky-500/30 rounded-xs cursor-pointer transition-colors"
              />
            );
          })}
      </div>

      {/* Right Floating Vertical Action Bar */}
      <div
        onMouseDown={(e) => e.stopPropagation()}
        className="absolute right-3.5 top-1/2 -translate-y-1/2 z-20 flex flex-col gap-1 p-1.5 rounded-xl bg-[#1b1b20]/90 border border-white/[0.08] shadow-xl backdrop-blur"
      >
        <button
          type="button"
          onClick={() => setCheckerboard(!checkerboard)}
          title={t("canvas.checkerboard")}
          className={`p-2 rounded-lg transition-colors cursor-pointer ${
            checkerboard
              ? "bg-indigo-500/25 text-indigo-300"
              : "text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.06]"
          }`}
        >
          <Eye className="w-4 h-4" />
        </button>

        {detail.ocrBlocks.length > 0 && (
          <button
            type="button"
            onClick={() => setShowOcrOverlay(!showOcrOverlay)}
            title={t("canvas.ocrOverlay")}
            className={`p-2 rounded-lg transition-colors cursor-pointer ${
              showOcrOverlay
                ? "bg-sky-500/25 text-sky-300"
                : "text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.06]"
            }`}
          >
            <ScanText className="w-4 h-4" />
          </button>
        )}

        <button
          type="button"
          onClick={() => setFlipped(!flipped)}
          title={t("canvas.flip")}
          className={`p-2 rounded-lg transition-colors cursor-pointer ${
            flipped
              ? "bg-indigo-500/25 text-indigo-300"
              : "text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.06]"
          }`}
        >
          <FlipHorizontal2 className="w-4 h-4" />
        </button>

        <button
          type="button"
          onClick={() => setGrayscale(!grayscale)}
          title={t("canvas.grayscale")}
          className={`p-2 rounded-lg transition-colors cursor-pointer ${
            grayscale
              ? "bg-indigo-500/25 text-indigo-300"
              : "text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.06]"
          }`}
        >
          <Contrast className="w-4 h-4" />
        </button>
      </div>

      {/* Bottom Floating Zoom & Fit Bar */}
      <div
        onMouseDown={(e) => e.stopPropagation()}
        className="absolute bottom-4 left-1/2 -translate-x-1/2 z-20 flex items-center gap-2.5 px-3.5 py-1.5 rounded-xl bg-[#1b1b20]/95 border border-white/[0.08] shadow-2xl backdrop-blur text-xs text-zinc-300"
      >
        <ZoomIn className="w-3.5 h-3.5 text-zinc-400" />
        <button
          type="button"
          onClick={() => {
            setZoom(95);
            setPan({ x: 0, y: 0 });
          }}
          title={t("canvas.fit")}
          className="p-1 rounded hover:bg-white/[0.07] text-zinc-300 cursor-pointer"
        >
          <Maximize className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={() => setZoom(100)}
          className="px-1.5 py-0.5 rounded hover:bg-white/[0.07] text-[11px] font-mono cursor-pointer"
        >
          1:1
        </button>
        <span className="w-10 text-right font-mono text-[11px] text-zinc-400">
          {zoom}%
        </span>
        <input
          type="range"
          min={15}
          max={400}
          value={zoom}
          onChange={(e) => setZoom(Number(e.target.value))}
          className="w-28 accent-zinc-200 cursor-pointer h-1"
        />
        <button
          type="button"
          onClick={resetView}
          title={t("canvas.reset")}
          className="p-1 rounded hover:bg-white/[0.07] text-zinc-400 hover:text-zinc-100 cursor-pointer"
        >
          <RotateCcw className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
};
