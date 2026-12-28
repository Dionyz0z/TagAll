import React, { useEffect, useState } from "react";
import { ArrowRight, Check, FileEdit, Undo2, X } from "lucide-react";
import { api } from "../lib/tauri";
import { useI18n } from "../i18n";
import type { RenameOptions, RenamePreviewItem } from "../types/models";

interface BatchRenameModalProps {
  open: boolean;
  targetImageIds: number[];
  options: RenameOptions;
  lastBatchId: string | null;
  onChangeOptions: (opts: RenameOptions) => void;
  onClose: () => void;
  onRenamed: (batchId: string, count: number) => void;
  onBatchUndone: (restored: number) => void;
  onToast?: (msg: string) => void;
}

export const BatchRenameModal: React.FC<BatchRenameModalProps> = ({
  open,
  targetImageIds,
  options,
  lastBatchId,
  onChangeOptions,
  onClose,
  onRenamed,
  onBatchUndone,
  onToast,
}) => {
  const { t } = useI18n();
  const [previews, setPreviews] = useState<RenamePreviewItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [applying, setApplying] = useState(false);

  useEffect(() => {
    if (!open) return;
    if (targetImageIds.length === 0) {
      setPreviews([]);
      setLoading(false);
      return;
    }
    let cancelled = false;
    setLoading(true);
    api
      .previewBatchRename(targetImageIds, options)
      .then((res) => {
        if (!cancelled) setPreviews(res);
      })
      .catch((err) => {
        if (!cancelled) {
          setPreviews([]);
          onToast?.(t("toast.renameError", { error: String(err) }));
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open, targetImageIds, options, onToast, t]);

  if (!open) return null;

  const actionableCount = previews.filter((p) => !p.unchanged).length;

  const handleApply = async () => {
    setApplying(true);
    try {
      const res = await api.applyBatchRename(targetImageIds, options);
      if (res.renamedCount > 0) {
        onRenamed(res.batchId, res.renamedCount);
      }
      if (res.firstError) {
        onToast?.(t("toast.renameError", { error: res.firstError }));
      }
    } catch (err) {
      onToast?.(t("toast.renameError", { error: String(err) }));
    } finally {
      setApplying(false);
    }
  };

  const handleUndoLastBatch = async () => {
    if (!lastBatchId) return;
    setApplying(true);
    try {
      const restored = await api.undoBatchRename(lastBatchId);
      onBatchUndone(restored);
    } catch (err) {
      onToast?.(t("toast.undoError", { error: String(err) }));
    } finally {
      setApplying(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 bg-black/75 backdrop-blur-xs flex items-center justify-center p-4"
      onClick={onClose}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-4xl bg-[#17171a] border border-white/[0.08] rounded-xl shadow-2xl flex flex-col max-h-[86vh] overflow-hidden"
      >
        {/* Header */}
        <div className="px-5 py-3.5 border-b border-white/[0.06] flex items-center justify-between">
          <div className="flex items-center gap-2">
            <FileEdit className="w-4 h-4 text-indigo-400" />
            <h2 className="text-sm font-semibold text-zinc-100">
              {t("rename.title", { count: targetImageIds.length })}
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="p-1 rounded-md text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.06] cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Configuration Controls */}
        <div className="p-4 border-b border-white/[0.06] bg-[#141416] grid grid-cols-1 md:grid-cols-2 gap-4 text-xs">
          <div className="space-y-2">
            <label className="block text-zinc-400">
              {t("rename.templateLabel", {
                id: "{id}",
                tags: "{tags}",
                orig: "{orig}",
              })}
            </label>
            <input
              type="text"
              value={options.template}
              onChange={(e) =>
                onChangeOptions({ ...options, template: e.target.value })
              }
              className="w-full bg-[#111113] border border-white/[0.08] rounded-md px-3 py-1.5 text-xs font-mono text-zinc-100 focus:outline-none focus:border-indigo-500"
            />
            <div className="flex items-center justify-between pt-1">
              <span className="text-zinc-400">
                {t("rename.maxTags")}{" "}
                <strong className="text-zinc-200">{options.maxTags}</strong>
              </span>
              <input
                type="range"
                min={3}
                max={14}
                value={options.maxTags}
                onChange={(e) =>
                  onChangeOptions({
                    ...options,
                    maxTags: Number(e.target.value),
                  })
                }
                className="w-36 accent-indigo-500 cursor-pointer"
              />
            </div>
          </div>

          <div className="space-y-2 flex flex-col justify-center">
            <label className="flex items-center gap-2 text-zinc-300 cursor-pointer">
              <input
                type="checkbox"
                checked={options.keepExistingNumericId}
                onChange={(e) =>
                  onChangeOptions({
                    ...options,
                    keepExistingNumericId: e.target.checked,
                  })
                }
                className="accent-indigo-500"
              />
              <span>{t("rename.keepNumericId")}</span>
            </label>

            <label className="flex items-center gap-2 text-zinc-300 cursor-pointer">
              <input
                type="checkbox"
                checked={options.includeSuggestions}
                onChange={(e) =>
                  onChangeOptions({
                    ...options,
                    includeSuggestions: e.target.checked,
                  })
                }
                className="accent-indigo-500"
              />
              <span>{t("rename.includeSuggestions")}</span>
            </label>

            <label className="flex items-center gap-2 text-zinc-300 cursor-pointer">
              <input
                type="checkbox"
                checked={options.excludeMetaTags}
                onChange={(e) =>
                  onChangeOptions({
                    ...options,
                    excludeMetaTags: e.target.checked,
                  })
                }
                className="accent-indigo-500"
              />
              <span>{t("rename.excludeMeta")}</span>
            </label>

            <label className="flex items-center gap-2 text-zinc-300 cursor-pointer">
              <input
                type="checkbox"
                checked={options.ignoreCharacterTags}
                onChange={(e) =>
                  onChangeOptions({
                    ...options,
                    ignoreCharacterTags: e.target.checked,
                  })
                }
                className="accent-indigo-500"
              />
              <span>{t("rename.ignoreCharacters")}</span>
            </label>
          </div>
        </div>

        {/* 1-Click Batch Undo Banner */}
        {lastBatchId && (
          <div className="px-4 py-2 bg-amber-500/10 border-b border-amber-500/20 flex items-center justify-between text-xs text-amber-200">
            <span>{t("rename.undoBanner")}</span>
            <button
              type="button"
              disabled={applying}
              onClick={handleUndoLastBatch}
              className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md bg-amber-500/20 hover:bg-amber-500/30 text-amber-100 font-medium cursor-pointer"
            >
              <Undo2 className="w-3.5 h-3.5" />
              {t("rename.undoBatch")}
            </button>
          </div>
        )}

        {/* Live Preview Table */}
        <div className="flex-1 overflow-y-auto p-4">
          {loading ? (
            <div className="py-12 text-center text-xs text-zinc-500">
              {t("rename.calculating")}
            </div>
          ) : (
            <table className="w-full text-left border-collapse text-xs">
              <thead>
                <tr className="border-b border-white/[0.06] text-[11px] text-zinc-500">
                  <th className="py-2 pr-3 font-medium">
                    {t("rename.colCurrent")}
                  </th>
                  <th className="py-2 px-2 w-6"></th>
                  <th className="py-2 pl-3 font-medium">
                    {t("rename.colNew")}
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-white/[0.04] font-mono text-[11px]">
                {previews.map((item) => (
                  <tr key={item.imageId} className="hover:bg-white/[0.03]">
                    <td className="py-2 pr-3 text-zinc-400 break-all">
                      {item.oldName}
                    </td>
                    <td className="py-2 px-2 text-zinc-600">
                      <ArrowRight className="w-3.5 h-3.5" />
                    </td>
                    <td
                      className={`py-2 pl-3 break-all ${
                        item.unchanged ? "text-zinc-500" : "text-indigo-300"
                      }`}
                    >
                      {item.newName}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>

        {/* Footer */}
        <div className="px-5 py-3 border-t border-white/[0.06] bg-[#141416] flex items-center justify-between text-xs">
          <span className="text-zinc-400">
            {t("rename.summary", {
              actionable: actionableCount,
              total: previews.length,
            })}
          </span>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onClose}
              className="px-3.5 py-1.5 rounded-md bg-white/[0.06] hover:bg-white/[0.1] text-zinc-300 cursor-pointer"
            >
              {t("common.close")}
            </button>
            <button
              type="button"
              disabled={applying || actionableCount === 0}
              onClick={handleApply}
              className="px-4 py-1.5 rounded-md bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-white font-medium inline-flex items-center gap-1.5 cursor-pointer"
            >
              <Check className="w-3.5 h-3.5" />
              {applying
                ? t("rename.applying")
                : t("rename.applyBtn", { count: actionableCount })}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
