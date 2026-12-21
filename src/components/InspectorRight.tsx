import React, { useEffect, useState } from "react";
import {
  ArrowUpCircle,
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
import type {
  ImageDetail,
  RenameOptions,
  RenamePreviewItem,
  TagCount,
} from "../types/models";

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
  const [addingTag, setAddingTag] = useState(false);
  const [newTagInput, setNewTagInput] = useState("");
  const [tagAutosuggest, setTagAutosuggest] = useState<TagCount[]>([]);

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
  }, [detail?.id]);

  // Refresh live Booru rename preview whenever tags or image change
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
      <aside className="w-80 bg-[#16171a] border-l border-[#25272e] p-5 flex flex-col items-center justify-center text-center text-xs text-zinc-500 shrink-0">
        Wähle ein Bild in der Galerie aus, um Tags, KI-Vorschläge, OCR-Text,
        Farbpalette und Dateinamen-Vorschau zu sehen.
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
      ...detail.confirmedTags.map((t) => t.name),
      ...detail.searchableSuggestions.map((t) => t.name),
    ];
    navigator.clipboard.writeText(names.join(", "));
    onToast(`${names.length} Tags in die Zwischenablage kopiert`);
  };

  const handleSingleRename = async () => {
    try {
      const res = await api.applyBatchRename([detail.id], renameOptions);
      if (res.renamedCount > 0) {
        onToast(`Umbenannt zu ${res.items[0]?.newName}`);
        onImageRenamed(detail.id);
      } else {
        onToast("Dateiname entspricht bereits dem Schema");
      }
    } catch (err) {
      onToast(`Fehler beim Umbenennen: ${String(err)}`);
    }
  };

  const handleSingleUndo = async () => {
    try {
      const oldName = await api.undoSingleRename(detail.id);
      if (oldName) {
        onToast(`Wiederhergestellt: ${oldName}`);
        onImageRenamed(detail.id);
      }
    } catch (err) {
      onToast(`Undo fehlgeschlagen: ${String(err)}`);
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

  return (
    <aside className="w-84 bg-[#16171a] border-l border-[#25272e] flex flex-col h-full shrink-0 overflow-y-auto text-xs">
      {/* 1. Confirmed Tags & Notes (Top block matching Refern) */}
      <div className="p-3.5 border-b border-[#23252d] space-y-2.5">
        <div className="flex items-center justify-between">
          <button
            type="button"
            onClick={() => setAddingTag(!addingTag)}
            className="inline-flex items-center gap-1.5 text-xs font-medium text-zinc-200 hover:text-white cursor-pointer"
          >
            <Plus className="w-3.5 h-3.5 text-indigo-400" />
            Tags bearbeiten ({detail.confirmedTags.length})
          </button>
          <button
            type="button"
            onClick={handleCopyAllTags}
            title="Alle Tags kopieren"
            className="p-1 rounded hover:bg-[#242730] text-zinc-400 hover:text-zinc-200 cursor-pointer"
          >
            <Copy className="w-3.5 h-3.5" />
          </button>
        </div>

        {/* Confirmed Tag Pills */}
        {detail.confirmedTags.length > 0 && (
          <div className="flex flex-wrap gap-1.5">
            {detail.confirmedTags.map((t) => (
              <span
                key={t.id}
                className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-indigo-500/20 border border-indigo-400/35 text-indigo-100 text-[11px] font-mono"
              >
                <button
                  type="button"
                  onClick={() => onClickTagSearch(t.name)}
                  className="hover:underline cursor-pointer"
                >
                  {t.name}
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    const u = await api.removeImageTag(detail.id, t.id);
                    onDetailUpdated(u);
                  }}
                  title="Tag entfernen"
                  className="text-indigo-300/70 hover:text-white cursor-pointer"
                >
                  <X className="w-3 h-3" />
                </button>
              </span>
            ))}
          </div>
        )}

        {/* Inline Add Tag Input */}
        {addingTag && (
          <div className="relative">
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
                placeholder="snake_case Tag eingeben..."
                className="flex-1 bg-[#1e2027] border border-[#2f3340] rounded px-2 py-1 text-xs text-zinc-100 font-mono focus:outline-none focus:border-indigo-500"
              />
              <button
                type="submit"
                className="px-2 py-1 rounded bg-indigo-600 hover:bg-indigo-500 text-white text-xs cursor-pointer"
              >
                +
              </button>
            </form>
            {tagAutosuggest.length > 0 && (
              <div className="mt-1 bg-[#1e2028] border border-[#2f3340] rounded shadow-xl py-0.5">
                {tagAutosuggest.map((s) => (
                  <button
                    key={s.name}
                    type="button"
                    onClick={() => handleAddTag(s.name)}
                    className="w-full px-2 py-1 text-left text-[11px] font-mono text-zinc-200 hover:bg-[#2a2e39] flex justify-between cursor-pointer"
                  >
                    <span>{s.name}</span>
                    <span className="text-zinc-500">{s.count}</span>
                  </button>
                ))}
              </div>
            )}
          </div>
        )}

        {/* Notes Input */}
        <textarea
          rows={2}
          value={notes}
          onChange={(e) => setNotes(e.target.value)}
          onBlur={() => saveMeta()}
          placeholder="Notizen hinzufügen..."
          className="w-full bg-transparent hover:bg-[#1b1d23] focus:bg-[#1b1d23] border border-transparent focus:border-[#2d313d] rounded-md px-2 py-1.5 text-xs text-zinc-200 placeholder:text-zinc-500 resize-none focus:outline-none transition-colors"
        />
      </div>

      {/* 2. VORSCHLÄGE (Exact Refern 2-tier AI Suggestions) */}
      <div className="p-3.5 border-b border-[#23252d] space-y-3">
        <div className="text-[10px] font-semibold uppercase tracking-wider text-zinc-500">
          Vorschläge
        </div>

        {/* Tier 1: Durchsuchbare Vorschläge */}
        <div className="space-y-1.5">
          <div className="text-[11px] text-zinc-400 flex items-center justify-between">
            <span>Durchsuchbare Vorschläge</span>
            <span className="text-[10px] text-zinc-500">
              {detail.searchableSuggestions.length}
            </span>
          </div>

          {detail.searchableSuggestions.length === 0 ? (
            <div className="text-[11px] text-zinc-600 italic">
              {detail.tagStatus === "pending" ||
              detail.tagStatus === "processing"
                ? "KI-Analyse läuft..."
                : "Keine Vorschläge vorhanden."}
            </div>
          ) : (
            <div className="flex flex-wrap gap-1.5">
              {detail.searchableSuggestions.map((t) => (
                <span
                  key={t.id}
                  title={`${t.source} • ${Math.round(t.confidence * 100)}%`}
                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-[#1f2637] border border-[#2f3b56] text-[#c6d4f7] text-[11px] font-mono"
                >
                  <button
                    type="button"
                    onClick={() => onClickTagSearch(t.name)}
                    className="hover:text-white cursor-pointer"
                  >
                    {t.name}
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      const u = await api.promoteSuggestionTag(detail.id, t.id);
                      onDetailUpdated(u);
                    }}
                    title="Zu festen Tags hochstufen (+)"
                    className="text-sky-300/70 hover:text-emerald-300 font-bold px-0.5 cursor-pointer"
                  >
                    +
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      const u = await api.dismissSuggestionTag(detail.id, t.id);
                      onDetailUpdated(u);
                    }}
                    title="Vorschlag verwerfen (×)"
                    className="text-zinc-400 hover:text-rose-400 cursor-pointer"
                  >
                    ×
                  </button>
                </span>
              ))}
            </div>
          )}
        </div>

        {/* Tier 2: Unsicherere Ideen (nicht in der Suche) */}
        {detail.uncertainIdeas.length > 0 && (
          <div className="space-y-1.5 pt-1">
            <div className="text-[11px] text-zinc-500">
              Unsicherere Ideen (nicht in der Suche)
            </div>
            <div className="flex flex-wrap gap-1.5">
              {detail.uncertainIdeas.map((t) => (
                <span
                  key={t.id}
                  title={`${t.source} • ${Math.round(t.confidence * 100)}%`}
                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-[#1d1e23] border border-[#292b33] text-zinc-400 text-[11px] font-mono"
                >
                  <span>{t.name}</span>
                  <button
                    type="button"
                    onClick={async () => {
                      const u = await api.promoteSuggestionTag(detail.id, t.id);
                      onDetailUpdated(u);
                    }}
                    title="Als festen Tag übernehmen (+)"
                    className="text-zinc-400 hover:text-emerald-300 font-bold px-0.5 cursor-pointer"
                  >
                    +
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      const u = await api.dismissSuggestionTag(detail.id, t.id);
                      onDetailUpdated(u);
                    }}
                    title="Idee verwerfen (×)"
                    className="text-zinc-500 hover:text-rose-400 cursor-pointer"
                  >
                    ×
                  </button>
                </span>
              ))}
            </div>
          </div>
        )}
      </div>

      {/* 3. AUTOMATISCHES TAGGING (Refern Action Section) */}
      <div className="p-3.5 border-b border-[#23252d] space-y-1.5">
        <div className="text-[10px] font-semibold uppercase tracking-wider text-zinc-500 mb-2">
          Automatisches Tagging
        </div>

        <button
          type="button"
          disabled={detail.searchableSuggestions.length === 0}
          onClick={async () => {
            const u = await api.promoteAllSuggestions(detail.id);
            onDetailUpdated(u);
            onToast("Durchsuchbare Vorschläge zu Tags hochgestuft");
          }}
          className="w-full py-1.5 px-2 rounded hover:bg-[#22242c] text-left text-zinc-300 disabled:opacity-40 flex items-center gap-2 cursor-pointer"
        >
          <ArrowUpCircle className="w-3.5 h-3.5 text-indigo-400 shrink-0" />
          <span>Labels zu Tags hochstufen...</span>
        </button>

        <button
          type="button"
          onClick={async () => {
            await api.requeueImages([detail.id]);
            onToast("Bild zur KI-Analyse eingereiht");
          }}
          className="w-full py-1.5 px-2 rounded hover:bg-[#22242c] text-left text-zinc-300 flex items-center gap-2 cursor-pointer"
        >
          <RefreshCw className="w-3.5 h-3.5 text-sky-400 shrink-0" />
          <span>Bild neu analysieren (ONNX)</span>
        </button>

        <button
          type="button"
          onClick={async () => {
            const u = await api.clearAutoTags(detail.id);
            onDetailUpdated(u);
            onToast("Automatische Tag-Vorschläge gelöscht");
          }}
          className="w-full py-1.5 px-2 rounded hover:bg-[#22242c] text-left text-zinc-400 hover:text-rose-300 flex items-center gap-2 cursor-pointer"
        >
          <Trash2 className="w-3.5 h-3.5 shrink-0" />
          <span>Ergebnisse des automatischen Taggings löschen</span>
        </button>

        {detail.tagError && (
          <div className="mt-1 p-2 rounded bg-rose-950/40 border border-rose-500/30 text-[11px] text-rose-300">
            {detail.tagError}
          </div>
        )}
      </div>

      {/* 4. ERKANNTER TEXT (PP-OCRv6s) mit Einzel- & Komplett-Löschfunktion */}
      {(detail.ocrFullText || detail.ocrBlocks.length > 0) && (
        <div className="p-3.5 border-b border-[#23252d] space-y-2">
          <div className="flex items-center justify-between">
            <span className="text-[10px] font-semibold uppercase tracking-wider text-zinc-500">
              Erkannter Text (OCR)
            </span>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => {
                  navigator.clipboard.writeText(detail.ocrFullText);
                  onToast("OCR-Text kopiert");
                }}
                className="text-[11px] text-sky-400 hover:text-sky-300 flex items-center gap-1 cursor-pointer"
              >
                <Copy className="w-3 h-3" />
                Kopieren
              </button>
              <button
                type="button"
                onClick={async () => {
                  const u = await api.clearImageOcr(detail.id);
                  onDetailUpdated(u);
                  onToast("OCR-Text für dieses Bild entfernt");
                }}
                title="Kompletten erkannten OCR-Text dieses Bildes löschen"
                className="text-[11px] text-rose-400 hover:text-rose-300 flex items-center gap-1 cursor-pointer"
              >
                <Trash2 className="w-3 h-3" />
                OCR löschen
              </button>
            </div>
          </div>

          {detail.ocrBlocks.length > 0 ? (
            <div className="space-y-1 max-h-36 overflow-y-auto pr-0.5">
              {detail.ocrBlocks.map((block) => (
                <div
                  key={block.id}
                  className="group flex items-start justify-between gap-1.5 px-2 py-1 rounded bg-[#121317] border border-[#242730] text-[11px] text-zinc-300"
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
                    title="Diese einzelne OCR-Zeile entfernen"
                    className="text-zinc-500 hover:text-rose-400 shrink-0 cursor-pointer pt-0.5"
                  >
                    <X className="w-3 h-3" />
                  </button>
                </div>
              ))}
            </div>
          ) : (
            <div className="p-2 rounded-md bg-[#121317] border border-[#242730] text-[11px] text-zinc-300 whitespace-pre-wrap max-h-32 overflow-y-auto select-text leading-relaxed">
              {detail.ocrFullText}
            </div>
          )}
        </div>
      )}

      {/* 5. DATEINAME & BOORU-UMBENENNUNG */}
      <div className="p-3.5 border-b border-[#23252d] space-y-2">
        <div className="text-[10px] font-semibold uppercase tracking-wider text-zinc-500">
          Dateiname & Umbenennen
        </div>
        <div className="text-[11px] text-zinc-400 break-all font-mono">
          Aktuell: <span className="text-zinc-200">{detail.fileName}</span>
        </div>
        {renamePreview && !renamePreview.unchanged && (
          <div className="p-2 rounded bg-[#131620] border border-indigo-500/25 text-[11px] font-mono text-indigo-200 break-all">
            Neu: {renamePreview.newName}
          </div>
        )}
        <div className="flex items-center gap-1.5 pt-0.5">
          <button
            type="button"
            disabled={!renamePreview || renamePreview.unchanged}
            onClick={handleSingleRename}
            className="flex-1 py-1.5 px-2.5 rounded-md bg-indigo-600 hover:bg-indigo-500 disabled:bg-[#23252e] disabled:text-zinc-500 text-white text-xs font-medium flex items-center justify-center gap-1.5 transition-colors cursor-pointer"
          >
            <FileEdit className="w-3.5 h-3.5" />
            Umbenennen
          </button>

          {detail.lastRename && (
            <button
              type="button"
              onClick={handleSingleUndo}
              title={`Rückgängig zu ${detail.lastRename.oldPath
                .split(/[\\/]/)
                .pop()}`}
              className="py-1.5 px-2.5 rounded-md bg-[#22252e] hover:bg-[#2c303c] text-zinc-200 text-xs flex items-center gap-1 cursor-pointer"
            >
              <Undo2 className="w-3.5 h-3.5 text-amber-400" />
              Undo
            </button>
          )}
        </div>
      </div>

      {/* 6. QUELLENANGABE (Refern Attribution Section) */}
      <div className="p-3.5 border-b border-[#23252d] space-y-2">
        <div className="text-[10px] font-semibold uppercase tracking-wider text-zinc-500">
          Quellenangabe
        </div>
        <input
          type="text"
          value={creator}
          onChange={(e) => setCreator(e.target.value)}
          onBlur={() => saveMeta()}
          placeholder="+ Urheber hinzufügen"
          className="w-full bg-[#1b1d23] border border-[#272a34] rounded px-2 py-1 text-xs text-zinc-200 placeholder:text-zinc-500 focus:outline-none focus:border-indigo-500/60"
        />
        <input
          type="text"
          value={sourceName}
          onChange={(e) => setSourceName(e.target.value)}
          onBlur={() => saveMeta()}
          placeholder="Quellenname..."
          className="w-full bg-[#1b1d23] border border-[#272a34] rounded px-2 py-1 text-xs text-zinc-200 placeholder:text-zinc-500 focus:outline-none focus:border-indigo-500/60"
        />
        <div className="flex items-center gap-1">
          <input
            type="text"
            value={sourceUrl}
            onChange={(e) => setSourceUrl(e.target.value)}
            onBlur={() => saveMeta()}
            placeholder="https://..."
            className="flex-1 bg-[#1b1d23] border border-[#272a34] rounded px-2 py-1 text-xs text-zinc-200 placeholder:text-zinc-500 focus:outline-none focus:border-indigo-500/60"
          />
          {sourceUrl.startsWith("http") && (
            <button
              type="button"
              onClick={() => openUrl(sourceUrl)}
              title="Link öffnen"
              className="p-1.5 rounded bg-[#22252e] hover:bg-[#2d313d] text-zinc-300 cursor-pointer"
            >
              <ExternalLink className="w-3.5 h-3.5" />
            </button>
          )}
        </div>
      </div>

      {/* 7. BILD (Dominant Color Palette Swatches + Dimensions + Rating) */}
      <div className="p-3.5 space-y-2.5">
        <div className="text-[10px] font-semibold uppercase tracking-wider text-zinc-500">
          Bild
        </div>

        {/* 5 Dominant Color Palette Swatches */}
        {detail.dominantColors.length > 0 && (
          <div className="flex items-center gap-1.5">
            {detail.dominantColors.map((hex, i) => (
              <button
                key={`${hex}-${i}`}
                type="button"
                onClick={() => {
                  navigator.clipboard.writeText(hex);
                  onToast(`Farbe kopiert: ${hex}`);
                }}
                title={`${hex} kopieren`}
                style={{ backgroundColor: hex }}
                className="w-9 h-7 rounded-md border border-white/10 hover:scale-105 transition-transform cursor-pointer shadow"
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
          <span className="text-[11px] text-zinc-500">Rating:</span>
          <select
            value={rating}
            onChange={(e) => {
              setRating(e.target.value);
              saveMeta(e.target.value);
            }}
            className="bg-[#1c1e25] border border-[#2a2d37] rounded px-2 py-1 text-[11px] text-zinc-200 focus:outline-none cursor-pointer"
          >
            <option value="general">General (SFW)</option>
            <option value="sensitive">Sensitive</option>
            <option value="questionable">Questionable (NSFW)</option>
            <option value="explicit">Explicit (Hentai/NSFW)</option>
          </select>
        </div>

        <button
          type="button"
          onClick={handleRevealInExplorer}
          className="w-full py-1.5 px-2.5 rounded-md bg-[#1f2129] hover:bg-[#282b36] border border-[#2c2f3b] text-zinc-300 text-xs flex items-center justify-center gap-1.5 cursor-pointer"
        >
          <FolderOpen className="w-3.5 h-3.5 text-amber-400/80" />
          Im Explorer öffnen
        </button>
      </div>
    </aside>
  );
};
