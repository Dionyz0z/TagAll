import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "./lib/tauri";
import { useI18n } from "./i18n";
import type {
  DownloadProgressEvent,
  FolderRecord,
  ImageDetail,
  ImageSummary,
  ModelsOverviewDto,
  QueueStats,
  RenameOptions,
  SmartView,
  TagCount,
  TagThresholds,
  WorkerProgressPayload,
} from "./types/models";
import { TopSearchBar } from "./components/TopSearchBar";
import { SidebarLeft } from "./components/SidebarLeft";
import { ImageGrid } from "./components/ImageGrid";
import { ImageCanvas } from "./components/ImageCanvas";
import { InspectorRight } from "./components/InspectorRight";
import { SelectionBar } from "./components/SelectionBar";
import { BatchRenameModal } from "./components/BatchRenameModal";
import { SettingsModal, type SettingsTab } from "./components/SettingsModal";

export const App: React.FC = () => {
  const { t } = useI18n();

  // Library & Filter state
  const [folders, setFolders] = useState<FolderRecord[]>([]);
  const [smartViews, setSmartViews] = useState<SmartView[]>([]);
  const [topTags, setTopTags] = useState<TagCount[]>([]);
  const [images, setImages] = useState<ImageSummary[]>([]);
  const [missingEmbeddings, setMissingEmbeddings] = useState<number>(0);

  const [query, setQuery] = useState("");
  const [semantic, setSemantic] = useState(false);
  const [activeFolderId, setActiveFolderId] = useState<number | null>(null);
  const [activeSmartViewId, setActiveSmartViewId] = useState<number | null>(
    null
  );
  const [ratingFilter, setRatingFilter] = useState<string | null>(null);
  const [hasOcrFilter, setHasOcrFilter] = useState<boolean | null>(null);
  const [tagStatusFilter, setTagStatusFilter] = useState<string | null>(null);
  const [requiredTags, setRequiredTags] = useState<string[]>([]);

  // Display preferences
  const [blurNsfw, setBlurNsfw] = useState(false);
  const [hideNsfw, setHideNsfw] = useState(false);
  const [thumbSize, setThumbSize] = useState(210);
  const [viewMode, setViewMode] = useState<"grid" | "canvas">("grid");

  // Selection & Detail Inspector
  const [activeImageId, setActiveImageId] = useState<number | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<number>>(new Set());
  const [activeDetail, setActiveDetail] = useState<ImageDetail | null>(null);

  // Worker & Settings / AI Models
  const [queueStats, setQueueStats] = useState<QueueStats>({
    untagged: 0,
    pending: 0,
    processing: 0,
    done: 0,
    error: 0,
  });
  const [modelsOverview, setModelsOverview] =
    useState<ModelsOverviewDto | null>(null);
  const [thresholds, setThresholds] = useState<TagThresholds>({
    generalActive: 0.5,
    generalUncertain: 0.25,
    characterActive: 0.75,
    characterUncertain: 0.5,
  });
  const [showSettings, setShowSettings] = useState(false);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("general");
  const [downloadingModelId, setDownloadingModelId] = useState<string | null>(
    null
  );
  const [downloadProgress, setDownloadProgress] =
    useState<DownloadProgressEvent | null>(null);

  // Batch Renamer
  const [showRenameModal, setShowRenameModal] = useState(false);
  const [lastBatchId, setLastBatchId] = useState<string | null>(null);
  const [renameOptions, setRenameOptions] = useState<RenameOptions>({
    template: "{id}_{tags}",
    maxTags: 7,
    keepExistingNumericId: true,
    includeSuggestions: true,
    excludeMetaTags: true,
    ignoreCharacterTags: false,
  });

  // Toast feedback
  const [toast, setToast] = useState<string | null>(null);
  const lastSemanticErrorRef = useRef<string | null>(null);
  const showToast = useCallback((msg: string) => {
    setToast(msg);
  }, []);

  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(null), 3400);
    return () => clearTimeout(timer);
  }, [toast]);

  const refreshSidebarMeta = useCallback(async () => {
    const [f, sv, tags, qs, mo, thr] = await Promise.all([
      api.listFolders(),
      api.getSmartViews(),
      api.autocompleteTags(undefined, 80),
      api.getQueueStats(),
      api.getModelsOverview(),
      api.getTagThresholds(),
    ]);
    setFolders(f);
    setSmartViews(sv);
    setTopTags(tags);
    setQueueStats(qs);
    setModelsOverview(mo);
    setThresholds(thr);
  }, []);

  const runSearch = useCallback(async () => {
    const res = await api.queryImages({
      query,
      semantic,
      folderId: activeFolderId,
      rating: ratingFilter,
      hideNsfw,
      hasOcr: hasOcrFilter,
      tagStatus: tagStatusFilter,
      requiredTags,
      limit: 600,
    });
    setImages(res.images);
    setMissingEmbeddings(res.missingEmbeddings);

    if (res.semanticError) {
      if (lastSemanticErrorRef.current !== res.semanticError) {
        lastSemanticErrorRef.current = res.semanticError;
        showToast(res.semanticError);
      }
    } else {
      lastSemanticErrorRef.current = null;
    }
  }, [
    query,
    semantic,
    activeFolderId,
    ratingFilter,
    hideNsfw,
    hasOcrFilter,
    tagStatusFilter,
    requiredTags,
    showToast,
  ]);

  // Initial load
  useEffect(() => {
    refreshSidebarMeta();
  }, [refreshSidebarMeta]);

  // Debounced search execution
  useEffect(() => {
    const timer = setTimeout(() => {
      runSearch();
    }, 150);
    return () => clearTimeout(timer);
  }, [runSearch]);

  // Load full details for active image
  useEffect(() => {
    if (activeImageId === null) {
      setActiveDetail(null);
      return;
    }
    api.getImageDetails(activeImageId).then(setActiveDetail);
  }, [activeImageId]);

  // Subscribe to live Tauri backend events
  useEffect(() => {
    const unlistenPromises = [
      listen<WorkerProgressPayload>("tagging://progress", (ev) => {
        setQueueStats(ev.payload.stats);
        setModelsOverview((prev) =>
          prev ? { ...prev, activeProvider: ev.payload.activeProvider } : prev
        );
      }),
      listen<number>("tagging://image-updated", (ev) => {
        const updatedId = ev.payload;
        runSearch();
        api.autocompleteTags(undefined, 80).then(setTopTags);
        if (activeImageId === updatedId) {
          api.getImageDetails(updatedId).then(setActiveDetail);
        }
      }),
      listen<number>("library://image-added", () => {
        refreshSidebarMeta();
        runSearch();
      }),
      listen<DownloadProgressEvent>("models://download-progress", (ev) => {
        setDownloadProgress(ev.payload);
      }),
    ];

    return () => {
      unlistenPromises.forEach((p) => p.then((un) => un()));
    };
  }, [activeImageId, refreshSidebarMeta, runSearch]);

  const handleAddFolder = async () => {
    const picked = await open({
      directory: true,
      multiple: false,
      title: t("sidebar.addFolder"),
    });
    if (typeof picked !== "string" || !picked.trim()) return;
    try {
      const res = await api.addFolder(picked, false, false);
      await refreshSidebarMeta();
      await runSearch();
      showToast(t("toast.folderAdded", { count: res.scan.added }));
    } catch (err) {
      showToast(t("toast.error", { error: String(err) }));
    }
  };

  const handleSelectImage = (img: ImageSummary, multiToggle: boolean) => {
    setActiveImageId(img.id);
    if (multiToggle) {
      setSelectedIds((prev) => {
        const next = new Set(prev);
        if (next.has(img.id)) next.delete(img.id);
        else next.add(img.id);
        return next;
      });
    } else {
      setSelectedIds(new Set([img.id]));
    }
  };

  const handleOpenCanvas = (img: ImageSummary) => {
    setActiveImageId(img.id);
    setViewMode("canvas");
  };

  const activeIndex = useMemo(
    () => images.findIndex((i) => i.id === activeImageId),
    [images, activeImageId]
  );

  const renameTargetIds = useMemo(() => {
    if (selectedIds.size > 0) return Array.from(selectedIds);
    return images.map((i) => i.id);
  }, [selectedIds, images]);

  const selectedTotalBytes = useMemo(() => {
    if (selectedIds.size === 0) return 0;
    let sum = 0;
    for (const img of images) {
      if (selectedIds.has(img.id)) sum += img.fileSize;
    }
    return sum;
  }, [images, selectedIds]);

  const installedModelsCount = useMemo(
    () =>
      modelsOverview
        ? modelsOverview.models.filter((m) => m.installed).length
        : 0,
    [modelsOverview]
  );

  const locationTitle = useMemo(() => {
    if (activeFolderId !== null) {
      const f = folders.find((item) => item.id === activeFolderId);
      if (f) {
        return f.path.split(/[\\/]/).filter(Boolean).pop() || f.path;
      }
    }
    if (activeSmartViewId !== null) {
      const sv = smartViews.find((item) => item.id === activeSmartViewId);
      if (sv) {
        if (sv.sortOrder < 10) {
          if (sv.icon === "clock") return t("views.untagged");
          if (sv.icon === "file-text") return t("views.ocr");
          if (sv.icon === "flame") return t("views.nsfw");
        }
        return sv.name;
      }
    }
    return t("sidebar.allImages");
  }, [activeFolderId, activeSmartViewId, folders, smartViews, t]);

  const hasActiveSearch =
    query.trim().length > 0 ||
    requiredTags.length > 0 ||
    activeFolderId !== null ||
    activeSmartViewId !== null ||
    ratingFilter !== null ||
    hasOcrFilter !== null ||
    tagStatusFilter !== null;

  const handleSelectSmartView = (sv: SmartView) => {
    try {
      const parsed = JSON.parse(sv.queryJson);
      setActiveSmartViewId(sv.id);
      setActiveFolderId(parsed.folderId ?? null);
      setQuery(parsed.query ?? "");
      setSemantic(Boolean(parsed.semantic));
      setRatingFilter(parsed.rating ?? null);
      setHasOcrFilter(parsed.hasOcr ?? null);
      setTagStatusFilter(parsed.tagStatus ?? null);
      setRequiredTags(
        Array.isArray(parsed.requiredTags) ? parsed.requiredTags : []
      );
    } catch {
      showToast(t("toast.smartViewError"));
    }
  };

  const handleResetAllFilters = () => {
    setActiveFolderId(null);
    setActiveSmartViewId(null);
    setQuery("");
    setRatingFilter(null);
    setHasOcrFilter(null);
    setTagStatusFilter(null);
    setRequiredTags([]);
  };

  const handleSaveSmartView = async (name: string) => {
    const payload = JSON.stringify({
      query,
      semantic,
      folderId: activeFolderId,
      rating: ratingFilter,
      hasOcr: hasOcrFilter,
      tagStatus: tagStatusFilter,
      requiredTags,
    });
    const updated = await api.saveSmartView(name, payload);
    setSmartViews(updated);
    showToast(t("toast.smartViewSaved", { name }));
  };

  const handleTagIds = async (ids: number[]) => {
    if (installedModelsCount === 0) {
      setSettingsTab("models");
      setShowSettings(true);
      showToast(t("toast.noModels"));
      return;
    }
    if (ids.length === 0) return;
    const cnt = await api.requeueImages(ids);
    showToast(t("toast.queuedMany", { count: cnt }));
    api.getQueueStats().then(setQueueStats);
  };

  const handleDownloadModel = async (modelId: string) => {
    setDownloadingModelId(modelId);
    setDownloadProgress(null);
    try {
      const updated = await api.downloadAiModel(modelId);
      setModelsOverview(updated);
      showToast(t("settings.modelsDownloaded"));
    } catch (err) {
      showToast(t("settings.modelsDownloadError", { error: String(err) }));
    } finally {
      setDownloadingModelId(null);
      setDownloadProgress(null);
    }
  };

  return (
    <div className="h-screen w-screen flex bg-[#111113] text-[#e6e7eb] overflow-hidden">
      {/* Left Navigation & Folders Rail */}
      <SidebarLeft
        folders={folders}
        activeFolderId={activeFolderId}
        onSelectFolder={(fid) => {
          setActiveSmartViewId(null);
          setRatingFilter(null);
          setHasOcrFilter(null);
          setTagStatusFilter(null);
          setActiveFolderId(fid);
        }}
        onAddFolder={handleAddFolder}
        onRescanFolder={async (fid) => {
          const s = await api.rescanFolder(fid);
          await refreshSidebarMeta();
          await runSearch();
          showToast(
            t("toast.folderRescanned", { added: s.added, removed: s.removed })
          );
        }}
        onRemoveFolder={async (fid) => {
          const next = await api.removeFolder(fid);
          setFolders(next);
          if (activeFolderId === fid) setActiveFolderId(null);
          await runSearch();
        }}
        onUpdateFolder={async (fid, autoTag, autoRename, tpl) => {
          const next = await api.updateFolderSettings(
            fid,
            autoTag,
            autoRename,
            tpl
          );
          setFolders(next);
        }}
        smartViews={smartViews}
        activeSmartViewId={activeSmartViewId}
        onSelectSmartView={handleSelectSmartView}
        onDeleteSmartView={async (vid) => {
          const next = await api.deleteSmartView(vid);
          setSmartViews(next);
          if (activeSmartViewId === vid) handleResetAllFilters();
        }}
        onResetAllFilters={handleResetAllFilters}
        topTags={topTags}
        requiredTags={requiredTags}
        onToggleTagFilter={(tag) => {
          setRequiredTags((prev) =>
            prev.includes(tag) ? prev.filter((tg) => tg !== tag) : [...prev, tag]
          );
        }}
        queueStats={queueStats}
        activeProvider={modelsOverview?.activeProvider || "DirectML"}
        onQueueUntagged={async () => {
          if (installedModelsCount === 0) {
            setSettingsTab("models");
            setShowSettings(true);
            showToast(t("toast.noModels"));
            return;
          }
          const cnt = await api.queueAllUntagged();
          showToast(t("toast.queuedMany", { count: cnt }));
          api.getQueueStats().then(setQueueStats);
        }}
        onCancelQueue={async () => {
          const stopped = await api.cancelTaggingQueue();
          showToast(t("toast.queueStopped", { count: stopped }));
          api.getQueueStats().then(setQueueStats);
          runSearch();
        }}
      />

      {/* Center Column: Top Bar + Masonry Gallery OR Detail Canvas + Floating Selection Bar */}
      <div className="relative flex-1 flex flex-col min-w-0 h-full">
        <TopSearchBar
          locationTitle={locationTitle}
          query={query}
          onQueryChange={setQuery}
          semantic={semantic}
          onSemanticChange={setSemantic}
          requiredTags={requiredTags}
          onRemoveRequiredTag={(tag) =>
            setRequiredTags((prev) => prev.filter((tg) => tg !== tag))
          }
          onAddRequiredTag={(tag) =>
            setRequiredTags((prev) =>
              prev.includes(tag) ? prev : [...prev, tag]
            )
          }
          blurNsfw={blurNsfw}
          onBlurNsfwChange={setBlurNsfw}
          hideNsfw={hideNsfw}
          onHideNsfwChange={setHideNsfw}
          thumbSize={thumbSize}
          onThumbSizeChange={setThumbSize}
          totalResults={images.length}
          missingModels={installedModelsCount === 0}
          missingEmbeddings={missingEmbeddings}
          onTagView={() => handleTagIds(images.map((i) => i.id))}
          onRenameView={() => setShowRenameModal(true)}
          onOpenSettings={() => {
            setSettingsTab(installedModelsCount === 0 ? "models" : "general");
            setShowSettings(true);
          }}
          onSaveSmartView={handleSaveSmartView}
        />

        {viewMode === "canvas" && activeDetail ? (
          <ImageCanvas
            detail={activeDetail}
            onBackToGrid={() => setViewMode("grid")}
            hasPrev={activeIndex > 0}
            hasNext={activeIndex >= 0 && activeIndex < images.length - 1}
            onPrev={() => {
              if (activeIndex > 0) setActiveImageId(images[activeIndex - 1].id);
            }}
            onNext={() => {
              if (activeIndex >= 0 && activeIndex < images.length - 1) {
                setActiveImageId(images[activeIndex + 1].id);
              }
            }}
            onToast={showToast}
          />
        ) : (
          <>
            <ImageGrid
              images={images}
              hasFolders={folders.length > 0}
              hasActiveSearch={hasActiveSearch}
              activeImageId={activeImageId}
              selectedIds={selectedIds}
              thumbSize={thumbSize}
              blurNsfw={blurNsfw}
              onSelectImage={handleSelectImage}
              onOpenCanvas={handleOpenCanvas}
              onAddFolder={handleAddFolder}
              onClearSearch={() => {
                setQuery("");
                setRequiredTags([]);
              }}
            />

            <SelectionBar
              selectedCount={selectedIds.size}
              totalBytes={selectedTotalBytes}
              onTagSelected={() => handleTagIds(Array.from(selectedIds))}
              onRenameSelected={() => setShowRenameModal(true)}
              onClearOcrSelected={async () => {
                const ids = Array.from(selectedIds);
                const cleared = await api.clearBatchOcr(ids);
                showToast(t("toast.ocrBatchCleared", { count: cleared }));
                runSearch();
                if (activeImageId && selectedIds.has(activeImageId)) {
                  api.getImageDetails(activeImageId).then(setActiveDetail);
                }
              }}
              onSelectAll={() =>
                setSelectedIds(new Set(images.map((i) => i.id)))
              }
              onDeselectAll={() => setSelectedIds(new Set())}
            />
          </>
        )}
      </div>

      {/* Right Refern-Inspired Inspector Sidebar */}
      <InspectorRight
        detail={activeDetail}
        renameOptions={renameOptions}
        onDetailUpdated={(updated) => {
          setActiveDetail(updated);
          runSearch();
          api.autocompleteTags(undefined, 80).then(setTopTags);
        }}
        onImageRenamed={(imgId) => {
          api.getImageDetails(imgId).then(setActiveDetail);
          runSearch();
        }}
        onClickTagSearch={(tag) =>
          setRequiredTags((prev) =>
            prev.includes(tag) ? prev : [...prev, tag]
          )
        }
        onToast={showToast}
      />

      {/* Batch Booru Renamer Modal */}
      <BatchRenameModal
        open={showRenameModal}
        targetImageIds={renameTargetIds}
        options={renameOptions}
        lastBatchId={lastBatchId}
        onChangeOptions={setRenameOptions}
        onClose={() => setShowRenameModal(false)}
        onRenamed={(batchId, count) => {
          setLastBatchId(batchId);
          showToast(t("toast.renamedMany", { count }));
          runSearch();
          if (activeImageId) {
            api.getImageDetails(activeImageId).then(setActiveDetail);
          }
        }}
        onBatchUndone={(restored) => {
          setLastBatchId(null);
          showToast(t("toast.batchUndone", { count: restored }));
          runSearch();
          if (activeImageId) {
            api.getImageDetails(activeImageId).then(setActiveDetail);
          }
        }}
      />

      {/* Unified Settings Modal (General / AI Models / Tagging / Library) */}
      <SettingsModal
        open={showSettings}
        initialTab={settingsTab}
        overview={modelsOverview}
        downloadingId={downloadingModelId}
        progress={downloadProgress}
        thresholds={thresholds}
        onThresholdsChanged={(saved) => {
          setThresholds(saved);
          runSearch();
          api.autocompleteTags(undefined, 80).then(setTopTags);
          if (activeImageId) {
            api.getImageDetails(activeImageId).then(setActiveDetail);
          }
        }}
        onClose={() => setShowSettings(false)}
        onDownloadModel={handleDownloadModel}
        onChangeModelsDir={async (newPath) => {
          const updated = await api.setCustomModelsDir(newPath);
          setModelsOverview(updated);
          showToast(t("settings.modelsDirUpdated"));
        }}
        onUnloadVram={async () => {
          await api.unloadVramModels();
          showToast(t("settings.modelsVramFreed"));
        }}
        onMediaExtrasRecomputed={(count) => {
          showToast(t("settings.recomputeDone", { count }));
          runSearch();
          if (activeImageId) {
            api.getImageDetails(activeImageId).then(setActiveDetail);
          }
        }}
        onToast={showToast}
      />

      {/* Floating Toast Notification */}
      {toast && (
        <div className="fixed bottom-5 right-[348px] z-50 px-3.5 py-2 rounded-lg bg-[#222228] border border-white/[0.1] text-xs text-zinc-100 shadow-2xl">
          {toast}
        </div>
      )}
    </div>
  );
};

export default App;
