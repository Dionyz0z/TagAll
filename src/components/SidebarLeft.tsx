import React, { useState } from "react";
import {
  Bookmark,
  Clock,
  Cpu,
  FileText,
  Flame,
  FolderOpen,
  FolderPlus,
  Images,
  Loader2,
  Play,
  RefreshCw,
  Settings2,
  Square,
  Tag,
  Trash2,
  X,
} from "lucide-react";
import { useI18n } from "../i18n";
import type {
  FolderRecord,
  FolderScanProgressEvent,
  QueueStats,
  SmartView,
  TagCount,
} from "../types/models";

interface SidebarLeftProps {
  width?: number;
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
  onUnloadVram: () => void;
  onFilterFailed?: () => void;
  isFilteringFailed?: boolean;
  scanProgress?: FolderScanProgressEvent | null;
}

export const SidebarLeft: React.FC<SidebarLeftProps> = ({
  width = 256,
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
  onUnloadVram,
  onFilterFailed,
  isFilteringFailed = false,
  scanProgress,
}) => {
  const { t } = useI18n();
  const [expandedFolderId, setExpandedFolderId] = useState<number | null>(null);
  const [tagFilter, setTagFilter] = useState("");

  const renderSmartIcon = (icon: string) => {
    switch (icon) {
      case "file-text":
        return <FileText className="w-4 h-4 text-sky-400/90 shrink-0" />;
      case "flame":
        return <Flame className="w-4 h-4 text-rose-400/90 shrink-0" />;
      case "clock":
        return <Clock className="w-4 h-4 text-amber-400/90 shrink-0" />;
      default:
        return <Bookmark className="w-4 h-4 text-indigo-400/90 shrink-0" />;
    }
  };

  const getSmartViewLabel = (sv: SmartView) => {
    if (sv.sortOrder < 10) {
      if (sv.icon === "clock") return t("views.untagged");
      if (sv.icon === "file-text") return t("views.ocr");
      if (sv.icon === "flame") return t("views.nsfw");
    }
    return sv.name;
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
    ? topTags.filter((tg) =>
        tg.name.toLowerCase().includes(tagFilter.trim().toLowerCase())
      )
    : topTags;

  const statsTotal =
    queueStats.untagged +
    queueStats.pending +
    queueStats.processing +
    queueStats.done +
    queueStats.error;
  const folderSum = folders.reduce((acc, f) => acc + f.imageCount, 0);
  const totalImages = statsTotal > 0 ? statsTotal : folderSum;
  const busyCount = queueStats.pending + queueStats.processing;
  const actionableCount = queueStats.untagged + queueStats.error;
  const scanPct =
    scanProgress && scanProgress.total > 0
      ? Math.min(
          100,
          Math.round((scanProgress.processed / scanProgress.total) * 100)
        )
      : null;

  return (
    <aside
      style={{ width: `${width}px` }}
      className="bg-[#17171a] border-r border-white/[0.06] flex flex-col h-full shrink-0 select-none"
    >
      {/* Main Flex Column: Views -> Spacious Folders -> Extended Tags List */}
      <div className="flex-1 min-h-0 flex flex-col px-2.5 py-3.5 overflow-y-auto">
        {/* All Images + Smart Views */}
        <div className="shrink-0">
          <div className="px-3 mb-2 text-[11px] font-medium uppercase tracking-wider text-zinc-500">
            {t("sidebar.views")}
          </div>
          <button
            type="button"
            onClick={onResetAllFilters}
            className={`w-full h-9 px-3 rounded-lg text-[13px] flex items-center justify-between gap-3 transition-colors cursor-pointer ${
              activeFolderId === null && activeSmartViewId === null
                ? "bg-white/[0.07] text-white font-medium"
                : "text-zinc-400 hover:bg-white/[0.04] hover:text-zinc-200"
            }`}
          >
            <span className="flex items-center gap-3 truncate">
              <Images className="w-4 h-4 text-indigo-400 shrink-0" />
              {t("sidebar.allImages")}
            </span>
            <span className="text-[11px] text-zinc-500">{totalImages}</span>
          </button>

          <div className="mt-0.5 space-y-0.5">
            {smartViews.map((sv) => (
              <div
                key={sv.id}
                onClick={() => onSelectSmartView(sv)}
                className={`group h-9 px-3 rounded-lg text-[13px] flex items-center justify-between gap-3 transition-colors cursor-pointer ${
                  activeSmartViewId === sv.id
                    ? "bg-white/[0.07] text-white font-medium"
                    : "text-zinc-400 hover:bg-white/[0.04] hover:text-zinc-200"
                }`}
              >
                <span className="flex items-center gap-3 truncate">
                  {renderSmartIcon(sv.icon)}
                  <span className="truncate">{getSmartViewLabel(sv)}</span>
                </span>
                {sv.sortOrder >= 10 && (
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onDeleteSmartView(sv.id);
                    }}
                    title={t("sidebar.deleteSmartView")}
                    className="opacity-0 group-hover:opacity-100 text-zinc-500 hover:text-rose-400 cursor-pointer"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                )}
              </div>
            ))}
          </div>
        </div>

        {/* Watched In-Place Folders (given generous dedicated height above Tags) */}
        <div className="mt-5 shrink-0">
          <div className="px-3 mb-2 flex items-center justify-between">
            <span className="text-[11px] font-medium uppercase tracking-wider text-zinc-500">
              {t("sidebar.folders")}
            </span>
            <button
              type="button"
              onClick={onAddFolder}
              disabled={Boolean(scanProgress)}
              title={t("sidebar.addFolder")}
              className="text-zinc-400 hover:text-zinc-100 disabled:opacity-40 cursor-pointer p-1 rounded-md hover:bg-white/[0.06]"
            >
              {scanProgress ? (
                <Loader2 className="w-4 h-4 text-indigo-400 animate-spin" />
              ) : (
                <FolderPlus className="w-4 h-4" />
              )}
            </button>
          </div>

          {scanProgress && (
            <div className="mx-1 mb-2 px-2.5 py-2 rounded-lg bg-indigo-500/10 border border-indigo-500/20 space-y-1.5">
              <div className="flex items-center justify-between gap-2 text-[11px]">
                <span className="flex items-center gap-1.5 text-indigo-200 font-medium truncate">
                  <Loader2 className="w-3 h-3 text-indigo-400 animate-spin shrink-0" />
                  <span className="truncate">{scanProgress.folderName}</span>
                </span>
                <span className="text-[10px] font-mono text-indigo-300 shrink-0">
                  {scanProgress.total > 0
                    ? `${scanProgress.processed}/${scanProgress.total}`
                    : "..."}
                </span>
              </div>
              <div className="h-1 w-full rounded-full bg-white/[0.08] overflow-hidden">
                <div
                  className={`h-full rounded-full bg-indigo-400 transition-all duration-150 ${
                    scanPct === null ? "w-1/3 animate-pulse" : ""
                  }`}
                  style={scanPct !== null ? { width: `${scanPct}%` } : undefined}
                />
              </div>
            </div>
          )}

          <div className="min-h-[156px] max-h-[272px] overflow-y-auto pr-0.5">
            {folders.length === 0 ? (
              <button
                type="button"
                onClick={onAddFolder}
                disabled={Boolean(scanProgress)}
                className="w-full py-4 px-3 rounded-lg border border-dashed border-white/[0.12] hover:border-indigo-400/50 text-xs text-zinc-400 hover:text-zinc-200 flex flex-col items-center gap-1.5 transition-colors cursor-pointer"
              >
                <FolderPlus className="w-4 h-4 text-indigo-400" />
                <span>{t("sidebar.linkFolder")}</span>
              </button>
            ) : (
              <div className="space-y-0.5">
                {folders.map((f) => {
                  const shortName =
                    f.path.split(/[\\/]/).filter(Boolean).pop() || f.path;
                  const isSelected = activeFolderId === f.id;
                  const isExpanded = expandedFolderId === f.id;

                  return (
                    <div key={f.id} className="rounded-lg">
                      <div
                        onClick={() => onSelectFolder(isSelected ? null : f.id)}
                        title={f.path}
                        className={`group h-9 px-3 rounded-lg text-[13px] flex items-center justify-between gap-2 cursor-pointer transition-colors ${
                          isSelected
                            ? "bg-white/[0.07] text-white font-medium"
                            : "text-zinc-300 hover:bg-white/[0.04]"
                        }`}
                      >
                        <span className="flex items-center gap-3 truncate">
                          <FolderOpen className="w-4 h-4 text-amber-400/80 shrink-0" />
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
                            title={t("sidebar.rescanFolder")}
                            className="hidden group-hover:inline-flex p-1 rounded text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.08] cursor-pointer"
                          >
                            <RefreshCw className="w-3.5 h-3.5" />
                          </button>
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              setExpandedFolderId(isExpanded ? null : f.id);
                            }}
                            title={t("sidebar.folderSettings")}
                            className="hidden group-hover:inline-flex p-1 rounded text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.08] cursor-pointer"
                          >
                            <Settings2 className="w-3.5 h-3.5" />
                          </button>
                        </span>
                      </div>

                      {isExpanded && (
                        <div className="mx-1 mt-1 mb-2 px-3 py-2.5 rounded-lg bg-[#111113] space-y-2 text-[11px] text-zinc-400">
                          <div className="truncate text-[10px] text-zinc-500 font-mono">
                            {f.path}
                          </div>
                          <label className="flex items-center justify-between cursor-pointer">
                            <span>{t("sidebar.autoTagOnNew")}</span>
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
                            <span>{t("sidebar.autoRenameAfterScan")}</span>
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
                              {t("sidebar.removeFolder")}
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
        </div>

        {/* Popular Tags Browser (pushed lower & stretches down to the bottom bar) */}
        <div className="mt-3 pt-3.5 border-t border-white/[0.05] flex-1 min-h-[220px] flex flex-col">
          <div className="px-3 mb-2 flex items-center justify-between shrink-0">
            <span className="text-[11px] font-medium uppercase tracking-wider text-zinc-500 flex items-center gap-1.5">
              <Tag className="w-3 h-3" />
              {t("sidebar.tags")} ({topTags.length})
            </span>
          </div>
          {topTags.length > 8 && (
            <div className="px-2 mb-2 shrink-0">
              <input
                type="text"
                value={tagFilter}
                onChange={(e) => setTagFilter(e.target.value)}
                placeholder={t("sidebar.filterTags")}
                className="w-full bg-white/[0.04] rounded-lg px-2.5 py-1.5 text-[12px] text-zinc-200 placeholder:text-zinc-500 focus:outline-none focus:bg-white/[0.07]"
              />
            </div>
          )}
          <div className="flex-1 min-h-0 space-y-0.5 overflow-y-auto pr-0.5">
            {visibleTags.slice(0, 80).map((tg) => {
              const active = requiredTags.includes(tg.name);
              return (
                <button
                  key={tg.name}
                  type="button"
                  onClick={() => onToggleTagFilter(tg.name)}
                  className={`w-full px-3 py-1.5 rounded-lg text-[12px] flex items-center justify-between transition-colors cursor-pointer ${
                    active
                      ? "bg-indigo-500/20 text-indigo-100 font-medium"
                      : "text-zinc-400 hover:bg-white/[0.04] hover:text-zinc-200"
                  }`}
                >
                  <span className="flex items-center gap-2 truncate font-mono">
                    <span
                      className={`w-1.5 h-1.5 rounded-full shrink-0 ${getCategoryDot(
                        tg.category
                      )}`}
                    />
                    <span className="truncate">{tg.name}</span>
                  </span>
                  <span className="text-[11px] text-zinc-500 ml-1">
                    {tg.count}
                  </span>
                </button>
              );
            })}
            {topTags.length === 0 && (
              <div className="px-3 py-2 text-[12px] text-zinc-500">
                {t("sidebar.noTags")}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Bottom Manual Tagger Worker Status + Quick Free VRAM Button */}
      <div className="p-3 border-t border-white/[0.06] bg-[#141416] text-xs space-y-1.5 shrink-0">
        <div className="flex items-center justify-between gap-1.5">
          <div className="flex items-center gap-1.5 min-w-0">
            <span className="text-[12px] font-medium text-zinc-300 flex items-center gap-1.5 truncate">
              <span
                className={`w-2 h-2 rounded-full shrink-0 ${
                  busyCount > 0
                    ? "bg-indigo-400 animate-pulse"
                    : "bg-emerald-400"
                }`}
              />
              <span className="truncate">
                {busyCount > 0
                  ? t("sidebar.taggingProgress", { count: busyCount })
                  : t("sidebar.manualTagging")}
              </span>
            </span>

            {busyCount === 0 && (
              <button
                type="button"
                onClick={onUnloadVram}
                title={t("sidebar.freeVramTitle")}
                className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-white/[0.06] hover:bg-white/[0.12] border border-white/[0.07] text-[10px] font-medium text-zinc-300 hover:text-white transition-colors cursor-pointer shrink-0"
              >
                <Cpu className="w-2.5 h-2.5 text-indigo-300" />
                {t("sidebar.freeVram")}
              </button>
            )}
          </div>

          {busyCount > 0 ? (
            <button
              type="button"
              onClick={onCancelQueue}
              title={t("sidebar.stopQueue")}
              className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-rose-500/20 hover:bg-rose-500/30 text-rose-300 text-[11px] font-medium cursor-pointer shrink-0"
            >
              <Square className="w-2.5 h-2.5 fill-current" />
              {t("sidebar.stop")}
            </button>
          ) : (
            actionableCount > 0 && (
              <button
                type="button"
                onClick={onQueueUntagged}
                title={t("sidebar.tagAllTitle", {
                  count: actionableCount,
                })}
                className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-white/[0.07] hover:bg-white/[0.12] text-zinc-200 text-[11px] font-medium cursor-pointer shrink-0"
              >
                <Play className="w-2.5 h-2.5 text-emerald-400" />
                {queueStats.untagged > 0
                  ? t("sidebar.tagAll", { count: actionableCount })
                  : t("sidebar.retryFailed", { count: queueStats.error })}
              </button>
            )
          )}
        </div>
        <div className="flex items-center justify-between gap-1 text-[11px] text-zinc-500">
          <span className="truncate">{activeProvider}</span>
          <span className="flex items-center gap-1 shrink-0">
            <span>
              {t("sidebar.queueStats", {
                done: queueStats.done,
                untagged: queueStats.untagged,
              })}
            </span>
            {queueStats.error > 0 && (
              <>
                <span>·</span>
                <button
                  type="button"
                  onClick={onFilterFailed}
                  title={t("sidebar.failedStatsTitle")}
                  className={`cursor-pointer transition-colors ${
                    isFilteringFailed
                      ? "text-rose-300 font-medium underline"
                      : "text-rose-400/90 hover:text-rose-300"
                  }`}
                >
                  {t("sidebar.failedStats", { count: queueStats.error })}
                </button>
              </>
            )}
          </span>
        </div>
      </div>
    </aside>
  );
};
