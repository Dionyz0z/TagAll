import React, { useState } from "react";
import {
  Bookmark,
  Clock,
  FileText,
  Flame,
  FolderOpen,
  FolderPlus,
  Images,
  Play,
  RefreshCw,
  Settings2,
  Square,
  Tag,
  Trash2,
  X,
} from "lucide-react";
import type {
  FolderRecord,
  QueueStats,
  SmartView,
  TagCount,
} from "../types/models";

interface SidebarLeftProps {
  folders: FolderRecord[];
  activeFolderId: number | null;
  onSelectFolder: (folderId: number | null) => void;
  onAddFolder: () => void;
  onRescanFolder: (folderId: number) => void;
  onRemoveFolder: (folderId: number) => void;
  onUpdateFolder: (
    folderId: number,
    autoTag: boolean,
    autoRename: boolean,
    renameTemplate: string
  ) => void;
  smartViews: SmartView[];
  activeSmartViewId: number | null;
  onSelectSmartView: (view: SmartView) => void;
  onDeleteSmartView: (viewId: number) => void;
  onResetAllFilters: () => void;
  topTags: TagCount[];
  requiredTags: string[];
  onToggleTagFilter: (tag: string) => void;
  queueStats: QueueStats;
  activeProvider: string;
  onQueueUntagged: () => void;
  onCancelQueue: () => void;
}

export const SidebarLeft: React.FC<SidebarLeftProps> = ({
  folders,
  activeFolderId,
  onSelectFolder,
  onAddFolder,
  onRescanFolder,
  onRemoveFolder,
  onUpdateFolder,
  smartViews,
  activeSmartViewId,
  onSelectSmartView,
  onDeleteSmartView,
  onResetAllFilters,
  topTags,
  requiredTags,
  onToggleTagFilter,
  queueStats,
  activeProvider,
  onQueueUntagged,
  onCancelQueue,
}) => {
  const [expandedFolderId, setExpandedFolderId] = useState<number | null>(null);
  const [tagFilter, setTagFilter] = useState("");

  const renderSmartIcon = (icon: string) => {
    switch (icon) {
      case "file-text":
        return <FileText className="w-3.5 h-3.5 text-sky-400 shrink-0" />;
      case "flame":
        return <Flame className="w-3.5 h-3.5 text-rose-400 shrink-0" />;
      case "clock":
        return <Clock className="w-3.5 h-3.5 text-amber-400 shrink-0" />;
      default:
        return <Bookmark className="w-3.5 h-3.5 text-indigo-400 shrink-0" />;
    }
  };

  const getCategoryDot = (cat: string) => {
    switch (cat) {
      case "character":
        return "bg-emerald-400";
      case "copyright":
        return "bg-purple-400";
      case "artist":
        return "bg-amber-400";
      case "rating":
        return "bg-rose-400";
      case "meta":
        return "bg-zinc-500";
      default:
        return "bg-sky-400";
    }
  };

  const visibleTags = tagFilter.trim()
    ? topTags.filter((t) =>
        t.name.toLowerCase().includes(tagFilter.trim().toLowerCase())
      )
    : topTags;

  const totalImages = folders.reduce((acc, f) => acc + f.imageCount, 0);
  const busyCount = queueStats.pending + queueStats.processing;

  return (
    <aside className="w-64 bg-[#16171a] border-r border-[#25272e] flex flex-col h-full shrink-0 select-none">
      {/* Brand Title */}
      <div className="h-13 px-4 border-b border-[#25272e] flex items-center justify-between shrink-0">
        <div className="flex items-center gap-2">
          <div className="w-6 h-6 rounded-md bg-indigo-500/20 border border-indigo-400/40 flex items-center justify-center text-indigo-300 font-bold text-xs">
            #
          </div>
          <span className="font-semibold text-sm tracking-tight text-zinc-100">
            TagAll
          </span>
        </div>
        <span className="text-[10px] px-1.5 py-0.5 rounded bg-[#23252d] text-zinc-400 font-mono">
          ONNX
        </span>
      </div>

      {/* Scrollable Sections */}
      <div className="flex-1 overflow-y-auto px-2.5 py-3 space-y-5">
        {/* All Images + Smart Views */}
        <div>
          <div className="px-2 mb-1.5 text-[10px] font-semibold uppercase tracking-wider text-zinc-500">
            Ansichten & Smart Views
          </div>
          <button
            type="button"
            onClick={onResetAllFilters}
            className={`w-full px-2.5 py-1.5 rounded-md text-xs flex items-center justify-between transition-colors cursor-pointer ${
              activeFolderId === null && activeSmartViewId === null
                ? "bg-[#252832] text-white font-medium"
                : "text-zinc-400 hover:bg-[#1e2027] hover:text-zinc-200"
            }`}
          >
            <span className="flex items-center gap-2 truncate">
              <Images className="w-3.5 h-3.5 text-indigo-400 shrink-0" />
              Alle Bilder
            </span>
            <span className="text-[11px] text-zinc-500">{totalImages}</span>
          </button>

          <div className="mt-1 space-y-0.5">
            {smartViews.map((sv) => (
              <div
                key={sv.id}
                className={`group px-2.5 py-1.5 rounded-md text-xs flex items-center justify-between transition-colors cursor-pointer ${
                  activeSmartViewId === sv.id
                    ? "bg-[#252832] text-white font-medium"
                    : "text-zinc-400 hover:bg-[#1e2027] hover:text-zinc-200"
                }`}
                onClick={() => onSelectSmartView(sv)}
              >
                <span className="flex items-center gap-2 truncate">
                  {renderSmartIcon(sv.icon)}
                  <span className="truncate">{sv.name}</span>
                </span>
                {sv.sortOrder >= 10 && (
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onDeleteSmartView(sv.id);
                    }}
                    title="Smart View löschen"
                    className="opacity-0 group-hover:opacity-100 text-zinc-500 hover:text-rose-400 cursor-pointer"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                )}
              </div>
            ))}
          </div>
        </div>

        {/* Watched In-Place Folders */}
        <div>
          <div className="px-2 mb-1.5 flex items-center justify-between">
            <span className="text-[10px] font-semibold uppercase tracking-wider text-zinc-500">
              Ordner (In-Place)
            </span>
            <button
              type="button"
              onClick={onAddFolder}
              title="Ordner zum Überwachen & Taggen hinzufügen"
              className="text-zinc-400 hover:text-indigo-300 cursor-pointer p-0.5 rounded hover:bg-[#242730]"
            >
              <FolderPlus className="w-3.5 h-3.5" />
            </button>
          </div>

          {folders.length === 0 ? (
            <button
              type="button"
              onClick={onAddFolder}
              className="w-full py-3 px-3 rounded-lg border border-dashed border-[#2e313c] hover:border-indigo-500/50 text-xs text-zinc-400 hover:text-zinc-200 flex flex-col items-center gap-1.5 transition-colors cursor-pointer"
            >
              <FolderPlus className="w-4 h-4 text-indigo-400" />
              <span>Bildordner verknüpfen...</span>
            </button>
          ) : (
            <div className="space-y-1">
              {folders.map((f) => {
                const shortName =
                  f.path.split(/[\\/]/).filter(Boolean).pop() || f.path;
                const isSelected = activeFolderId === f.id;
                const isExpanded = expandedFolderId === f.id;

                return (
                  <div
                    key={f.id}
                    className="rounded-md bg-[#1a1c21]/60 border border-transparent hover:border-[#282b34]"
                  >
                    <div
                      onClick={() =>
                        onSelectFolder(isSelected ? null : f.id)
                      }
                      title={f.path}
                      className={`group px-2.5 py-1.5 rounded-md text-xs flex items-center justify-between cursor-pointer ${
                        isSelected
                          ? "bg-[#252832] text-white font-medium"
                          : "text-zinc-300 hover:bg-[#1e2027]"
                      }`}
                    >
                      <span className="flex items-center gap-2 truncate">
                        <FolderOpen className="w-3.5 h-3.5 text-amber-400/80 shrink-0" />
                        <span className="truncate">{shortName}</span>
                      </span>
                      <span className="flex items-center gap-1 shrink-0 ml-1">
                        <span className="text-[11px] text-zinc-500 group-hover:hidden">
                          {f.imageCount}
                        </span>
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            onRescanFolder(f.id);
                          }}
                          title="Ordner neu scannen"
                          className="hidden group-hover:inline-flex p-0.5 text-zinc-400 hover:text-zinc-100 cursor-pointer"
                        >
                          <RefreshCw className="w-3 h-3" />
                        </button>
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            setExpandedFolderId(isExpanded ? null : f.id);
                          }}
                          title="Auto-Tag & Auto-Rename Einstellungen"
                          className="hidden group-hover:inline-flex p-0.5 text-zinc-400 hover:text-indigo-300 cursor-pointer"
                        >
                          <Settings2 className="w-3 h-3" />
                        </button>
                      </span>
                    </div>

                    {isExpanded && (
                      <div className="px-2.5 py-2 border-t border-[#262932] bg-[#141519] rounded-b-md space-y-2 text-[11px] text-zinc-400">
                        <div className="truncate text-[10px] text-zinc-500 font-mono">
                          {f.path}
                        </div>
                        <label className="flex items-center justify-between cursor-pointer">
                          <span>Auto-Tag bei neuen Bildern</span>
                          <input
                            type="checkbox"
                            checked={f.autoTag}
                            onChange={(e) =>
                              onUpdateFolder(
                                f.id,
                                e.target.checked,
                                f.autoRename,
                                f.renameTemplate
                              )
                            }
                            className="accent-indigo-500"
                          />
                        </label>
                        <label className="flex items-center justify-between cursor-pointer">
                          <span>Auto-Rename nach Scan</span>
                          <input
                            type="checkbox"
                            checked={f.autoRename}
                            onChange={(e) =>
                              onUpdateFolder(
                                f.id,
                                f.autoTag,
                                e.target.checked,
                                f.renameTemplate
                              )
                            }
                            className="accent-indigo-500"
                          />
                        </label>
                        <div className="flex justify-end pt-1">
                          <button
                            type="button"
                            onClick={() => onRemoveFolder(f.id)}
                            className="inline-flex items-center gap-1 text-rose-400 hover:text-rose-300 text-[11px] cursor-pointer"
                          >
                            <Trash2 className="w-3 h-3" />
                            Aus TagAll entfernen
                          </button>
                        </div>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>

        {/* Popular Tags Browser */}
        <div>
          <div className="px-2 mb-1.5 flex items-center justify-between">
            <span className="text-[10px] font-semibold uppercase tracking-wider text-zinc-500 flex items-center gap-1">
              <Tag className="w-3 h-3" />
              Tags ({topTags.length})
            </span>
          </div>
          {topTags.length > 8 && (
            <div className="px-1 mb-1.5">
              <input
                type="text"
                value={tagFilter}
                onChange={(e) => setTagFilter(e.target.value)}
                placeholder="Tags filtern..."
                className="w-full bg-[#1d1f26] border border-[#2a2d37] rounded px-2 py-1 text-[11px] text-zinc-200 placeholder:text-zinc-500 focus:outline-none focus:border-indigo-500/60"
              />
            </div>
          )}
          <div className="space-y-0.5 max-h-64 overflow-y-auto pr-0.5">
            {visibleTags.slice(0, 60).map((t) => {
              const active = requiredTags.includes(t.name);
              return (
                <button
                  key={t.name}
                  type="button"
                  onClick={() => onToggleTagFilter(t.name)}
                  className={`w-full px-2 py-1 rounded text-xs flex items-center justify-between transition-colors cursor-pointer ${
                    active
                      ? "bg-indigo-500/25 text-indigo-200 font-medium"
                      : "text-zinc-400 hover:bg-[#1f2128] hover:text-zinc-200"
                  }`}
                >
                  <span className="flex items-center gap-1.5 truncate font-mono text-[11px]">
                    <span
                      className={`w-1.5 h-1.5 rounded-full shrink-0 ${getCategoryDot(
                        t.category
                      )}`}
                    />
                    <span className="truncate">{t.name}</span>
                  </span>
                  <span className="text-[10px] text-zinc-500 ml-1">
                    {t.count}
                  </span>
                </button>
              );
            })}
            {topTags.length === 0 && (
              <div className="px-2 py-2 text-[11px] text-zinc-500">
                Noch keine Tags indexiert.
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Bottom Manual Tagger Worker Status */}
      <div className="p-3 border-t border-[#25272e] bg-[#131417] text-xs space-y-1.5 shrink-0">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[11px] font-medium text-zinc-300 flex items-center gap-1.5 truncate">
            <span
              className={`w-2 h-2 rounded-full shrink-0 ${
                busyCount > 0
                  ? "bg-indigo-400 animate-pulse"
                  : "bg-emerald-400"
              }`}
            />
            {busyCount > 0
              ? `Tagge (${busyCount} in Queue)...`
              : "Manuelles Tagging"}
          </span>

          {busyCount > 0 ? (
            <button
              type="button"
              onClick={onCancelQueue}
              title="Warteschlange sofort stoppen"
              className="inline-flex items-center gap-1 px-2 py-0.5 rounded bg-rose-500/20 hover:bg-rose-500/30 border border-rose-500/30 text-rose-300 text-[10px] font-medium cursor-pointer shrink-0"
            >
              <Square className="w-2.5 h-2.5 fill-current" />
              Stopp
            </button>
          ) : (
            (queueStats.untagged > 0 || queueStats.error > 0) && (
              <button
                type="button"
                onClick={onQueueUntagged}
                title={`Alle ${queueStats.untagged} ungetaggten Bilder jetzt analysieren`}
                className="inline-flex items-center gap-1 px-2 py-0.5 rounded bg-indigo-500/20 hover:bg-indigo-500/30 border border-indigo-500/30 text-indigo-200 text-[10px] font-medium cursor-pointer shrink-0"
              >
                <Play className="w-2.5 h-2.5" />
                Alle ({queueStats.untagged})
              </button>
            )
          )}
        </div>
        <div className="flex items-center justify-between text-[10px] text-zinc-500">
          <span>{activeProvider}</span>
          <span>
            {queueStats.done} getaggt • {queueStats.untagged} offen
          </span>
        </div>
      </div>
    </aside>
  );
};
