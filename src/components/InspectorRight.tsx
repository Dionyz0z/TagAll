import React, { useEffect, useState } from "react";
import {
  ArrowUpCircle,
  ChevronDown,
  ChevronRight,
  Copy,
  ExternalLink,
  FileEdit,
  FolderOpen,
  Plus,
  RefreshCw,
  Trash2,
  Undo2,
  X,
} from "lucide-react";
import { openPath, openUrl } from "@tauri-apps/plugin-opener";
import { api, formatBytes } from "../lib/tauri";
import { useI18n } from "../i18n";
import type {
  ImageDetail,
  RenameOptions,
  RenamePreviewItem,
  TagCount,
} from "../types/models";

interface SectionProps {
  storageKey: string;
  title: string;
  defaultOpen?: boolean;
  rightSlot?: React.ReactNode;
  children: React.ReactNode;
}

const Section: React.FC<SectionProps> = ({
  storageKey,
  title,
  defaultOpen = true,
  rightSlot,
  children,
}) => {
  const fullKey = `tagall.inspector.${storageKey}`;
  const [open, setOpen] = useState<boolean>(() => {
    try {
      const saved = localStorage.getItem(fullKey);
      if (saved === "0") return false;
      if (saved === "1") return true;
    } catch {
      // ignore storage errors
    }
    return defaultOpen;
  });

  const toggle = () => {
    const next = !open;
    setOpen(next);
    try {
      localStorage.setItem(fullKey, next ? "1" : "0");
    } catch {
      // ignore storage errors
    }
  };

  return (
    <div className="border-b border-white/[0.06]">
      <div className="px-4 py-2.5 flex items-center justify-between gap-2">
        <button
          type="button"
          onClick={toggle}
          className="flex-1 flex items-center gap-1.5 text-[11px] font-medium uppercase tracking-wider text-zinc-500 hover:text-zinc-300 transition-colors cursor-pointer text-left"
        >
          {open ? (
            <ChevronDown className="w-3.5 h-3.5 shrink-0" />
          ) : (
            <ChevronRight className="w-3.5 h-3.5 shrink-0" />
          )}
          <span>{title}</span>
        </button>
        {rightSlot}
      </div>
      {open && <div className="px-4 pb-3.5 space-y-2.5">{children}</div>}
    </div>
  );
};

interface InspectorRightProps {
  detail: ImageDetail | null;
  renameOptions: RenameOptions;
  onDetailUpdated: (updated: ImageDetail | null) => void;
  onImageRenamed: (imageId: number) => void;
  onClickTagSearch: (tag: string) => void;
  onToast: (msg: string) => void;
}

export const InspectorRight: React.FC<InspectorRightProps> = ({
  detail,
  renameOptions,
  onDetailUpdated,
  onImageRenamed,
  onClickTagSearch,
  onToast,
}) => {
  const { t } = useI18n();
  const [addingTag, setAddingTag] = useState(false);
  const [newTagInput, setNewTagInput] = useState("");
  const [tagAutosuggest, setTagAutosuggest] = useState<TagCount[]>([]);
  const [showAllUncertain, setShowAllUncertain] = useState(false);
  const [recomputingPalette, setRecomputingPalette] = useState(false);

  const [notes, setNotes] = useState("");
  const [creator, setCreator] = useState("");
  const [sourceName, setSourceName] = useState("");
  const [sourceUrl, setSourceUrl] = useState("");
  const [rating, setRating] = useState("general");
  const [renamePreview, setRenamePreview] = useState<RenamePreviewItem | null>(
    null
  );

  useEffect(() => {
    if (!detail) return;
    setNotes(detail.notes || "");
    setCreator(detail.creator || "");
    setSourceName(detail.sourceName || "");
    setSourceUrl(detail.sourceUrl || "");
    setRating(detail.rating || "general");
    setShowAllUncertain(false);
  }, [detail?.id]);

  // Refresh live Booru rename preview whenever tags or options change
  useEffect(() => {
    if (!detail) {
      setRenamePreview(null);
      return;
    }
    let cancelled = false;
    api
      .previewBatchRename([detail.id], renameOptions)
      .then((items) => {
        if (!cancelled) setRenamePreview(items[0] || null);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [
    detail?.id,
    detail?.fileName,
    detail?.confirmedTags.length,
    detail?.searchableSuggestions.length,
    renameOptions,
  ]);

  useEffect(() => {
    if (!addingTag || newTagInput.trim().length < 1) {
      setTagAutosuggest([]);
      return;
    }
    let cancelled = false;
    api.autocompleteTags(newTagInput.trim(), 6).then((res) => {
      if (!cancelled) setTagAutosuggest(res);
    });
    return () => {
      cancelled = true;
    };
  }, [newTagInput, addingTag]);

  if (!detail) {
    return (
      <aside className="w-80 bg-[#17171a] border-l border-white/[0.06] p-6 flex flex-col items-center justify-center text-center text-xs text-zinc-500 shrink-0 leading-relaxed">
        {t("inspector.empty")}
      </aside>
    );
  }

  const saveMeta = async (nextRating?: string) => {
    const updated = await api.updateImageMetadata(
      detail.id,
      notes,
      creator,
      sourceName,
      sourceUrl,
      nextRating ?? rating
    );
    onDetailUpdated(updated);
  };

  const handleAddTag = async (rawName: string) => {
    const clean = rawName.trim();
    if (!clean) return;
    const updated = await api.addManualTag(detail.id, clean);
    setNewTagInput("");
    onDetailUpdated(updated);
  };

  const handleCopyAllTags = () => {
    const names = [
      ...detail.confirmedTags.map((tg) => tg.name),
      ...detail.searchableSuggestions.map((tg) => tg.name),
    ];
    navigator.clipboard.writeText(names.join(", "));
    onToast(t("inspector.tagsCopied", { count: names.length }));
  };

  const handleSingleRename = async () => {
    try {
      const res = await api.applyBatchRename([detail.id], renameOptions);
      if (res.renamedCount > 0) {
        onToast(
          t("inspector.renamedTo", { name: res.items[0]?.newName || "" })
        );
        onImageRenamed(detail.id);
      } else {
        onToast(t("inspector.alreadyMatches"));
      }
    } catch (err) {
      onToast(t("toast.renameError", { error: String(err) }));
    }
  };

  const handleSingleUndo = async () => {
    try {
      const oldName = await api.undoSingleRename(detail.id);
      if (oldName) {
        onToast(t("inspector.restoredTo", { name: oldName }));
        onImageRenamed(detail.id);
      }
    } catch (err) {
      onToast(t("toast.undoError", { error: String(err) }));
    }
  };

  const handleRevealInExplorer = async () => {
    const lastSep = Math.max(
      detail.filePath.lastIndexOf("\\"),
      detail.filePath.lastIndexOf("/")
    );
    const parentDir =
      lastSep > 0 ? detail.filePath.slice(0, lastSep) : detail.filePath;
    try {
      await openPath(parentDir);
    } catch {
      onToast(parentDir);
    }
  };

  const handleRecomputeSingle = async () => {
    setRecomputingPalette(true);
    try {
      await api.recomputeMediaExtras([detail.id]);
      const refreshed = await api.getImageDetails(detail.id);
      onDetailUpdated(refreshed);
      onToast(t("inspector.recomputed"));
    } catch (err) {
      onToast(t("toast.error", { error: String(err) }));
    } finally {
      setRecomputingPalette(false);
    }
  };

  const uncertainVisible = showAllUncertain
    ? detail.uncertainIdeas
    : detail.uncertainIdeas.slice(0, 8);
  const uncertainHiddenCount = Math.max(0, detail.uncertainIdeas.length - 8);

  return (
    <aside className="w-[332px] bg-[#17171a] border-l border-white/[0.06] flex flex-col h-full shrink-0 overflow-y-auto text-xs">
      {/* Header: Filename + Copy Path */}
      <div className="px-4 py-3.5 border-b border-white/[0.06] flex items-center justify-between gap-2 shrink-0">
        <div
          className="text-[14px] font-semibold text-zinc-100 truncate"
          title={detail.fileName}
        >
          {detail.fileName}
        </div>
        <button
          type="button"
          onClick={() => {
            navigator.clipboard.writeText(detail.filePath);
            onToast(t("inspector.pathCopied"));
          }}
          title={t("inspector.copyPath")}
          className="p-1.5 rounded-md text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.06] shrink-0 cursor-pointer"
        >
          <Copy className="w-3.5 h-3.5" />
        </button>
      </div>

      {/* 1. Tags & Notes */}
      <Section
        storageKey="tags"
        title={t("inspector.tags")}
        defaultOpen
        rightSlot={
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => setAddingTag(!addingTag)}
              title={t("inspector.editTags")}
              className="p-1 rounded hover:bg-white/[0.06] text-zinc-400 hover:text-zinc-100 cursor-pointer"
            >
              <Plus className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={handleCopyAllTags}
              title={t("inspector.copyTags")}
              className="p-1 rounded hover:bg-white/[0.06] text-zinc-400 hover:text-zinc-100 cursor-pointer"
            >
              <Copy className="w-3.5 h-3.5" />
            </button>
          </div>
        }
      >
        {detail.confirmedTags.length > 0 && (
          <div className="flex flex-wrap gap-1.5">
            {detail.confirmedTags.map((tg) => (
              <span
                key={tg.id}
                className="group inline-flex items-center gap-1 px-2.5 py-0.5 rounded-md bg-indigo-500/15 text-indigo-100 text-[12px] font-mono transition-colors hover:bg-indigo-500/25"
              >
                <button
                  type="button"
                  onClick={() => onClickTagSearch(tg.name)}
                  className="cursor-pointer"
                >
                  {tg.name}
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    const u = await api.removeImageTag(detail.id, tg.id);
                    onDetailUpdated(u);
                  }}
                  title={t("inspector.removeTag")}
                  className="opacity-0 group-hover:opacity-100 text-indigo-200/70 hover:text-white cursor-pointer transition-opacity"
                >
                  <X className="w-3 h-3" />
                </button>
              </span>
            ))}
          </div>
        )}

        {addingTag && (
          <div>
            <form
              onSubmit={(e) => {
                e.preventDefault();
                handleAddTag(newTagInput);
              }}
              className="flex gap-1"
            >
              <input
                type="text"
                autoFocus
                value={newTagInput}
                onChange={(e) => setNewTagInput(e.target.value)}
                placeholder={t("inspector.tagPlaceholder")}
                className="flex-1 bg-[#111113] rounded-md px-2.5 py-1.5 text-xs text-zinc-100 font-mono focus:outline-none focus:ring-1 focus:ring-indigo-500/60"
              />
              <button
                type="submit"
                className="px-2.5 py-1 rounded-md bg-indigo-600 hover:bg-indigo-500 text-white text-xs cursor-pointer"
              >
                +
              </button>
            </form>
            {tagAutosuggest.length > 0 && (
              <div className="mt-1 bg-[#1f1f24] rounded-md shadow-xl py-0.5 border border-white/[0.06]">
                {tagAutosuggest.map((s) => (
                  <button
                    key={s.name}
                    type="button"
                    onClick={() => handleAddTag(s.name)}
                    className="w-full px-2.5 py-1 text-left text-[11px] font-mono text-zinc-200 hover:bg-white/[0.06] flex justify-between cursor-pointer"
                  >
                    <span>{s.name}</span>
                    <span className="text-zinc-500">{s.count}</span>
                  </button>
                ))}
              </div>
            )}
          </div>
        )}

        <textarea
          rows={2}
          value={notes}
          onChange={(e) => setNotes(e.target.value)}
          onBlur={() => saveMeta()}
          placeholder={t("inspector.notesPlaceholder")}
          className="w-full bg-transparent hover:bg-white/[0.04] focus:bg-white/[0.05] rounded-md px-2 py-1.5 text-xs text-zinc-200 placeholder:text-zinc-500 resize-none focus:outline-none transition-colors"
        />
      </Section>

      {/* 2. Suggestions (Borderless calm Refern-style pills) */}
      <Section
        storageKey="suggestions"
        title={t("inspector.suggestions")}
        defaultOpen
      >
        <div className="space-y-1.5">
          <div className="text-[11px] text-zinc-400 flex items-center justify-between">
            <span>{t("inspector.searchableSuggestions")}</span>
            <span className="text-[10px] text-zinc-500">
              {detail.searchableSuggestions.length}
            </span>
          </div>

          {detail.searchableSuggestions.length === 0 ? (
            <div className="text-[11px] text-zinc-600 italic">
              {detail.tagStatus === "pending" ||
              detail.tagStatus === "processing"
                ? t("inspector.analyzing")
                : t("inspector.noSuggestions")}
            </div>
          ) : (
            <div className="flex flex-wrap gap-1.5">
              {detail.searchableSuggestions.map((tg) => (
                <span
                  key={tg.id}
                  title={`${tg.source} · ${Math.round(tg.confidence * 100)}%`}
                  className="group inline-flex items-center gap-1 px-2.5 py-0.5 rounded-md bg-white/[0.07] hover:bg-white/[0.11] text-zinc-100 text-[12px] font-medium font-mono transition-colors"
                >
                  <button
                    type="button"
                    onClick={() => onClickTagSearch(tg.name)}
                    className="cursor-pointer"
                  >
                    {tg.name}
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      const u = await api.promoteSuggestionTag(
                        detail.id,
                        tg.id
                      );
                      onDetailUpdated(u);
                    }}
                    title={t("inspector.promote")}
                    className="opacity-0 group-hover:opacity-100 text-zinc-400 hover:text-emerald-300 font-bold cursor-pointer transition-opacity"
                  >
                    +
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      const u = await api.dismissSuggestionTag(
                        detail.id,
                        tg.id
                      );
                      onDetailUpdated(u);
                    }}
                    title={t("inspector.dismiss")}
                    className="opacity-0 group-hover:opacity-100 text-zinc-400 hover:text-rose-400 cursor-pointer transition-opacity"
                  >
                    ×
                  </button>
                </span>
              ))}
            </div>
          )}
        </div>

        {detail.uncertainIdeas.length > 0 && (
          <div className="space-y-1.5 pt-2">
            <div className="text-[11px] text-zinc-500">
              {t("inspector.uncertainIdeas")}
            </div>
            <div className="flex flex-wrap gap-1">
              {uncertainVisible.map((tg) => (
                <span
                  key={tg.id}
                  title={`${tg.source} · ${Math.round(tg.confidence * 100)}%`}
                  className="group inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-transparent hover:bg-white/[0.04] text-zinc-500 hover:text-zinc-300 text-[11px] font-mono transition-colors"
                >
                  <span>{tg.name}</span>
                  <button
                    type="button"
                    onClick={async () => {
                      const u = await api.promoteSuggestionTag(
                        detail.id,
                        tg.id
                      );
                      onDetailUpdated(u);
                    }}
                    title={t("inspector.promote")}
                    className="opacity-0 group-hover:opacity-100 text-zinc-400 hover:text-emerald-300 font-bold cursor-pointer transition-opacity"
                  >
                    +
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      const u = await api.dismissSuggestionTag(
                        detail.id,
                        tg.id
                      );
                      onDetailUpdated(u);
                    }}
                    title={t("inspector.dismiss")}
                    className="opacity-0 group-hover:opacity-100 text-zinc-500 hover:text-rose-400 cursor-pointer transition-opacity"
                  >
                    ×
                  </button>
                </span>
              ))}
            </div>
            {uncertainHiddenCount > 0 && (
              <button
                type="button"
                onClick={() => setShowAllUncertain(!showAllUncertain)}
                className="text-[11px] text-zinc-500 hover:text-zinc-300 cursor-pointer pt-0.5"
              >
                {showAllUncertain
                  ? t("inspector.showLess")
                  : t("inspector.showMore", { count: uncertainHiddenCount })}
              </button>
            )}
          </div>
        )}
      </Section>

      {/* 3. OCR Text (visible when present) */}
      {(detail.ocrFullText || detail.ocrBlocks.length > 0) && (
        <Section
          storageKey="ocr"
          title={t("inspector.ocr")}
          defaultOpen
          rightSlot={
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => {
                  navigator.clipboard.writeText(detail.ocrFullText);
                  onToast(t("inspector.ocrCopied"));
                }}
                className="text-[11px] text-zinc-400 hover:text-zinc-100 flex items-center gap-1 cursor-pointer"
              >
                <Copy className="w-3 h-3" />
                {t("common.copy")}
              </button>
              <button
                type="button"
                onClick={async () => {
                  const u = await api.clearImageOcr(detail.id);
                  onDetailUpdated(u);
                  onToast(t("inspector.ocrCleared"));
                }}
                title={t("inspector.ocrClearTitle")}
                className="text-[11px] text-rose-400/80 hover:text-rose-300 flex items-center gap-1 cursor-pointer"
              >
                <Trash2 className="w-3 h-3" />
                {t("inspector.ocrClear")}
              </button>
            </div>
          }
        >
          {detail.ocrBlocks.length > 0 ? (
            <div className="space-y-1 max-h-36 overflow-y-auto pr-0.5">
              {detail.ocrBlocks.map((block) => (
                <div
                  key={block.id}
                  className="group flex items-start justify-between gap-1.5 px-2.5 py-1.5 rounded-md bg-[#111113] text-[11px] text-zinc-300"
                >
                  <span className="select-text break-words leading-snug">
                    {block.text}
                  </span>
                  <button
                    type="button"
                    onClick={async () => {
                      const u = await api.deleteOcrBlock(detail.id, block.id);
                      onDetailUpdated(u);
                    }}
                    title={t("inspector.ocrLineDelete")}
                    className="opacity-0 group-hover:opacity-100 text-zinc-500 hover:text-rose-400 shrink-0 cursor-pointer pt-0.5 transition-opacity"
                  >
                    <X className="w-3 h-3" />
                  </button>
                </div>
              ))}
            </div>
          ) : (
            <div className="p-2.5 rounded-md bg-[#111113] text-[11px] text-zinc-300 whitespace-pre-wrap max-h-32 overflow-y-auto select-text leading-relaxed">
              {detail.ocrFullText}
            </div>
          )}
        </Section>
      )}

      {/* 4. Rename Preview */}
      <Section
        storageKey="rename"
        title={t("inspector.rename")}
        defaultOpen
      >
        <div className="text-[11px] text-zinc-500 break-all font-mono">
          {t("inspector.currentName")}:{" "}
          <span className="text-zinc-300">{detail.fileName}</span>
        </div>
        {renamePreview && !renamePreview.unchanged && (
          <div className="p-2 rounded-md bg-indigo-500/10 text-[11px] font-mono text-indigo-200 break-all">
            {t("inspector.newName")}: {renamePreview.newName}
          </div>
        )}
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            disabled={!renamePreview || renamePreview.unchanged}
            onClick={handleSingleRename}
            className="flex-1 py-1.5 px-2.5 rounded-md bg-indigo-600 hover:bg-indigo-500 disabled:bg-white/[0.05] disabled:text-zinc-500 text-white text-xs font-medium flex items-center justify-center gap-1.5 transition-colors cursor-pointer"
          >
            <FileEdit className="w-3.5 h-3.5" />
            {t("inspector.renameNow")}
          </button>

          {detail.lastRename && (
            <button
              type="button"
              onClick={handleSingleUndo}
              title={t("inspector.undoTitle", {
                name: detail.lastRename.oldPath.split(/[\\/]/).pop() || "",
              })}
              className="py-1.5 px-2.5 rounded-md bg-white/[0.06] hover:bg-white/[0.1] text-zinc-200 text-xs flex items-center gap-1 cursor-pointer"
            >
              <Undo2 className="w-3.5 h-3.5 text-amber-400" />
              {t("inspector.undoRename")}
            </button>
          )}
        </div>
      </Section>

      {/* 5. Image (Palette + Refresh + Dimensions + Rating) */}
      <Section
        storageKey="image"
        title={t("inspector.image")}
        defaultOpen
        rightSlot={
          <button
            type="button"
            disabled={recomputingPalette}
            onClick={handleRecomputeSingle}
            title={t("inspector.recomputePalette")}
            className="p-1 rounded hover:bg-white/[0.06] text-zinc-400 hover:text-zinc-100 disabled:opacity-40 cursor-pointer"
          >
            <RefreshCw
              className={`w-3.5 h-3.5 ${
                recomputingPalette ? "animate-spin" : ""
              }`}
            />
          </button>
        }
      >
        {detail.dominantColors.length > 0 && (
          <div className="flex items-center gap-1.5">
            {detail.dominantColors.map((hex, i) => (
              <button
                key={`${hex}-${i}`}
                type="button"
                onClick={() => {
                  navigator.clipboard.writeText(hex);
                  onToast(t("inspector.colorCopied", { hex }));
                }}
                title={`${hex}`}
                style={{ backgroundColor: hex }}
                className="w-9 h-7 rounded-md hover:scale-105 transition-transform cursor-pointer shadow-inner ring-1 ring-white/10"
              />
            ))}
          </div>
        )}

        <div className="flex items-center justify-between text-[11px] text-zinc-400">
          <span>
            {detail.width} × {detail.height} px
          </span>
          <span>{formatBytes(detail.fileSize)}</span>
        </div>

        <div className="flex items-center justify-between gap-2">
          <span className="text-[11px] text-zinc-500">
            {t("inspector.rating")}:
          </span>
          <select
            value={rating}
            onChange={(e) => {
              setRating(e.target.value);
              saveMeta(e.target.value);
            }}
            className="bg-[#111113] rounded-md px-2 py-1 text-[11px] text-zinc-200 focus:outline-none cursor-pointer"
          >
            <option value="general">{t("inspector.ratingGeneral")}</option>
            <option value="sensitive">{t("inspector.ratingSensitive")}</option>
            <option value="questionable">
              {t("inspector.ratingQuestionable")}
            </option>
            <option value="explicit">{t("inspector.ratingExplicit")}</option>
          </select>
        </div>

        <button
          type="button"
          onClick={handleRevealInExplorer}
          className="w-full py-1.5 px-2.5 rounded-md bg-white/[0.05] hover:bg-white/[0.09] text-zinc-300 text-xs flex items-center justify-center gap-1.5 cursor-pointer"
        >
          <FolderOpen className="w-3.5 h-3.5 text-amber-400/80" />
          {t("inspector.openExplorer")}
        </button>
      </Section>

      {/* 6. Auto-tagging actions (collapsed by default) */}
      <Section
        storageKey="autotag"
        title={t("inspector.autoTagActions")}
        defaultOpen={false}
      >
        <div className="space-y-1">
          <button
            type="button"
            disabled={detail.searchableSuggestions.length === 0}
            onClick={async () => {
              const u = await api.promoteAllSuggestions(detail.id);
              onDetailUpdated(u);
              onToast(t("inspector.promotedAll"));
            }}
            className="w-full py-1.5 px-2 rounded-md hover:bg-white/[0.05] text-left text-zinc-300 disabled:opacity-40 flex items-center gap-2 cursor-pointer"
          >
            <ArrowUpCircle className="w-3.5 h-3.5 text-indigo-400 shrink-0" />
            <span>{t("inspector.promoteAll")}</span>
          </button>

          <button
            type="button"
            onClick={async () => {
              await api.requeueImages([detail.id]);
              onToast(t("inspector.queuedOne"));
            }}
            className="w-full py-1.5 px-2 rounded-md hover:bg-white/[0.05] text-left text-zinc-300 flex items-center gap-2 cursor-pointer"
          >
            <RefreshCw className="w-3.5 h-3.5 text-sky-400 shrink-0" />
            <span>{t("inspector.reanalyze")}</span>
          </button>

          <button
            type="button"
            onClick={async () => {
              const u = await api.clearAutoTags(detail.id);
              onDetailUpdated(u);
              onToast(t("inspector.autoTagsCleared"));
            }}
            className="w-full py-1.5 px-2 rounded-md hover:bg-white/[0.05] text-left text-zinc-400 hover:text-rose-300 flex items-center gap-2 cursor-pointer"
          >
            <Trash2 className="w-3.5 h-3.5 shrink-0" />
            <span>{t("inspector.clearAutoTags")}</span>
          </button>

          {detail.tagError && (
            <div className="mt-1 p-2 rounded-md bg-rose-950/40 text-[11px] text-rose-300">
              {detail.tagError}
            </div>
          )}
        </div>
      </Section>

      {/* 7. Source / Attribution (collapsed by default) */}
      <Section
        storageKey="source"
        title={t("inspector.source")}
        defaultOpen={false}
      >
        <input
          type="text"
          value={creator}
          onChange={(e) => setCreator(e.target.value)}
          onBlur={() => saveMeta()}
          placeholder={t("inspector.creatorPlaceholder")}
          className="w-full bg-[#111113] rounded-md px-2.5 py-1.5 text-xs text-zinc-200 placeholder:text-zinc-500 focus:outline-none focus:ring-1 focus:ring-indigo-500/50"
        />
        <input
          type="text"
          value={sourceName}
          onChange={(e) => setSourceName(e.target.value)}
          onBlur={() => saveMeta()}
          placeholder={t("inspector.sourceNamePlaceholder")}
          className="w-full bg-[#111113] rounded-md px-2.5 py-1.5 text-xs text-zinc-200 placeholder:text-zinc-500 focus:outline-none focus:ring-1 focus:ring-indigo-500/50"
        />
        <div className="flex items-center gap-1">
          <input
            type="text"
            value={sourceUrl}
            onChange={(e) => setSourceUrl(e.target.value)}
            onBlur={() => saveMeta()}
            placeholder={t("inspector.sourceUrlPlaceholder")}
            className="flex-1 bg-[#111113] rounded-md px-2.5 py-1.5 text-xs text-zinc-200 placeholder:text-zinc-500 focus:outline-none focus:ring-1 focus:ring-indigo-500/50"
          />
          {sourceUrl.startsWith("http") && (
            <button
              type="button"
              onClick={() => openUrl(sourceUrl)}
              title={t("inspector.openUrl")}
              className="p-1.5 rounded-md bg-white/[0.06] hover:bg-white/[0.1] text-zinc-300 cursor-pointer"
            >
              <ExternalLink className="w-3.5 h-3.5" />
            </button>
          )}
        </div>
      </Section>
    </aside>
  );
};
