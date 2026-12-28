import React, { useEffect, useState } from "react";
import {
  Ban,
  Bookmark,
  Clock,
  Cpu,
  FileEdit,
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
  GpuVramInfoDto,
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
  onRenameOrMergeTag?: (
    oldName: string,
    newName: string,
    saveAsAlias: boolean
  ) => Promise<void>;
  onBlacklistTag?: (tagName: string) => Promise<void>;
  queueStats: QueueStats;
  activeProvider: string;
  gpuInfo?: GpuVramInfoDto | null;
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
  onRenameOrMergeTag,
  onBlacklistTag,
  queueStats,
  activeProvider,
  gpuInfo = null,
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
  const [tagMenu, setTagMenu] = useState<{
    x: number;
    y: number;
    tag: TagCount;
  } | null>(null);
  const [renameDialogTag, setRenameDialogTag] = useState<TagCount | null>(null);
  const [renameTargetInput, setRenameTargetInput] = useState("");
  const [rememberAsAlias, setRememberAsAlias] = useState(true);
  const [submittingRename, setSubmittingRename] = useState(false);

  useEffect(() => {
    if (!tagMenu) return;
    const close = () => setTagMenu(null);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopImmediatePropagation();
        close();
      }
    };
    window.addEventListener("mousedown", close);
    window.addEventListener("wheel", close, { passive: true });
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("wheel", close);
      window.removeEventListener("keydown", onKey, true);
    };
  }, [tagMenu]);

  useEffect(() => {
    if (!renameDialogTag) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !submittingRename) {
        e.stopImmediatePropagation();
        setRenameDialogTag(null);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [renameDialogTag, submittingRename]);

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
      case "style":
        return "bg-cyan-400";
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

  const BYTES_PER_GIB = 1024 * 1024 * 1024;
  const vramTotalGb =
    gpuInfo && gpuInfo.totalBytes > 0
      ? gpuInfo.totalBytes / BYTES_PER_GIB
      : null;
  const vramSystemGb =
    gpuInfo && vramTotalGb !== null
      ? Math.max(0, gpuInfo.systemUsedBytes / BYTES_PER_GIB)
      : null;
  const vramAppGb =
    gpuInfo && vramTotalGb !== null
      ? Math.max(0, gpuInfo.appUsedBytes / BYTES_PER_GIB)
      : null;
  const vramOtherGb =
    gpuInfo && vramTotalGb !== null
      ? Math.max(0, gpuInfo.otherAppsBytes / BYTES_PER_GIB)
      : null;
  const vramFreeGb =
    vramTotalGb !== null && vramSystemGb !== null
      ? Math.max(0, vramTotalGb - vramSystemGb)
      : null;

  const vramSystemPct =
    vramSystemGb !== null && vramTotalGb !== null && vramTotalGb > 0
      ? Math.min(100, (vramSystemGb / vramTotalGb) * 100)
      : 0;
  const vramOtherPct =
    vramOtherGb !== null && vramTotalGb !== null && vramTotalGb > 0
      ? Math.min(100, (vramOtherGb / vramTotalGb) * 100)
      : 0;
  const vramAppPct =
    vramAppGb !== null && vramTotalGb !== null && vramTotalGb > 0
      ? Math.min(Math.max(0, 100 - vramOtherPct), (vramAppGb / vramTotalGb) * 100)
      : 0;
  const vramAppBarColor =
    vramSystemPct >= 90
      ? "bg-rose-500"
      : vramSystemPct >= 75
      ? "bg-amber-400"
      : "bg-blue-400";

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
                  onContextMenu={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    const left = Math.min(e.clientX, window.innerWidth - 228);
                    const top = Math.min(e.clientY, window.innerHeight - 100);
                    setTagMenu({ x: left, y: top, tag: tg });
                  }}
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

      {/* Bottom Manual Tagger Worker Status + Live DXGI VRAM Bar & Free VRAM Button */}
      <div className="px-3 py-2.5 border-t border-white/[0.06] bg-[#141416] text-xs space-y-1.5 shrink-0">
        {/* Row 1: Worker Status + Queue/Stop Action */}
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

            {/* Fallback inline button only when DXGI GPU info is unavailable */}
            {busyCount === 0 && vramTotalGb === null && (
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

        {/* Row 2: System + TagAll Two-Color VRAM Readout + Micro-Bar + Free VRAM Button */}
        {gpuInfo &&
          vramTotalGb !== null &&
          vramSystemGb !== null &&
          vramAppGb !== null &&
          vramOtherGb !== null &&
          vramFreeGb !== null && (
            <div
              title={t("sidebar.vramTooltip", {
                gpu: gpuInfo.adapterName,
                system: vramSystemGb.toFixed(2),
                total: vramTotalGb.toFixed(2),
                app: vramAppGb.toFixed(2),
                other: vramOtherGb.toFixed(2),
                free: vramFreeGb.toFixed(2),
              })}
              className="space-y-1 pt-0.5"
            >
              <div className="flex items-center justify-between gap-1.5">
                <span className="inline-flex items-center gap-1.5 text-[11px] font-mono text-zinc-300 truncate">
                  <Cpu
                    className={`w-3 h-3 shrink-0 ${
                      vramSystemPct >= 90
                        ? "text-rose-400"
                        : vramSystemPct >= 75
                        ? "text-amber-400"
                        : "text-blue-400"
                    }`}
                  />
                  <span className="truncate">
                    {t("sidebar.vramReadout", {
                      used: vramSystemGb.toFixed(1),
                      total: vramTotalGb.toFixed(1),
                    })}
                  </span>
                </span>

                {busyCount === 0 && (
                  <button
                    type="button"
                    onClick={onUnloadVram}
                    title={t("sidebar.freeVramTitle")}
                    className="inline-flex items-center px-1.5 py-0.5 rounded bg-white/[0.06] hover:bg-white/[0.12] border border-white/[0.07] text-[10px] font-medium text-zinc-300 hover:text-white transition-colors cursor-pointer shrink-0"
                  >
                    {t("sidebar.freeVram")}
                  </button>
                )}
              </div>

              <div className="h-1.5 w-full rounded-full bg-white/[0.06] overflow-hidden flex">
                {vramOtherPct > 0.2 && (
                  <div
                    style={{ width: `${vramOtherPct}%` }}
                    className="h-full bg-zinc-500/85 transition-all duration-200 shrink-0"
                  />
                )}
                {vramAppGb >= 0.03 && (
                  <div
                    style={{
                      width: `${Math.min(
                        Math.max(0, 100 - vramOtherPct),
                        Math.max(1.8, vramAppPct)
                      )}%`,
                    }}
                    className={`h-full transition-all duration-200 shrink-0 ${vramAppBarColor}`}
                  />
                )}
              </div>
            </div>
          )}

        {/* Row 3: Active Provider + Queue Counts */}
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

      {/* Right-Click Context Menu for Sidebar Tags */}
      {tagMenu && (
        <div
          style={{ left: `${tagMenu.x}px`, top: `${tagMenu.y}px` }}
          onMouseDown={(e) => e.stopPropagation()}
          onContextMenu={(e) => e.preventDefault()}
          className="fixed z-50 w-56 py-1.5 rounded-xl bg-[#1b1b20]/98 border border-white/[0.1] shadow-2xl backdrop-blur-md text-xs text-zinc-200"
        >
          <div className="px-3 py-1 text-[11px] font-mono text-zinc-400 truncate border-b border-white/[0.06] mb-1">
            {tagMenu.tag.name} ({tagMenu.tag.count})
          </div>
          {onRenameOrMergeTag && (
            <button
              type="button"
              onClick={() => {
                const chosen = tagMenu.tag;
                setTagMenu(null);
                setRenameDialogTag(chosen);
                setRenameTargetInput(
                  chosen.name === "fake_screenshot" ? "screenshot" : chosen.name
                );
                setRememberAsAlias(true);
              }}
              className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-white/[0.08] text-left cursor-pointer"
            >
              <FileEdit className="w-3.5 h-3.5 text-indigo-400 shrink-0" />
              <span>{t("tagCtx.renameMerge")}</span>
            </button>
          )}
          {onBlacklistTag && (
            <button
              type="button"
              onClick={() => {
                const chosen = tagMenu.tag.name;
                setTagMenu(null);
                onBlacklistTag(chosen);
              }}
              className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-rose-500/15 text-rose-300 hover:text-rose-200 text-left cursor-pointer"
            >
              <Ban className="w-3.5 h-3.5 shrink-0" />
              <span>{t("tagCtx.blacklist")}</span>
            </button>
          )}
        </div>
      )}

      {/* Rename / Merge Tag Modal */}
      {renameDialogTag && onRenameOrMergeTag && (
        <div
          onClick={() => !submittingRename && setRenameDialogTag(null)}
          className="fixed inset-0 z-50 bg-black/70 backdrop-blur-xs flex items-center justify-center p-4"
        >
          <form
            onClick={(e) => e.stopPropagation()}
            onSubmit={async (e) => {
              e.preventDefault();
              const targetClean = renameTargetInput
                .trim()
                .toLowerCase()
                .replace(/\s+/g, "_");
              if (
                !targetClean ||
                targetClean === renameDialogTag.name ||
                submittingRename
              ) {
                return;
              }
              setSubmittingRename(true);
              try {
                await onRenameOrMergeTag(
                  renameDialogTag.name,
                  targetClean,
                  rememberAsAlias
                );
                setRenameDialogTag(null);
              } finally {
                setSubmittingRename(false);
              }
            }}
            className="w-full max-w-md bg-[#18181c] border border-white/[0.1] rounded-xl shadow-2xl p-4 space-y-3.5 text-xs"
          >
            <div className="flex items-center justify-between">
              <h3 className="text-sm font-semibold text-zinc-100">
                {t("tagModal.title")}
              </h3>
              <button
                type="button"
                onClick={() => setRenameDialogTag(null)}
                className="p-1 rounded-md text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.06] cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <p className="text-zinc-400 leading-relaxed">
              {t("tagModal.subtitle", {
                count: renameDialogTag.count,
                tag: renameDialogTag.name,
              })}
            </p>

            <div className="space-y-1.5">
              <label className="block text-[11px] font-medium text-zinc-400">
                {t("tagModal.targetLabel")}
              </label>
              <input
                type="text"
                autoFocus
                value={renameTargetInput}
                onChange={(e) => setRenameTargetInput(e.target.value)}
                className="w-full bg-[#111113] border border-white/[0.1] rounded-lg px-3 py-2 text-xs font-mono text-zinc-100 focus:outline-none focus:border-indigo-500"
              />

              {renameTargetInput.trim().length > 0 && (
                <div className="flex flex-wrap gap-1 pt-1">
                  {topTags
                    .filter(
                      (cand) =>
                        cand.name !== renameDialogTag.name &&
                        cand.name.includes(
                          renameTargetInput.trim().toLowerCase()
                        )
                    )
                    .slice(0, 6)
                    .map((cand) => (
                      <button
                        key={cand.name}
                        type="button"
                        onClick={() => setRenameTargetInput(cand.name)}
                        className="px-2 py-0.5 rounded bg-white/[0.06] hover:bg-white/[0.12] text-[11px] font-mono text-zinc-300 cursor-pointer"
                      >
                        {cand.name} ({cand.count})
                      </button>
                    ))}
                </div>
              )}
            </div>

            <label className="flex items-center gap-2 text-zinc-300 cursor-pointer">
              <input
                type="checkbox"
                checked={rememberAsAlias}
                onChange={(e) => setRememberAsAlias(e.target.checked)}
                className="accent-indigo-500"
              />
              <span>
                {t("tagModal.saveAlias", {
                  old: renameDialogTag.name,
                  new:
                    renameTargetInput
                      .trim()
                      .toLowerCase()
                      .replace(/\s+/g, "_") || "...",
                })}
              </span>
            </label>

            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => setRenameDialogTag(null)}
                className="px-3 py-1.5 rounded-lg bg-white/[0.05] hover:bg-white/[0.1] text-zinc-300 cursor-pointer"
              >
                {t("common.cancel")}
              </button>
              <button
                type="submit"
                disabled={
                  submittingRename ||
                  !renameTargetInput.trim() ||
                  renameTargetInput
                    .trim()
                    .toLowerCase()
                    .replace(/\s+/g, "_") === renameDialogTag.name
                }
                className="px-3.5 py-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-45 text-white font-medium inline-flex items-center gap-1.5 cursor-pointer"
              >
                {submittingRename && (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                )}
                <span>{t("tagModal.apply")}</span>
              </button>
            </div>
          </form>
        </div>
      )}
    </aside>
  );
};
