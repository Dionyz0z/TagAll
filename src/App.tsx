import React, { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "./lib/tauri";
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
  WorkerProgressPayload,
} from "./types/models";
import { TopSearchBar } from "./components/TopSearchBar";
import { SidebarLeft } from "./components/SidebarLeft";
import { ImageGrid } from "./components/ImageGrid";
import { ImageCanvas } from "./components/ImageCanvas";
import { InspectorRight } from "./components/InspectorRight";
import { BatchRenameModal } from "./components/BatchRenameModal";
import { ModelManagerModal } from "./components/ModelManagerModal";

export const App: React.FC = () => {
  // Library & Filter state
  const [folders, setFolders] = useState<FolderRecord[]>([]);
  const [smartViews, setSmartViews] = useState<SmartView[]>([]);
  const [topTags, setTopTags] = useState<TagCount[]>([]);
  const [images, setImages] = useState<ImageSummary[]>([]);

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
  const [thumbSize, setThumbSize] = useState(190);
  const [viewMode, setViewMode] = useState<"grid" | "canvas">("grid");

  // Selection & Detail Inspector
  const [activeImageId, setActiveImageId] = useState<number | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<number>>(new Set());
  const [activeDetail, setActiveDetail] = useState<ImageDetail | null>(null);

  // Worker & AI Models
  const [queueStats, setQueueStats] = useState<QueueStats>({
    untagged: 0,
    pending: 0,
    processing: 0,
    done: 0,
    error: 0,
  });
  const [modelsOverview, setModelsOverview] =
    useState<ModelsOverviewDto | null>(null);
  const [showModelModal, setShowModelModal] = useState(false);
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
  });

  // Toast feedback
  const [toast, setToast] = useState<string | null>(null);
  const showToast = useCallback((msg: string) => {
    setToast(msg);
  }, []);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), 3200);
    return () => clearTimeout(t);
  }, [toast]);

  const refreshSidebarMeta = useCallback(async () => {
    const [f, sv, tags, qs, mo] = await Promise.all([
      api.listFolders(),
      api.getSmartViews(),
      api.autocompleteTags(undefined, 80),
      api.getQueueStats(),
      api.getModelsOverview(),
    ]);
    setFolders(f);
    setSmartViews(sv);
    setTopTags(tags);
    setQueueStats(qs);
    setModelsOverview(mo);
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
    setImages(res);
  }, [
    query,
    semantic,
    activeFolderId,
    ratingFilter,
    hideNsfw,
    hasOcrFilter,
    tagStatusFilter,
    requiredTags,
  ]);

  // Initial load
  useEffect(() => {
    refreshSidebarMeta();
  }, [refreshSidebarMeta]);

  // Debounced search execution
  useEffect(() => {
    const timer = setTimeout(() => {
      runSearch();
    }, 140);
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
      title: "Bildordner für TagAll auswählen (In-Place)",
    });
    if (typeof picked !== "string" || !picked.trim()) return;
    try {
      const res = await api.addFolder(picked, false, false);
      await refreshSidebarMeta();
      await runSearch();
      showToast(
        `Ordner verknüpft (${res.scan.added} Bilder indexiert – Auto-Tagging ist aus)`
      );
    } catch (err) {
      showToast(`Fehler: ${String(err)}`);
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

  const installedModelsCount = useMemo(
    () =>
      modelsOverview
        ? modelsOverview.models.filter((m) => m.installed).length
        : 0,
    [modelsOverview]
  );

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
      setRequiredTags(Array.isArray(parsed.requiredTags) ? parsed.requiredTags : []);
    } catch {
      showToast("Smart View konnte nicht geladen werden");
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
    showToast(`Smart View "${name}" gespeichert`);
  };

  const handleDownloadModel = async (modelId: string) => {
    setDownloadingModelId(modelId);
    setDownloadProgress(null);
    try {
      const updated = await api.downloadAiModel(modelId);
      setModelsOverview(updated);
      showToast("KI-Modell erfolgreich installiert!");
    } catch (err) {
      showToast(`Download-Fehler: ${String(err)}`);
    } finally {
      setDownloadingModelId(null);
      setDownloadProgress(null);
    }
  };

  return (
    <div className="h-screen w-screen flex bg-[#111214] text-[#e6e7eb] overflow-hidden">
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
            `Scan abgeschlossen (+${s.added} neu, ${s.removed} entfernt)`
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
            prev.includes(tag) ? prev.filter((t) => t !== tag) : [...prev, tag]
          );
        }}
        queueStats={queueStats}
        activeProvider={modelsOverview?.activeProvider || "DirectML"}
        onQueueUntagged={async () => {
          if (installedModelsCount === 0) {
            setShowModelModal(true);
            showToast("Bitte zuerst mindestens ein KI-Modell herunterladen");
            return;
          }
          const cnt = await api.queueAllUntagged();
          showToast(`${cnt} Bilder zur Analyse eingereiht`);
          api.getQueueStats().then(setQueueStats);
        }}
        onCancelQueue={async () => {
          const stopped = await api.cancelTaggingQueue();
          showToast(`Warteschlange gestoppt (${stopped} ausstehende abgebrochen)`);
          api.getQueueStats().then(setQueueStats);
          runSearch();
        }}
      />

      {/* Center Column: Top Search Bar + Gallery Grid OR Refern Detail Canvas */}
      <div className="flex-1 flex flex-col min-w-0 h-full">
        <TopSearchBar
          query={query}
          onQueryChange={setQuery}
          semantic={semantic}
          onSemanticChange={(val) => {
            if (
              val &&
              modelsOverview &&
              !modelsOverview.models.find((m) => m.id === "siglip2_base")
                ?.installed
            ) {
              showToast(
                "Hinweis: Für Bedeutungssuche bitte SigLIP 2 Base im Modell-Manager installieren"
              );
            }
            setSemantic(val);
          }}
          requiredTags={requiredTags}
          onRemoveRequiredTag={(tag) =>
            setRequiredTags((prev) => prev.filter((t) => t !== tag))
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
          selectedCount={selectedIds.size}
          totalResults={images.length}
          installedModelsCount={installedModelsCount}
          onTagTargetImages={async () => {
            if (installedModelsCount === 0) {
              setShowModelModal(true);
              showToast("Bitte zuerst mindestens ein KI-Modell herunterladen");
              return;
            }
            const ids =
              selectedIds.size > 0
                ? Array.from(selectedIds)
                : images.map((i) => i.id);
            if (ids.length === 0) return;
            const cnt = await api.requeueImages(ids);
            showToast(`${cnt} Bilder zur KI-Analyse eingereiht`);
            api.getQueueStats().then(setQueueStats);
          }}
          onOpenBatchRename={() => setShowRenameModal(true)}
          onOpenModelManager={() => setShowModelModal(true)}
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
          <ImageGrid
            images={images}
            activeImageId={activeImageId}
            selectedIds={selectedIds}
            thumbSize={thumbSize}
            blurNsfw={blurNsfw}
            onSelectImage={handleSelectImage}
            onOpenCanvas={handleOpenCanvas}
            onAddFolder={handleAddFolder}
          />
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
          showToast(`${count} Dateien erfolgreich umbenannt`);
          runSearch();
          if (activeImageId) {
            api.getImageDetails(activeImageId).then(setActiveDetail);
          }
        }}
        onBatchUndone={(restored) => {
          setLastBatchId(null);
          showToast(`${restored} Dateinamen wiederhergestellt`);
          runSearch();
          if (activeImageId) {
            api.getImageDetails(activeImageId).then(setActiveDetail);
          }
        }}
      />

      {/* ONNX Model Manager Modal */}
      <ModelManagerModal
        open={showModelModal}
        overview={modelsOverview}
        downloadingId={downloadingModelId}
        progress={downloadProgress}
        onClose={() => setShowModelModal(false)}
        onDownloadModel={handleDownloadModel}
        onChangeModelsDir={async (newPath) => {
          const updated = await api.setCustomModelsDir(newPath);
          setModelsOverview(updated);
          showToast("Modellverzeichnis aktualisiert");
        }}
        onUnloadVram={async () => {
          await api.unloadVramModels();
          showToast("ONNX-Sessions aus dem GPU-VRAM entladen");
        }}
      />

      {/* Floating Toast Notification */}
      {toast && (
        <div className="fixed bottom-5 right-90 z-50 px-3.5 py-2 rounded-lg bg-[#222530] border border-indigo-500/40 text-xs text-zinc-100 shadow-2xl">
          {toast}
        </div>
      )}
    </div>
  );
};

export default App;
