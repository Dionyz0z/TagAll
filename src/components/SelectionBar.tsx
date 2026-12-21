import React from "react";
import { CheckSquare, Eraser, FileEdit, Sparkles, X } from "lucide-react";
import { formatBytes } from "../lib/tauri";
import { useI18n } from "../i18n";

interface SelectionBarProps {
  selectedCount: number;
  totalBytes: number;
  onTagSelected: () => void;
  onRenameSelected: () => void;
  onClearOcrSelected: () => void;
  onSelectAll: () => void;
  onDeselectAll: () => void;
}

export const SelectionBar: React.FC<SelectionBarProps> = ({
  selectedCount,
  totalBytes,
  onTagSelected,
  onRenameSelected,
  onClearOcrSelected,
  onSelectAll,
  onDeselectAll,
}) => {
  const { t } = useI18n();
  if (selectedCount < 1) return null;

  return (
    <div className="absolute bottom-5 left-1/2 -translate-x-1/2 z-30 flex items-center gap-1 px-2 py-1.5 rounded-xl bg-[#1c1c21]/95 border border-white/[0.1] shadow-2xl backdrop-blur text-xs">
      <span className="px-2.5 text-zinc-200 font-medium whitespace-nowrap">
        {t("selection.count", {
          count: selectedCount,
          size: formatBytes(totalBytes),
        })}
      </span>

      <div className="w-px h-4 bg-white/[0.1] mx-1" />

      <button
        type="button"
        onClick={onTagSelected}
        className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-zinc-200 hover:bg-white/[0.08] cursor-pointer whitespace-nowrap"
      >
        <Sparkles className="w-3.5 h-3.5 text-emerald-400" />
        {t("selection.tag")}
      </button>

      <button
        type="button"
        onClick={onRenameSelected}
        className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-zinc-200 hover:bg-white/[0.08] cursor-pointer whitespace-nowrap"
      >
        <FileEdit className="w-3.5 h-3.5 text-indigo-400" />
        {t("selection.rename")}
      </button>

      <button
        type="button"
        onClick={onClearOcrSelected}
        className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-zinc-200 hover:bg-white/[0.08] cursor-pointer whitespace-nowrap"
      >
        <Eraser className="w-3.5 h-3.5 text-sky-400" />
        {t("selection.clearOcr")}
      </button>

      <button
        type="button"
        onClick={onSelectAll}
        title={t("selection.selectAll")}
        className="p-1.5 rounded-lg text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.08] cursor-pointer"
      >
        <CheckSquare className="w-3.5 h-3.5" />
      </button>

      <button
        type="button"
        onClick={onDeselectAll}
        title={t("selection.deselect")}
        className="p-1.5 rounded-lg text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.08] cursor-pointer"
      >
        <X className="w-3.5 h-3.5" />
      </button>
    </div>
  );
};
