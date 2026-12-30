import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Loader2 } from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "./lib/tauri";
import {
  checkForAppUpdate,
  downloadAndInstallAppUpdate,
  type PendingUpdateInfo,
} from "./lib/updater";
import { useI18n } from "./i18n";
import type {
  AppRuntimeInfo,
  DownloadProgressEvent,
  FolderRecord,
  FolderScanProgressEvent,
  GpuVramInfoDto,
  ImageDetail,
  ImageSummary,
  ModelsOverviewDto,
  QueueStats,
  RenameOptions,
  SemanticStatusEvent,
  SmartView,
  TagCount,
  TagRules,
  TagThresholds,
  WorkerProgressPayload,
} from "./types/models";
import { TitleBar } from "./components/TitleBar";
import { TopSearchBar } from "./components/TopSearchBar";
import { SidebarLeft } from "./components/SidebarLeft";
import { ImageGrid } from "./components/ImageGrid";
import { ImageCanvas } from "./components/ImageCanvas";
import { InspectorRight } from "./components/InspectorRight";
import { SelectionBar } from "./components/SelectionBar";
import { BatchRenameModal } from "./components/BatchRenameModal";
import { SettingsModal, type SettingsTab } from "./components/SettingsModal";
import { ContextMenu, type ContextMenuState } from "./components/ContextMenu";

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
  const [semanticStatus, setSemanticStatus] =
    useState<SemanticStatusEvent | null>(null);
  const [isSearching, setIsSearching] = useState(false);
  const [similarAnchor, setSimilarAnchor] = useState<{
    id: number;
    name: string;
  } | null>(null);
  const [activeFolderId, setActiveFolderId] = useState<number | null>(null);
  const [activeSmartViewId, setActiveSmartViewId] = useState<number | null>(
    null
  );
  const [ratingFilter, setRatingFilter] = useState<string | null>(null);
  const [hasOcrFilter, setHasOcrFilter] = useState<boolean | null>(null);
  const [tagStatusFilter, setTagStatusFilter] = useState<string | null>(null);
  const [requiredTags, setRequiredTags] = useState<string[]>([]);

  // Display & Cache-Buster preferences
  const [blurNsfw, setBlurNsfw] = useState(false);
  const [hideNsfw, setHideNsfw] = useState(false);
  const [thumbSize, setThumbSize] = useState(210);
  const [viewMode, setViewMode] = useState<"grid" | "canvas">("grid");
  const [mediaVersion, setMediaVersion] = useState<number>(() => Date.now());

  // Resizable & Collapsible Sidebars
  const [leftCollapsed, setLeftCollapsed] = useState<boolean>(() => {
    try {
      return localStorage.getItem("tagall.ui.leftCollapsed") === "1";
    } catch {
      return false;
    }
  });
  const [rightCollapsed, setRightCollapsed] = useState<boolean>(() => {
    try {
      return localStorage.getItem("tagall.ui.rightCollapsed") === "1";
    } catch {
      return false;
    }
  });
  const [leftWidth, setLeftWidth] = useState<number>(() => {
    try {
      const n = Number(localStorage.getItem("tagall.ui.leftWidth"));
      return Number.isFinite(n) && n >= 200 && n <= 440 ? n : 256;
    } catch {
      return 256;
    }
  });
  const [rightWidth, setRightWidth] = useState<number>(() => {
    try {
      const n = Number(localStorage.getItem("tagall.ui.rightWidth"));
      return Number.isFinite(n) && n >= 260 && n <= 560 ? n : 340;
    } catch {
      return 340;
    }
  });
  const [resizingSide, setResizingSide] = useState<"left" | "right" | null>(
    null
  );

  const toggleLeftSidebar = useCallback(() => {
    setLeftCollapsed((prev) => {
      const next = !prev;
      try {
        localStorage.setItem("tagall.ui.leftCollapsed", next ? "1" : "0");
      } catch {}
      return next;
    });
  }, []);

  const toggleRightSidebar = useCallback(() => {
    setRightCollapsed((prev) => {
      const next = !prev;
      try {
        localStorage.setItem("tagall.ui.rightCollapsed", next ? "1" : "0");
      } catch {}
      return next;
    });
  }, []);

  const startResize = useCallback(
    (side: "left" | "right", startX: number) => {
      const initialWidth = side === "left" ? leftWidth : rightWidth;
      setResizingSide(side);
      document.body.style.cursor = "col-resize";
      document.body.style.userSelect = "none";

      let latestWidth = initialWidth;
      const onMove = (ev: MouseEvent) => {
        if (side === "left") {
          latestWidth = Math.max(
            200,
            Math.min(440, initialWidth + (ev.clientX - startX))
          );
          setLeftWidth(latestWidth);
        } else {
          latestWidth = Math.max(
            260,
            Math.min(560, initialWidth + (startX - ev.clientX))
          );
          setRightWidth(latestWidth);
        }
      };

      const onUp = () => {
        setResizingSide(null);
        document.body.style.cursor = "";
        document.body.style.userSelect = "";
        try {
          localStorage.setItem(
            side === "left" ? "tagall.ui.leftWidth" : "tagall.ui.rightWidth",
            String(Math.round(latestWidth))
          );
        } catch {}
        window.removeEventListener("mousemove", onMove);
        window.removeEventListener("mouseup", onUp);
      };

      window.addEventListener("mousemove", onMove);
      window.addEventListener("mouseup", onUp);
    },
    [leftWidth, rightWidth]
  );

  // Selection, Detail Inspector & Context Menu
  const [activeImageId, setActiveImageId] = useState<number | null>(null);
  const activeImageIdRef = useRef<number | null>(null);
  activeImageIdRef.current = activeImageId;
  const searchSeqRef = useRef<number>(0);
  const detailSeqRef = useRef<number>(0);
  const sidebarSeqRef = useRef<number>(0);
  const [selectedIds, setSelectedIds] = useState<Set<number>>(new Set());
  const [activeDetail, setActiveDetail] = useState<ImageDetail | null>(null);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);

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
  const [tagRules, setTagRules] = useState<TagRules>({
    aliasesText: "fake_screenshot = screenshot",
    blacklistText: "",
  });
  const [showSettings, setShowSettings] = useState(false);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("general");
  const [downloadingModelId, setDownloadingModelId] = useState<string | null>(
    null
  );
  const [downloadProgress, setDownloadProgress] =
    useState<DownloadProgressEvent | null>(null);
  const [scanProgress, setScanProgress] =
    useState<FolderScanProgressEvent | null>(null);
  const lastScanRefreshRef = useRef<{ ts: number; added: number }>({
    ts: 0,
    added: 0,
  });

  // Batch Renamer
  const [showRenameModal, setShowRenameModal] = useState(false);
  const [renameModalIds, setRenameModalIds] = useState<number[]>([]);
  const [lastBatchId, setLastBatchId] = useState<string | null>(null);
  const [renameOptions, setRenameOptions] = useState<RenameOptions>({
    template: "{id}_{tags}",
    maxTags: 7,
    keepExistingNumericId: true,
    includeSuggestions: true,
    excludeMetaTags: true,
    ignoreCharacterTags: false,
  });

  const clearSelection = useCallback(() => {
    setSelectedIds(new Set());
    setActiveImageId(null);
    setActiveDetail(null);
  }, []);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA") return;

      if (
        e.key === "Escape" &&
        viewMode === "grid" &&
        !showSettings &&
        !showRenameModal &&
        !contextMenu
      ) {
        clearSelection();
        return;
      }

      if (!(e.ctrlKey || e.metaKey)) return;
      if (e.key.toLowerCase() === "b") {
        e.preventDefault();
        toggleLeftSidebar();
      } else if (e.key.toLowerCase() === "i") {
        e.preventDefault();
        toggleRightSidebar();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    clearSelection,
    contextMenu,
    showRenameModal,
    showSettings,
    toggleLeftSidebar,
    toggleRightSidebar,
    viewMode,
  ]);

  // In-App Auto-Updater state
  const [runtimeInfo, setRuntimeInfo] = useState<AppRuntimeInfo | null>(null);
  const [pendingUpdate, setPendingUpdate] = useState<PendingUpdateInfo | null>(
    null
  );
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgressPct, setUpdateProgressPct] = useState<number | null>(
    null
  );
  const [updateCheckedUpToDate, setUpdateCheckedUpToDate] = useState(false);
  const [autoCheckUpdates, setAutoCheckUpdates] = useState<boolean>(() => {
    try {
      return localStorage.getItem("tagall.ui.autoCheckUpdates") !== "0";
    } catch {
      return true;
    }
  });

  // Toast feedback
  const [toast, setToast] = useState<string | null>(null);
  const lastSemanticErrorRef = useRef<string | null>(null);
  const showToast = useCallback((msg: string) => {
    setToast(msg);
  }, []);

  const handleCheckForUpdates = useCallback(
    async (silent = false) => {
      setCheckingUpdate(true);
      try {
        const found = await checkForAppUpdate();
        setPendingUpdate((prev) => {
          if (prev && prev.rawUpdate !== found?.rawUpdate) {
            prev.rawUpdate.close().catch(() => {});
          }
          return found;
        });
        setUpdateCheckedUpToDate(found === null);
      } catch (err) {
        setUpdateCheckedUpToDate(false);
        if (!silent) {
          showToast(t("updater.checkError", { error: String(err) }));
        }
      } finally {
        setCheckingUpdate(false);
      }
    },
    [showToast, t]
  );

  const handleInstallUpdate = useCallback(async () => {
    if (!pendingUpdate || installingUpdate) return;
    setInstallingUpdate(true);
    setUpdateProgressPct(0);
    try {
      await downloadAndInstallAppUpdate(pendingUpdate, setUpdateProgressPct);
    } catch (err) {
      setInstallingUpdate(false);
      setUpdateProgressPct(null);
      showToast(t("updater.installError", { error: String(err) }));
    }
  }, [pendingUpdate, installingUpdate, showToast, t]);

  useEffect(() => {
    api
      .getAppRuntimeInfo()
      .then(setRuntimeInfo)
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (!autoCheckUpdates) return;
    const timer = window.setTimeout(() => {
      handleCheckForUpdates(true);
    }, 2500);
    return () => window.clearTimeout(timer);
  }, [autoCheckUpdates, handleCheckForUpdates]);

  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(null), 3400);
    return () => clearTimeout(timer);
  }, [toast]);

  const refreshActiveDetail = useCallback((targetId?: number | null) => {
    const id = targetId !== undefined ? targetId : activeImageIdRef.current;
    if (id === null) {
      detailSeqRef.current++;
      setActiveDetail(null);
      return;
    }
    const seq = ++detailSeqRef.current;
    api
      .getImageDetails(id)
      .then((detail) => {
        if (seq === detailSeqRef.current && activeImageIdRef.current === id) {
          setActiveDetail(detail);
        }
      })
      .catch(() => {});
  }, []);

  const refreshSidebarMeta = useCallback(async () => {
    const seq = ++sidebarSeqRef.current;
    const [f, sv, tags, qs, mo, thr, rules] = await Promise.all([
      api.listFolders(),
      api.getSmartViews(),
      api.autocompleteTags(undefined, 80),
      api.getQueueStats(),
      api.getModelsOverview(),
      api.getTagThresholds(),
      api.getTagRules(),
    ]);
    if (seq !== sidebarSeqRef.current) return;
    setFolders(f);
    setSmartViews(sv);
    setTopTags(tags);
    setQueueStats(qs);
    setModelsOverview(mo);
    setThresholds(thr);
    setTagRules(rules);
  }, []);

  const runSearch = useCallback(async () => {
    const seq = ++searchSeqRef.current;
    const isSemanticQuery =
      similarAnchor !== null || (semantic && query.trim().length > 0);
    let spinnerTimer: number | null = null;
    if (isSemanticQuery) {
      setIsSearching(true);
    } else {
      spinnerTimer = window.setTimeout(() => {
        if (seq === searchSeqRef.current) {
          setIsSearching(true);
        }
      }, 120);
    }

    try {
      const res = similarAnchor
        ? await api.findSimilarImages(similarAnchor.id, activeFolderId, hideNsfw)
        : await api.queryImages({
            query,
            semantic,
            folderId: activeFolderId,
            rating: ratingFilter,
            hideNsfw,
            hasOcr: hasOcrFilter,
            tagStatus: tagStatusFilter,
            requiredTags,
            limit: 10000,
          });
      if (seq !== searchSeqRef.current) return;
      setImages(res.images);
      setMissingEmbeddings(res.missingEmbeddings);
      const visibleIdSet = new Set(res.images.map((img) => img.id));
      setSelectedIds((prev) => {
        if (prev.size === 0) return prev;
        let changed = false;
        const next = new Set<number>();
        for (const id of prev) {
          if (visibleIdSet.has(id)) {
            next.add(id);
          } else {
            changed = true;
          }
        }
        return changed ? next : prev;
      });
      if (res.semanticActive) {
        api
          .getModelsOverview()
          .then(setModelsOverview)
          .catch(() => {});
      }

      if (res.semanticError) {
        if (lastSemanticErrorRef.current !== res.semanticError) {
          lastSemanticErrorRef.current = res.semanticError;
          showToast(res.semanticError);
        }
      } else {
        lastSemanticErrorRef.current = null;
      }
    } finally {
      if (spinnerTimer !== null) {
        window.clearTimeout(spinnerTimer);
      }
      if (seq === searchSeqRef.current) {
        setIsSearching(false);
      }
    }
  }, [
    similarAnchor,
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

  // Warm up ONLY the SigLIP 2 text encoder in the background as soon as the user switches to Meaning
  // so the model loads into GPU VRAM while they are still typing their search phrase
  useEffect(() => {
    if (!semantic) return;
    api.preloadSemanticModel().catch(() => {});
  }, [semantic, modelsOverview?.activeSemanticModel]);

  // Debounced search execution
  useEffect(() => {
    const timer = setTimeout(() => {
      runSearch();
    }, 150);
    return () => clearTimeout(timer);
  }, [runSearch]);

  const runSearchRef = useRef(runSearch);
  runSearchRef.current = runSearch;
  const refreshSidebarMetaRef = useRef(refreshSidebarMeta);
  refreshSidebarMetaRef.current = refreshSidebarMeta;
  const refreshActiveDetailRef = useRef(refreshActiveDetail);
  refreshActiveDetailRef.current = refreshActiveDetail;

  // Load full details for active image
  useEffect(() => {
    refreshActiveDetail(activeImageId);
  }, [activeImageId, refreshActiveDetail]);

  // Subscribe once on mount to live Tauri backend events (avoids listener churn on every search keystroke)
  useEffect(() => {
    let disposed = false;
    const activeUnlisteners: Array<() => void> = [];
    const register = <T,>(
      eventName: string,
      handler: (payload: T) => void
    ) => {
      listen<T>(eventName, (ev) => {
        if (!disposed) handler(ev.payload);
      })
        .then((un) => {
          if (disposed) {
            un();
          } else {
            activeUnlisteners.push(un);
          }
        })
        .catch(() => {});
    };

    register<WorkerProgressPayload>("tagging://progress", (payload) => {
      setQueueStats(payload.stats);
      const isIdleUnloaded = payload.activeProvider.includes("Ready");
      if (isIdleUnloaded) {
        setSemanticStatus((prev) =>
          prev ? { ...prev, status: "idle" } : null
        );
      }
      setModelsOverview((prev) => {
        if (!prev) return prev;
        return {
          ...prev,
          activeProvider: payload.activeProvider,
          gpu: payload.gpu ?? prev.gpu,
          models: isIdleUnloaded
            ? prev.models.map((m) => (m.loaded ? { ...m, loaded: false } : m))
            : prev.models,
        };
      });
    });
    register<SemanticStatusEvent>("ai://semantic-status", (payload) => {
      setSemanticStatus(payload);
    });
    register<GpuVramInfoDto>("gpu://vram-updated", (payload) => {
      setModelsOverview((prev) =>
        prev ? { ...prev, gpu: payload } : prev
      );
    });
    register<number>("tagging://image-updated", (updatedId) => {
      runSearchRef.current();
      api.autocompleteTags(undefined, 80).then(setTopTags).catch(() => {});
      api.getModelsOverview().then(setModelsOverview).catch(() => {});
      const curId = activeImageIdRef.current;
      if (curId !== null && (updatedId === 0 || curId === updatedId)) {
        refreshActiveDetailRef.current(curId);
      }
    });
    register<number>("library://image-added", () => {
      refreshSidebarMetaRef.current();
      runSearchRef.current();
    });
    register<number>("library://media-recomputed", () => {
      setMediaVersion(Date.now());
      runSearchRef.current();
      if (activeImageIdRef.current !== null) {
        refreshActiveDetailRef.current(activeImageIdRef.current);
      }
    });
    register<DownloadProgressEvent>("models://download-progress", (payload) => {
      setDownloadProgress(payload);
    });
    register<FolderScanProgressEvent>("library://scan-progress", (p) => {
      if (p.done) {
        setScanProgress(null);
        return;
      }
      setScanProgress(p);
      const now = Date.now();
      if (
        p.added > lastScanRefreshRef.current.added &&
        now - lastScanRefreshRef.current.ts >= 900
      ) {
        lastScanRefreshRef.current = { ts: now, added: p.added };
        api.listFolders().then(setFolders).catch(() => {});
        runSearchRef.current();
      }
    });

    return () => {
      disposed = true;
      for (const un of activeUnlisteners) {
        un();
      }
    };
  }, []);

  const handleAddFolder = async () => {
    const picked = await open({
      directory: true,
      multiple: false,
      title: t("sidebar.addFolder"),
    });
    if (typeof picked !== "string" || !picked.trim()) return;
    const shortName =
      picked.split(/[\\/]/).filter(Boolean).pop() || picked.trim();
    lastScanRefreshRef.current = { ts: Date.now(), added: 0 };
    setScanProgress({
      folderId: 0,
      folderName: shortName,
      processed: 0,
      total: 0,
      added: 0,
      currentFile: "",
      done: false,
    });
    try {
      const res = await api.addFolder(picked, false, false);
      await refreshSidebarMeta();
      await runSearch();
      showToast(t("toast.folderAdded", { count: res.scan.added }));
    } catch (err) {
      showToast(t("toast.error", { error: String(err) }));
    } finally {
      setScanProgress(null);
    }
  };

  const handleUnloadVram = useCallback(async () => {
    const updated = await api.unloadVramModels();
    setModelsOverview(updated);
    showToast(t("settings.modelsVramFreed"));
  }, [showToast, t]);

  useEffect(() => {
    if (showSettings) {
      api
        .getModelsOverview()
        .then(setModelsOverview)
        .catch(() => {});
    }
  }, [showSettings]);

  const handleSelectImage = (img: ImageSummary, multiToggle: boolean) => {
    if (multiToggle) {
      const next = new Set(selectedIds);
      if (next.has(img.id)) {
        next.delete(img.id);
        setSelectedIds(next);
        if (activeImageId === img.id) {
          const fallbackId =
            next.size > 0 ? Array.from(next)[next.size - 1] : null;
          setActiveImageId(fallbackId);
          if (fallbackId === null) {
            setActiveDetail(null);
          }
        }
      } else {
        next.add(img.id);
        setSelectedIds(next);
        setActiveImageId(img.id);
      }
    } else {
      setSelectedIds(new Set([img.id]));
      setActiveImageId(img.id);
    }
  };

  const handleOpenCanvas = (img: ImageSummary) => {
    setActiveImageId(img.id);
    setSelectedIds((prev) => (prev.has(img.id) ? prev : new Set([img.id])));
    setViewMode("canvas");
  };

  const openBatchRenameForIds = useCallback((ids: number[]) => {
    setRenameModalIds(ids);
    setShowRenameModal(true);
  }, []);

  const handleOpenContextMenu = useCallback(
    (
      clientX: number,
      clientY: number,
      imageId: number,
      filePath: string,
      fileName: string
    ) => {
      let targetIds: number[];
      if (selectedIds.has(imageId) && selectedIds.size > 0) {
        targetIds = Array.from(selectedIds);
      } else {
        setActiveImageId(imageId);
        setSelectedIds(new Set([imageId]));
        targetIds = [imageId];
      }
      setContextMenu({
        x: clientX,
        y: clientY,
        imageId,
        filePath,
        fileName,
        targetIds,
      });
    },
    [selectedIds]
  );

  const activeIndex = useMemo(
    () => images.findIndex((i) => i.id === activeImageId),
    [images, activeImageId]
  );

  const selectedTotalBytes = useMemo(() => {
    if (selectedIds.size === 0) return 0;
    let sum = 0;
    for (const img of images) {
      if (selectedIds.has(img.id)) sum += img.fileSize;
    }
    return sum;
  }, [images, selectedIds]);

  const hasActiveRunnableModel = useMemo(() => {
    if (!modelsOverview) return false;
    return modelsOverview.models.some(
      (m) =>
        m.installed &&
        (m.id === modelsOverview.activeTaggerModel ||
          m.id === "pp_ocrv6s" ||
          m.id === modelsOverview.activeSemanticModel)
    );
  }, [modelsOverview]);

  const activeSemanticModelName = useMemo(() => {
    if (
      semanticStatus?.modelName &&
      (!modelsOverview ||
        semanticStatus.modelId === modelsOverview.activeSemanticModel)
    ) {
      return semanticStatus.modelName;
    }
    if (!modelsOverview) return "SigLIP 2";
    const found = modelsOverview.models.find(
      (m) => m.id === modelsOverview.activeSemanticModel
    );
    return found?.name || "SigLIP 2";
  }, [modelsOverview, semanticStatus]);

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
    similarAnchor !== null ||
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
      setViewMode("grid");
      setSimilarAnchor(null);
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
    setViewMode("grid");
    setSimilarAnchor(null);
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
    if (!hasActiveRunnableModel) {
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

  const handleTrashImages = async (ids: number[]) => {
    if (ids.length === 0) return;
    try {
      const count = await api.trashImages(ids);
      setSelectedIds((prev) => {
        const next = new Set(prev);
        for (const id of ids) next.delete(id);
        return next;
      });
      if (activeImageId !== null && ids.includes(activeImageId)) {
        setActiveImageId(null);
        setActiveDetail(null);
        if (viewMode === "canvas") setViewMode("grid");
      }
      if (similarAnchor && ids.includes(similarAnchor.id)) {
        setSimilarAnchor(null);
      }
      await refreshSidebarMeta();
      await runSearch();
      showToast(
        count === 1
          ? t("toast.trashedOne")
          : t("toast.trashedMany", { count })
      );
    } catch (err) {
      showToast(t("toast.error", { error: String(err) }));
    }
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
    <div
      onContextMenu={(e) => {
        const tag = (e.target as HTMLElement | null)?.tagName;
        if (tag === "INPUT" || tag === "TEXTAREA") return;
        e.preventDefault();
      }}
      className="h-screen w-screen flex flex-col bg-[#111113] text-[#e6e7eb] overflow-hidden"
    >
      {/* Custom Frameless Dark Titlebar */}
      <TitleBar
        subtitle={locationTitle}
        updateVersion={pendingUpdate?.version ?? null}
        onClickUpdate={() => {
          setSettingsTab("general");
          setShowSettings(true);
        }}
      />

      {/* Main 3-Pane Workspace */}
      <div className="flex-1 flex min-h-0 overflow-hidden">
        {/* Left Navigation & Folders Rail */}
        {!leftCollapsed && (
          <>
            <SidebarLeft
              width={leftWidth}
              folders={folders}
              activeFolderId={activeFolderId}
              onSelectFolder={(fid) => {
                setViewMode("grid");
                setSimilarAnchor(null);
                setActiveSmartViewId(null);
                setRatingFilter(null);
                setHasOcrFilter(null);
                setTagStatusFilter(null);
                setActiveFolderId(fid);
              }}
              onAddFolder={handleAddFolder}
              onRescanFolder={async (fid) => {
                const folderObj = folders.find((f) => f.id === fid);
                const shortName =
                  folderObj?.path.split(/[\\/]/).filter(Boolean).pop() ||
                  folderObj?.path ||
                  "";
                lastScanRefreshRef.current = { ts: Date.now(), added: 0 };
                setScanProgress({
                  folderId: fid,
                  folderName: shortName,
                  processed: 0,
                  total: 0,
                  added: 0,
                  currentFile: "",
                  done: false,
                });
                try {
                  const s = await api.rescanFolder(fid);
                  await refreshSidebarMeta();
                  await runSearch();
                  showToast(
                    t("toast.folderRescanned", {
                      added: s.added,
                      removed: s.removed,
                    })
                  );
                } catch (err) {
                  showToast(t("toast.error", { error: String(err) }));
                } finally {
                  setScanProgress(null);
                }
              }}
              onRemoveFolder={async (fid) => {
                const removedImageIds = new Set(
                  images
                    .filter((img) => img.folderId === fid)
                    .map((img) => img.id)
                );
                await api.removeFolder(fid);
                if (activeFolderId === fid) {
                  setActiveFolderId(null);
                }
                if (
                  (activeDetail && activeDetail.folderId === fid) ||
                  (activeImageId !== null && removedImageIds.has(activeImageId))
                ) {
                  setActiveImageId(null);
                  setActiveDetail(null);
                  if (viewMode === "canvas") setViewMode("grid");
                }
                if (removedImageIds.size > 0) {
                  setSelectedIds((prev) => {
                    const next = new Set(prev);
                    for (const id of removedImageIds) next.delete(id);
                    return next;
                  });
                  if (similarAnchor && removedImageIds.has(similarAnchor.id)) {
                    setSimilarAnchor(null);
                  }
                }
                await refreshSidebarMeta();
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
                setViewMode("grid");
                setSimilarAnchor(null);
                setRequiredTags((prev) =>
                  prev.includes(tag)
                    ? prev.filter((tg) => tg !== tag)
                    : [...prev, tag]
                );
              }}
              onRenameOrMergeTag={async (oldName, newName, saveAsAlias) => {
                try {
                  const count = await api.renameOrMergeLibraryTag(
                    oldName,
                    newName,
                    saveAsAlias
                  );
                  setRequiredTags((prev) =>
                    Array.from(
                      new Set(
                        prev.map((tg) => (tg === oldName ? newName : tg))
                      )
                    )
                  );
                  await refreshSidebarMeta();
                  await runSearch();
                  refreshActiveDetail();
                  showToast(
                    t("toast.tagMerged", { count, old: oldName, new: newName })
                  );
                } catch (err) {
                  showToast(t("toast.error", { error: String(err) }));
                }
              }}
              onBlacklistTag={async (tagName) => {
                try {
                  const removed = await api.blacklistLibraryTag(tagName);
                  setRequiredTags((prev) =>
                    prev.filter((tg) => tg !== tagName)
                  );
                  await refreshSidebarMeta();
                  await runSearch();
                  refreshActiveDetail();
                  showToast(
                    t("toast.tagBlacklisted", { tag: tagName, count: removed })
                  );
                } catch (err) {
                  showToast(t("toast.error", { error: String(err) }));
                }
              }}
              queueStats={queueStats}
              activeProvider={
                modelsOverview?.activeProvider || "DirectML · Ready"
              }
              gpuInfo={modelsOverview?.gpu ?? null}
              onQueueUntagged={async () => {
                if (!hasActiveRunnableModel) {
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
              onUnloadVram={handleUnloadVram}
              onFilterFailed={() => {
                setViewMode("grid");
                setSimilarAnchor(null);
                setActiveSmartViewId(null);
                setRatingFilter(null);
                setHasOcrFilter(null);
                setTagStatusFilter((prev) =>
                  prev === "error" ? null : "error"
                );
              }}
              isFilteringFailed={tagStatusFilter === "error"}
              scanProgress={scanProgress}
            />
            <div
              onMouseDown={(e) => {
                e.preventDefault();
                startResize("left", e.clientX);
              }}
              onDoubleClick={() => {
                setLeftWidth(256);
                try {
                  localStorage.setItem("tagall.ui.leftWidth", "256");
                } catch {}
              }}
              className={`w-1 shrink-0 cursor-col-resize transition-colors z-30 ${
                resizingSide === "left"
                  ? "bg-indigo-500/70"
                  : "bg-transparent hover:bg-indigo-500/40"
              }`}
            />
          </>
        )}

        {/* Center Column: Top Bar + Virtualized Masonry Gallery OR Detail Canvas + Selection Bar */}
        <div className="relative flex-1 flex flex-col min-w-0 h-full">
          <TopSearchBar
            locationTitle={locationTitle}
            query={query}
            onQueryChange={(q) => {
              if (viewMode === "canvas") setViewMode("grid");
              if (similarAnchor) setSimilarAnchor(null);
              setQuery(q);
            }}
            semantic={semantic}
            onSemanticChange={(val) => {
              if (viewMode === "canvas") setViewMode("grid");
              if (similarAnchor) setSimilarAnchor(null);
              setSemantic(val);
            }}
            semanticModelStatus={semanticStatus?.status ?? "idle"}
            semanticModelName={activeSemanticModelName}
            isSearching={isSearching}
            requiredTags={requiredTags}
            onRemoveRequiredTag={(tag) => {
              if (viewMode === "canvas") setViewMode("grid");
              setSimilarAnchor(null);
              setRequiredTags((prev) => prev.filter((tg) => tg !== tag));
            }}
            onAddRequiredTag={(tag) => {
              if (viewMode === "canvas") setViewMode("grid");
              setSimilarAnchor(null);
              setRequiredTags((prev) =>
                prev.includes(tag) ? prev : [...prev, tag]
              );
            }}
            similarAnchorName={similarAnchor?.name ?? null}
            onClearSimilar={() => setSimilarAnchor(null)}
            blurNsfw={blurNsfw}
            onBlurNsfwChange={setBlurNsfw}
            hideNsfw={hideNsfw}
            onHideNsfwChange={setHideNsfw}
            thumbSize={thumbSize}
            onThumbSizeChange={setThumbSize}
            totalResults={images.length}
            missingModels={!hasActiveRunnableModel}
            missingEmbeddings={missingEmbeddings}
            onTagView={() => handleTagIds(images.map((i) => i.id))}
            onRenameView={() => openBatchRenameForIds(images.map((i) => i.id))}
            onOpenSettings={() => {
              setSettingsTab(!hasActiveRunnableModel ? "models" : "general");
              setShowSettings(true);
            }}
            onSaveSmartView={handleSaveSmartView}
            leftCollapsed={leftCollapsed}
            onToggleLeftSidebar={toggleLeftSidebar}
            rightCollapsed={rightCollapsed}
            onToggleRightSidebar={toggleRightSidebar}
          />

          {scanProgress && (
            <div className="relative px-5 py-2.5 bg-[#171722] border-b border-indigo-500/20 flex items-center justify-between gap-4 shrink-0 overflow-hidden">
              <div className="flex items-center gap-2.5 min-w-0">
                <Loader2 className="w-4 h-4 text-indigo-400 animate-spin shrink-0" />
                <span className="text-xs font-medium text-zinc-100 truncate">
                  {scanProgress.total > 0
                    ? t("scan.progress", {
                        name: scanProgress.folderName,
                        processed: scanProgress.processed,
                        total: scanProgress.total,
                      })
                    : t("scan.discovering", {
                        name: scanProgress.folderName,
                      })}
                </span>
                {scanProgress.added > 0 && (
                  <span className="px-1.5 py-0.5 rounded bg-indigo-500/20 text-indigo-200 text-[10px] font-medium shrink-0">
                    {t("scan.addedCount", { count: scanProgress.added })}
                  </span>
                )}
              </div>

              <div className="flex items-center gap-3 min-w-0">
                {scanProgress.currentFile && (
                  <span className="text-[11px] font-mono text-zinc-400 truncate max-w-[260px]">
                    {scanProgress.currentFile}
                  </span>
                )}
                {scanProgress.total > 0 && (
                  <span className="text-[11px] font-mono text-indigo-300 shrink-0">
                    {Math.min(
                      100,
                      Math.round(
                        (scanProgress.processed / scanProgress.total) * 100
                      )
                    )}
                    %
                  </span>
                )}
              </div>

              <div className="absolute inset-x-0 bottom-0 h-[2px] bg-white/[0.06]">
                <div
                  className={`h-full bg-indigo-400 transition-all duration-150 ${
                    scanProgress.total === 0 ? "w-1/3 animate-pulse" : ""
                  }`}
                  style={
                    scanProgress.total > 0
                      ? {
                          width: `${Math.min(
                            100,
                            Math.round(
                              (scanProgress.processed / scanProgress.total) *
                                100
                            )
                          )}%`,
                        }
                      : undefined
                  }
                />
              </div>
            </div>
          )}

          <div className="relative flex-1 flex flex-col min-h-0 overflow-hidden">
            <ImageGrid
              images={images}
              hasFolders={folders.length > 0}
              hasActiveSearch={hasActiveSearch}
              activeImageId={activeImageId}
              selectedIds={selectedIds}
              thumbSize={thumbSize}
              blurNsfw={blurNsfw}
              mediaVersion={mediaVersion}
              isScanning={Boolean(scanProgress)}
              isCanvasOpen={Boolean(viewMode === "canvas" && activeDetail)}
              onSelectImage={handleSelectImage}
              onOpenCanvas={handleOpenCanvas}
              onContextMenuImage={(x, y, img) =>
                handleOpenContextMenu(x, y, img.id, img.filePath, img.fileName)
              }
              onDeselectAll={clearSelection}
              onAddFolder={handleAddFolder}
              onClearSearch={() => {
                const hadNonFolderFilter =
                  similarAnchor !== null ||
                  query.trim().length > 0 ||
                  requiredTags.length > 0 ||
                  activeSmartViewId !== null ||
                  ratingFilter !== null ||
                  hasOcrFilter !== null ||
                  tagStatusFilter !== null;
                setSimilarAnchor(null);
                setActiveSmartViewId(null);
                setQuery("");
                setRequiredTags([]);
                setRatingFilter(null);
                setHasOcrFilter(null);
                setTagStatusFilter(null);
                if (!hadNonFolderFilter) {
                  setActiveFolderId(null);
                }
              }}
            />

            {!(viewMode === "canvas" && activeDetail) && (
              <SelectionBar
                selectedCount={selectedIds.size}
                totalBytes={selectedTotalBytes}
                onTagSelected={() => handleTagIds(Array.from(selectedIds))}
                onRenameSelected={() =>
                  openBatchRenameForIds(Array.from(selectedIds))
                }
                onClearOcrSelected={async () => {
                  const ids = Array.from(selectedIds);
                  const cleared = await api.clearBatchOcr(ids);
                  showToast(t("toast.ocrBatchCleared", { count: cleared }));
                  runSearch();
                  if (activeImageId !== null && ids.includes(activeImageId)) {
                    refreshActiveDetail(activeImageId);
                  }
                }}
                onSelectAll={() =>
                  setSelectedIds(new Set(images.map((i) => i.id)))
                }
                onDeselectAll={clearSelection}
              />
            )}

            {viewMode === "canvas" && activeDetail && (
              <div className="absolute inset-0 z-20 flex flex-col">
                <ImageCanvas
                  detail={activeDetail}
                  onBackToGrid={() => setViewMode("grid")}
                  hasPrev={activeIndex > 0}
                  hasNext={activeIndex >= 0 && activeIndex < images.length - 1}
                  modalOpen={
                    showSettings || showRenameModal || Boolean(contextMenu)
                  }
                  onPrev={() => {
                    if (activeIndex > 0) {
                      const prevId = images[activeIndex - 1].id;
                      setActiveImageId(prevId);
                      setSelectedIds((prev) =>
                        prev.size > 1 ? prev : new Set([prevId])
                      );
                    }
                  }}
                  onNext={() => {
                    if (activeIndex >= 0 && activeIndex < images.length - 1) {
                      const nextId = images[activeIndex + 1].id;
                      setActiveImageId(nextId);
                      setSelectedIds((prev) =>
                        prev.size > 1 ? prev : new Set([nextId])
                      );
                    }
                  }}
                  onContextMenuImage={(x, y) =>
                    handleOpenContextMenu(
                      x,
                      y,
                      activeDetail.id,
                      activeDetail.filePath,
                      activeDetail.fileName
                    )
                  }
                  onToast={showToast}
                />
              </div>
            )}
          </div>
        </div>

        {/* Right Refern-Inspired Inspector Sidebar */}
        {!rightCollapsed && (
          <>
            <div
              onMouseDown={(e) => {
                e.preventDefault();
                startResize("right", e.clientX);
              }}
              onDoubleClick={() => {
                setRightWidth(340);
                try {
                  localStorage.setItem("tagall.ui.rightWidth", "340");
                } catch {}
              }}
              className={`w-1 shrink-0 cursor-col-resize transition-colors z-30 ${
                resizingSide === "right"
                  ? "bg-indigo-500/70"
                  : "bg-transparent hover:bg-indigo-500/40"
              }`}
            />
            <InspectorRight
              width={rightWidth}
              detail={activeDetail}
              renameOptions={renameOptions}
              onDetailUpdated={(updated) => {
                if (!updated || updated.id === activeImageIdRef.current) {
                  setActiveDetail(updated);
                }
                runSearch();
                api.autocompleteTags(undefined, 80).then(setTopTags);
              }}
              onMediaRecomputed={(updated) => {
                setMediaVersion(Date.now());
                if (!updated || updated.id === activeImageIdRef.current) {
                  setActiveDetail(updated);
                }
                runSearch();
              }}
              onImageRenamed={(imgId) => {
                refreshActiveDetail(imgId);
                runSearch();
              }}
              onRequeueImage={(imgId) => handleTagIds([imgId])}
              onClickTagSearch={(tag) => {
                setViewMode("grid");
                setSimilarAnchor(null);
                setRequiredTags((prev) =>
                  prev.includes(tag) ? prev : [...prev, tag]
                );
              }}
              onToast={showToast}
            />
          </>
        )}
      </div>

      {/* Custom Dark Right-Click Context Menu */}
      <ContextMenu
        menu={contextMenu}
        onClose={() => setContextMenu(null)}
        onCopyImage={async (imgId) => {
          try {
            await api.copyImageToClipboard(imgId);
            showToast(t("toast.imageCopied"));
          } catch (err) {
            showToast(t("toast.error", { error: String(err) }));
          }
        }}
        onFindSimilar={(imgId, fileName) => {
          setViewMode("grid");
          setSimilarAnchor({ id: imgId, name: fileName });
        }}
        onShowInExplorer={async (filePath) => {
          try {
            await api.revealInExplorer(filePath);
          } catch (err) {
            showToast(t("toast.error", { error: String(err) }));
          }
        }}
        onRetag={(ids) => handleTagIds(ids)}
        onRename={(ids) => {
          setSelectedIds(new Set(ids));
          openBatchRenameForIds(ids);
        }}
        onTrash={handleTrashImages}
      />

      {/* Batch Booru Renamer Modal */}
      <BatchRenameModal
        open={showRenameModal}
        targetImageIds={renameModalIds}
        options={renameOptions}
        lastBatchId={lastBatchId}
        onChangeOptions={setRenameOptions}
        onClose={() => setShowRenameModal(false)}
        onToast={showToast}
        onRenamed={(batchId, count) => {
          if (count > 0) {
            setLastBatchId(batchId);
          }
          showToast(t("toast.renamedMany", { count }));
          runSearch();
          refreshActiveDetail();
        }}
        onBatchUndone={(restored) => {
          setLastBatchId(null);
          showToast(t("toast.batchUndone", { count: restored }));
          runSearch();
          refreshActiveDetail();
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
          refreshActiveDetail();
        }}
        tagRules={tagRules}
        onTagRulesSaved={(res) => {
          setTagRules(res.rules);
          refreshSidebarMeta();
          runSearch();
          refreshActiveDetail();
          showToast(
            t("settings.tagRulesApplied", {
              merged: res.stats.mergedUsages,
              removed: res.stats.blacklistedRemoved,
            })
          );
        }}
        onClose={() => setShowSettings(false)}
        onDownloadModel={handleDownloadModel}
        onSelectTaggerModel={async (modelId) => {
          try {
            const updated = await api.setActiveTaggerModel(modelId);
            setModelsOverview(updated);
            const picked = updated.models.find((m) => m.id === modelId);
            showToast(
              t("settings.taggerPresetSwitched", {
                name: picked?.name || modelId,
              })
            );
          } catch (err) {
            showToast(t("toast.error", { error: String(err) }));
          }
        }}
        onTaggerReindexed={async (count) => {
          await refreshSidebarMeta();
          await runSearch();
          refreshActiveDetail();
          showToast(t("settings.retagDone", { count }));
        }}
        onSelectSemanticModel={async (modelId) => {
          try {
            const updated = await api.setActiveSemanticModel(modelId);
            setModelsOverview(updated);
            await runSearch();
            const picked = updated.models.find((m) => m.id === modelId);
            showToast(
              t("settings.presetSwitched", {
                name: picked?.name || modelId,
              })
            );
          } catch (err) {
            showToast(t("toast.error", { error: String(err) }));
          }
        }}
        onSemanticReindexed={async (count) => {
          await refreshSidebarMeta();
          await runSearch();
          refreshActiveDetail();
          showToast(t("settings.reindexDone", { count }));
        }}
        onChangeModelsDir={async (newPath) => {
          const updated = await api.setCustomModelsDir(newPath);
          setModelsOverview(updated);
          showToast(t("settings.modelsDirUpdated"));
        }}
        onUnloadVram={handleUnloadVram}
        onMediaExtrasRecomputed={(count) => {
          setMediaVersion(Date.now());
          showToast(t("settings.recomputeDone", { count }));
          runSearch();
          refreshActiveDetail();
        }}
        onDatabaseCleared={async () => {
          setSimilarAnchor(null);
          setActiveFolderId(null);
          setActiveSmartViewId(null);
          setQuery("");
          setRatingFilter(null);
          setHasOcrFilter(null);
          setTagStatusFilter(null);
          setRequiredTags([]);
          setSelectedIds(new Set());
          setRenameModalIds([]);
          setActiveImageId(null);
          setActiveDetail(null);
          setImages([]);
          setFolders([]);
          setTopTags([]);
          setLastBatchId(null);
          setViewMode("grid");
          setMediaVersion(Date.now());
          await refreshSidebarMeta();
          await runSearch();
        }}
        onToast={showToast}
        runtimeInfo={runtimeInfo}
        pendingUpdate={pendingUpdate}
        checkingUpdate={checkingUpdate}
        installingUpdate={installingUpdate}
        updateProgressPct={updateProgressPct}
        updateCheckedUpToDate={updateCheckedUpToDate}
        autoCheckUpdates={autoCheckUpdates}
        onToggleAutoCheckUpdates={(enabled) => {
          setAutoCheckUpdates(enabled);
          try {
            localStorage.setItem(
              "tagall.ui.autoCheckUpdates",
              enabled ? "1" : "0"
            );
          } catch {}
        }}
        onCheckForUpdates={() => handleCheckForUpdates(false)}
        onInstallUpdate={handleInstallUpdate}
      />

      {/* Floating Toast Notification */}
      {toast && (
        <div
          style={{ right: `${rightCollapsed ? 20 : rightWidth + 16}px` }}
          className="fixed bottom-5 z-50 px-3.5 py-2 rounded-lg bg-[#222228] border border-white/[0.1] text-xs text-zinc-100 shadow-2xl"
        >
          {toast}
        </div>
      )}
    </div>
  );
};

export default App;
