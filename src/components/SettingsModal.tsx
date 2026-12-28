import React, { useEffect, useRef, useState } from "react";
import {
  ArrowDownCircle,
  CheckCircle2,
  Cpu,
  Download,
  ExternalLink,
  FileText,
  FolderOpen,
  Globe,
  HardDrive,
  Loader2,
  RefreshCw,
  Sliders,
  Sparkles,
  Tag,
  Trash2,
  X,
} from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, formatBytes } from "../lib/tauri";
import { RELEASES_LATEST_URL, type PendingUpdateInfo } from "../lib/updater";
import { useI18n } from "../i18n";
import type {
  AppRuntimeInfo,
  CustomConceptsDto,
  DownloadProgressEvent,
  ModelInfoDto,
  ModelsOverviewDto,
  SemanticReindexProgress,
  TagRules,
  TagRulesSaveResponse,
  TagThresholds,
} from "../types/models";

export type SettingsTab = "general" | "models" | "tagging" | "library";

const DEFAULT_THRESHOLDS: TagThresholds = {
  generalActive: 0.5,
  generalUncertain: 0.25,
  characterActive: 0.75,
  characterUncertain: 0.5,
};

const DEFAULT_TAG_RULES: TagRules = {
  aliasesText: "fake_screenshot = screenshot",
  blacklistText: [
    "commentary_request",
    "commentary",
    "english_commentary",
    "symbol_only_commentary",
    "partial_commentary",
    "mixed_language_commentary",
    "translation_request",
    "check_translation",
    "rough_translation",
    "partially_translated",
    "hard_translated",
    "bad_id",
    "bad_pixiv_id",
    "bad_twitter_id",
    "bad_source",
    "md5_mismatch",
    "third_party_edit",
    "sample_watermark",
    "duplicate",
    "pixel_perfect_duplicate",
    "lowres",
  ].join("\n"),
};

function formatApproxSize(mb: number): string {
  if (mb >= 1000) {
    return `~${(mb / 1000).toFixed(2)} GB`;
  }
  return `~${mb} MB`;
}

const BYTES_PER_GIB = 1024 * 1024 * 1024;

function shortBudgetModelName(id: string, fallback: string): string {
  switch (id) {
    case "pixai_v1":
      return "PixAI v1.0";
    case "camie_v2":
      return "Camie v2";
    case "wd_eva02_v3":
      return "WD EVA02 v3";
    case "caformer_b36":
      return "CAFormer B36";
    case "pp_ocrv6s":
      return "OCR";
    case "siglip2_giant":
      return "SigLIP Giant";
    case "siglip2_so400m_512":
      return "SigLIP So400m 512";
    case "siglip2_so400m":
      return "SigLIP So400m";
    case "siglip2_large":
      return "SigLIP Large";
    case "siglip2_base":
      return "SigLIP Base";
    default:
      return fallback;
  }
}

interface SettingsModalProps {
  open: boolean;
  initialTab?: SettingsTab;
  overview: ModelsOverviewDto | null;
  downloadingId: string | null;
  progress: DownloadProgressEvent | null;
  thresholds: TagThresholds;
  onThresholdsChanged: (next: TagThresholds) => void;
  tagRules: TagRules;
  onTagRulesSaved: (res: TagRulesSaveResponse) => void;
  onClose: () => void;
  onDownloadModel: (modelId: string) => void;
  onSelectTaggerModel: (modelId: string) => Promise<void>;
  onTaggerReindexed: (count: number) => void;
  onSelectSemanticModel: (modelId: string) => Promise<void>;
  onSemanticReindexed: (count: number) => void;
  onChangeModelsDir: (newPath: string) => void;
  onUnloadVram: () => void;
  onMediaExtrasRecomputed: (count: number) => void;
  onDatabaseCleared: () => void;
  onToast: (msg: string) => void;
  runtimeInfo?: AppRuntimeInfo | null;
  pendingUpdate?: PendingUpdateInfo | null;
  checkingUpdate?: boolean;
  installingUpdate?: boolean;
  updateProgressPct?: number | null;
  updateCheckedUpToDate?: boolean;
  autoCheckUpdates?: boolean;
  onToggleAutoCheckUpdates?: (enabled: boolean) => void;
  onCheckForUpdates?: () => void;
  onInstallUpdate?: () => void;
}

export const SettingsModal: React.FC<SettingsModalProps> = ({
  open,
  initialTab = "general",
  overview,
  downloadingId,
  progress,
  thresholds,
  onThresholdsChanged,
  tagRules,
  onTagRulesSaved,
  onClose,
  onDownloadModel,
  onSelectTaggerModel,
  onTaggerReindexed,
  onSelectSemanticModel,
  onSemanticReindexed,
  onChangeModelsDir,
  onUnloadVram,
  onMediaExtrasRecomputed,
  onDatabaseCleared,
  onToast,
  runtimeInfo,
  pendingUpdate,
  checkingUpdate = false,
  installingUpdate = false,
  updateProgressPct = null,
  updateCheckedUpToDate = false,
  autoCheckUpdates = true,
  onToggleAutoCheckUpdates,
  onCheckForUpdates,
  onInstallUpdate,
}) => {
  const { lang, setLang, t } = useI18n();
  const [tab, setTab] = useState<SettingsTab>(initialTab);
  const [draftThresholds, setDraftThresholds] =
    useState<TagThresholds>(thresholds);
  const [draftRules, setDraftRules] = useState<TagRules>(tagRules);
  const [savingRules, setSavingRules] = useState(false);

  const [customConcepts, setCustomConcepts] =
    useState<CustomConceptsDto | null>(null);
  const [draftCustomText, setDraftCustomText] = useState("");
  const [savingCustom, setSavingCustom] = useState(false);

  const [reindexingTagger, setReindexingTagger] = useState(false);
  const [taggerReindexProgress, setTaggerReindexProgress] =
    useState<SemanticReindexProgress | null>(null);

  const [reindexingSemantic, setReindexingSemantic] = useState(false);
  const [reindexProgress, setReindexProgress] =
    useState<SemanticReindexProgress | null>(null);
  const [hoveredModelId, setHoveredModelId] = useState<string | null>(null);

  const [recomputing, setRecomputing] = useState(false);
  const [confirmClearDb, setConfirmClearDb] = useState(false);
  const [clearingDb, setClearingDb] = useState(false);
  const debounceRef = useRef<number | null>(null);
  const wasOpenRef = useRef(false);

  useEffect(() => {
    if (open && !wasOpenRef.current) {
      wasOpenRef.current = true;
      setTab(initialTab);
      setDraftThresholds(thresholds);
      setDraftRules(tagRules);
      setConfirmClearDb(false);
      api
        .getCustomConcepts()
        .then((dto) => {
          setCustomConcepts(dto);
          setDraftCustomText(dto.text);
        })
        .catch(() => {});
    } else if (!open && wasOpenRef.current) {
      wasOpenRef.current = false;
      if (debounceRef.current !== null) {
        window.clearTimeout(debounceRef.current);
        debounceRef.current = null;
      }
    }
  }, [open, initialTab, thresholds, tagRules]);

  useEffect(() => {
    return () => {
      if (debounceRef.current !== null) {
        window.clearTimeout(debounceRef.current);
      }
    };
  }, []);

  useEffect(() => {
    if (!open) return;
    const unlistenSem = listen<SemanticReindexProgress>(
      "models://reindex-progress",
      (ev) => {
        setReindexProgress(ev.payload);
      }
    );
    const unlistenTag = listen<SemanticReindexProgress>(
      "models://tagger-reindex-progress",
      (ev) => {
        setTaggerReindexProgress(ev.payload);
      }
    );
    return () => {
      unlistenSem.then((un) => un());
      unlistenTag.then((un) => un());
    };
  }, [open]);

  if (!open) return null;

  const commitThresholds = (next: TagThresholds) => {
    setDraftThresholds(next);
    if (debounceRef.current) {
      window.clearTimeout(debounceRef.current);
    }
    debounceRef.current = window.setTimeout(async () => {
      try {
        const saved = await api.setTagThresholds(next);
        onThresholdsChanged(saved);
        onToast(t("settings.thresholdsSaved"));
      } catch (err) {
        onToast(t("toast.error", { error: String(err) }));
      }
    }, 300);
  };

  const updateField = (key: keyof TagThresholds, rawVal: number) => {
    const val = Math.min(0.99, Math.max(0.15, Number(rawVal.toFixed(2))));
    const next = { ...draftThresholds, [key]: val };
    if (key === "generalActive" && next.generalUncertain > val) {
      next.generalUncertain = val;
    }
    if (key === "generalUncertain" && val > next.generalActive) {
      next.generalActive = val;
    }
    if (key === "characterActive" && next.characterUncertain > val) {
      next.characterUncertain = val;
    }
    if (key === "characterUncertain" && val > next.characterActive) {
      next.characterActive = val;
    }
    commitThresholds(next);
  };

  const handlePickModelsFolder = async () => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
      title: t("settings.chooseModelsDirTitle"),
    });
    if (typeof selected === "string" && selected.trim()) {
      onChangeModelsDir(selected);
    }
  };

  const handleRunTaggerReindex = async (forceAll: boolean) => {
    if (reindexingTagger) return;
    setReindexingTagger(true);
    setTaggerReindexProgress(null);
    try {
      const updated = await api.reindexTaggerTags(forceAll);
      onTaggerReindexed(updated);
    } catch (err) {
      onToast(t("toast.error", { error: String(err) }));
    } finally {
      setReindexingTagger(false);
      setTaggerReindexProgress(null);
    }
  };

  const handleRunSemanticReindex = async (forceAll: boolean) => {
    if (reindexingSemantic) return;
    setReindexingSemantic(true);
    setReindexProgress(null);
    try {
      const updated = await api.reindexSemanticEmbeddings(forceAll);
      onSemanticReindexed(updated);
    } catch (err) {
      onToast(t("toast.error", { error: String(err) }));
    } finally {
      setReindexingSemantic(false);
      setReindexProgress(null);
    }
  };

  const handleSaveCustomConcepts = async (andRescanLibrary: boolean) => {
    setSavingCustom(true);
    try {
      const saved = await api.setCustomConcepts(draftCustomText);
      setCustomConcepts(saved);
      setDraftCustomText(saved.text);
      onToast(t("settings.customTagsSaved", { count: saved.customCount }));
      if (andRescanLibrary) {
        await handleRunSemanticReindex(true);
      }
    } catch (err) {
      onToast(t("toast.error", { error: String(err) }));
    } finally {
      setSavingCustom(false);
    }
  };

  const handleRecomputeAll = async () => {
    setRecomputing(true);
    try {
      const count = await api.recomputeMediaExtras(null);
      onMediaExtrasRecomputed(count);
    } catch (err) {
      onToast(t("toast.error", { error: String(err) }));
    } finally {
      setRecomputing(false);
    }
  };

  const handleClearDatabase = async () => {
    setClearingDb(true);
    try {
      await api.clearLibraryDatabase();
      setConfirmClearDb(false);
      onDatabaseCleared();
      onToast(t("settings.clearDbDone"));
    } catch (err) {
      onToast(t("toast.error", { error: String(err) }));
    } finally {
      setClearingDb(false);
    }
  };

  const modelLabel = (m: ModelInfoDto) => {
    const key = `models.${m.id}.name`;
    return t(key) !== key ? t(key) : m.name;
  };

  const modelDesc = (m: ModelInfoDto) => {
    const key = `models.${m.id}.desc`;
    return t(key) !== key ? t(key) : m.description;
  };

  const taggerModels =
    overview?.models.filter((m) => m.role === "tagger") ?? [];
  const activeTaggerObj = taggerModels.find(
    (m) => m.id === overview?.activeTaggerModel
  );
  const missingForActiveTagger = overview
    ? Math.max(0, overview.totalImages - overview.indexedForActiveTagger)
    : 0;

  const coreModels =
    overview?.models.filter((m) => m.role === "ocr") ?? [];
  const semanticModels =
    overview?.models.filter((m) => m.role === "semantic") ?? [];
  const activeSemanticObj = semanticModels.find(
    (m) => m.id === overview?.activeSemanticModel
  );
  const missingForActive = overview
    ? Math.max(0, overview.totalImages - overview.indexedForActiveModel)
    : 0;

  // Peak VRAM budget calculation + real-time hover preview + DXGI traffic-light status
  const ocrModelObj = coreModels.find((m) => m.id === "pp_ocrv6s") ?? coreModels[0];
  const anyModelInstalled =
    overview?.models.some((m) => m.installed) ?? false;
  const hoveredModelObj = hoveredModelId
    ? overview?.models.find((m) => m.id === hoveredModelId) ?? null
    : null;

  const baseTaggerObj = activeTaggerObj ?? taggerModels[taggerModels.length - 1];
  const baseSemObj =
    activeSemanticObj ?? semanticModels[semanticModels.length - 1];
  const baseIncludeOcr = anyModelInstalled
    ? Boolean(ocrModelObj?.installed)
    : Boolean(ocrModelObj);

  const effTaggerObj =
    hoveredModelObj?.role === "tagger" ? hoveredModelObj : baseTaggerObj;
  const effSemObj =
    hoveredModelObj?.role === "semantic" ? hoveredModelObj : baseSemObj;
  const effIncludeOcr =
    hoveredModelObj?.role === "ocr" ? true : baseIncludeOcr;

  const modelVramGb = (m?: ModelInfoDto | null) =>
    m ? (m.vramMb || 0) / 1000 : 0;

  const gpuInfo = overview?.gpu ?? null;
  const gpuTotalGb =
    gpuInfo && gpuInfo.totalBytes > 0
      ? gpuInfo.totalBytes / BYTES_PER_GIB
      : null;
  const gpuSystemGb =
    gpuInfo && gpuTotalGb !== null
      ? Math.max(0, gpuInfo.systemUsedBytes / BYTES_PER_GIB)
      : null;
  const gpuAppGb =
    gpuInfo && gpuTotalGb !== null
      ? Math.max(0, gpuInfo.appUsedBytes / BYTES_PER_GIB)
      : null;
  const gpuOtherAppsGb =
    gpuInfo && gpuTotalGb !== null
      ? Math.max(0, gpuInfo.otherAppsBytes / BYTES_PER_GIB)
      : 0;
  const gpuFreeGb =
    gpuTotalGb !== null && gpuSystemGb !== null
      ? Math.max(0, gpuTotalGb - gpuSystemGb)
      : null;

  const baseEstimatedTagallGb =
    modelVramGb(baseTaggerObj) +
    modelVramGb(baseSemObj) +
    (baseIncludeOcr ? modelVramGb(ocrModelObj) : 0);

  const effEstimatedTagallGb =
    modelVramGb(effTaggerObj) +
    modelVramGb(effSemObj) +
    (effIncludeOcr ? modelVramGb(ocrModelObj) : 0);

  // When active models are already loaded in GPU VRAM, anchor directly to live DXGI `gpuAppGb`
  // plus calibrated estimates for any not-yet-loaded active models, and add only the preset delta on hover.
  const taggerLoaded = Boolean(baseTaggerObj?.loaded);
  const semLoaded = Boolean(baseSemObj?.loaded);
  const ocrLoaded = Boolean(baseIncludeOcr && ocrModelObj?.loaded);
  const anyActiveLoaded =
    (taggerLoaded || semLoaded || ocrLoaded) &&
    gpuAppGb !== null &&
    gpuAppGb >= 0.05;

  const unloadedActiveEstGb =
    (baseTaggerObj && !taggerLoaded ? modelVramGb(baseTaggerObj) : 0) +
    (baseSemObj && !semLoaded ? modelVramGb(baseSemObj) : 0) +
    (baseIncludeOcr && ocrModelObj && !ocrLoaded
      ? modelVramGb(ocrModelObj)
      : 0);

  const tagallCurrentPeakGb =
    anyActiveLoaded && gpuAppGb !== null
      ? gpuAppGb + unloadedActiveEstGb
      : baseEstimatedTagallGb;

  const hoverDeltaGb = effEstimatedTagallGb - baseEstimatedTagallGb;
  const tagallPreviewPeakGb = Math.max(0, tagallCurrentPeakGb + hoverDeltaGb);

  const currentPeakGb = gpuOtherAppsGb + tagallCurrentPeakGb;
  const previewPeakGb = gpuOtherAppsGb + tagallPreviewPeakGb;

  const hasHoverDelta = Math.abs(previewPeakGb - currentPeakGb) >= 0.05;
  const effectivePeakGb = hasHoverDelta ? previewPeakGb : currentPeakGb;

  const vramRatio =
    gpuTotalGb && gpuTotalGb > 0 ? effectivePeakGb / gpuTotalGb : null;
  const vramTier: "green" | "amber" | "red" | "neutral" =
    vramRatio === null
      ? "neutral"
      : vramRatio >= 0.9
      ? "red"
      : vramRatio >= 0.75
      ? "amber"
      : "green";

  const otherAppsBarPct =
    gpuTotalGb && gpuTotalGb > 0
      ? Math.min(100, (gpuOtherAppsGb / gpuTotalGb) * 100)
      : 0;
  const solidTagallPeakGb =
    hasHoverDelta && tagallPreviewPeakGb < tagallCurrentPeakGb
      ? tagallPreviewPeakGb
      : tagallCurrentPeakGb;
  const solidTagallBarPct =
    gpuTotalGb && gpuTotalGb > 0
      ? Math.min(
          Math.max(0, 100 - otherAppsBarPct),
          (solidTagallPeakGb / gpuTotalGb) * 100
        )
      : 0;
  const ghostDeltaBarPct =
    hasHoverDelta &&
    tagallPreviewPeakGb > tagallCurrentPeakGb &&
    gpuTotalGb &&
    gpuTotalGb > 0
      ? Math.min(
          Math.max(0, 100 - otherAppsBarPct - solidTagallBarPct),
          ((tagallPreviewPeakGb - tagallCurrentPeakGb) / gpuTotalGb) * 100
        )
      : 0;

  const vramTooltipText =
    gpuInfo &&
    gpuTotalGb !== null &&
    gpuSystemGb !== null &&
    gpuAppGb !== null &&
    gpuFreeGb !== null
      ? t("sidebar.vramTooltip", {
          gpu: gpuInfo.adapterName,
          system: gpuSystemGb.toFixed(2),
          total: gpuTotalGb.toFixed(2),
          app: gpuAppGb.toFixed(2),
          other: gpuOtherAppsGb.toFixed(2),
          free: gpuFreeGb.toFixed(2),
        })
      : undefined;

  const tabs: { id: SettingsTab; label: string; icon: React.ReactNode }[] = [
    {
      id: "general",
      label: t("settings.tabGeneral"),
      icon: <Globe className="w-4 h-4" />,
    },
    {
      id: "models",
      label: t("settings.tabModels"),
      icon: <Cpu className="w-4 h-4" />,
    },
    {
      id: "tagging",
      label: t("settings.tabTagging"),
      icon: <Sliders className="w-4 h-4" />,
    },
    {
      id: "library",
      label: t("settings.tabLibrary"),
      icon: <RefreshCw className="w-4 h-4" />,
    },
  ];

  const sliders: { key: keyof TagThresholds; label: string }[] = [
    { key: "generalActive", label: t("settings.generalActive") },
    { key: "generalUncertain", label: t("settings.generalUncertain") },
    { key: "characterActive", label: t("settings.characterActive") },
    { key: "characterUncertain", label: t("settings.characterUncertain") },
  ];

  return (
    <div
      className="fixed inset-0 z-50 bg-black/75 backdrop-blur-xs flex items-center justify-center p-4"
      onClick={onClose}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-[90vw] max-w-[1100px] h-[82vh] max-h-[780px] min-h-[560px] bg-[#17171a] border border-white/[0.08] rounded-xl shadow-2xl overflow-hidden flex flex-col"
      >
        {/* Header */}
        <div className="px-5 py-3.5 border-b border-white/[0.06] flex items-center justify-between shrink-0">
          <h2 className="text-sm font-semibold text-zinc-100">
            {t("settings.title")}
          </h2>
          <button
            type="button"
            onClick={onClose}
            className="p-1 rounded-md text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.06] cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Body: Left Tab Rail + Content */}
        <div className="flex flex-1 min-h-0">
          <nav className="w-48 border-r border-white/[0.06] bg-[#141416] p-2.5 space-y-1 shrink-0">
            {tabs.map((item) => {
              const active = tab === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setTab(item.id)}
                  className={`w-full h-9 px-3 rounded-lg text-[13px] flex items-center gap-2.5 transition-colors cursor-pointer ${
                    active
                      ? "bg-white/[0.08] text-white font-medium"
                      : "text-zinc-400 hover:bg-white/[0.04] hover:text-zinc-200"
                  }`}
                >
                  {item.icon}
                  <span>{item.label}</span>
                </button>
              );
            })}
          </nav>

          <div className="flex-1 overflow-y-auto p-5 space-y-5">
            {tab === "general" && (
              <div className="space-y-6">
                <div className="space-y-3">
                  <div>
                    <div className="text-sm font-medium text-zinc-100">
                      {t("settings.language")}
                    </div>
                    <p className="text-xs text-zinc-400 mt-1">
                      {t("settings.languageDesc")}
                    </p>
                  </div>
                  <div className="inline-flex p-1 rounded-lg bg-[#111113] border border-white/[0.06]">
                    {(["en", "de"] as const).map((code) => (
                      <button
                        key={code}
                        type="button"
                        onClick={() => setLang(code)}
                        className={`px-4 py-1.5 rounded-md text-xs font-medium transition-colors cursor-pointer ${
                          lang === code
                            ? "bg-white/[0.1] text-white"
                            : "text-zinc-400 hover:text-zinc-200"
                        }`}
                      >
                        {code === "en"
                          ? t("settings.langEn")
                          : t("settings.langDe")}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="h-px bg-white/[0.06]" />

                {/* App Auto-Updater Section */}
                <div className="p-4 rounded-xl bg-[#111113] border border-white/[0.06] space-y-3.5">
                  <div className="flex items-start justify-between gap-3">
                    <div>
                      <div className="text-sm font-medium text-zinc-100 flex items-center gap-2">
                        <span>{t("updater.sectionTitle")}</span>
                        {runtimeInfo?.portable && (
                          <span className="px-1.5 py-0.5 rounded bg-amber-500/15 border border-amber-500/30 text-amber-300 text-[10px] font-mono">
                            {t("updater.portableBadge")}
                          </span>
                        )}
                      </div>
                      <p className="text-xs text-zinc-400 mt-0.5 font-mono">
                        {t("updater.currentVersion", {
                          version: runtimeInfo?.version || "—",
                        })}
                      </p>
                    </div>

                    {onCheckForUpdates && (
                      <button
                        type="button"
                        disabled={checkingUpdate || installingUpdate}
                        onClick={onCheckForUpdates}
                        className="px-3 py-1.5 rounded-lg bg-white/[0.07] hover:bg-white/[0.12] disabled:opacity-45 text-xs font-medium text-zinc-100 inline-flex items-center gap-1.5 transition-colors cursor-pointer shrink-0"
                      >
                        <RefreshCw
                          className={`w-3.5 h-3.5 ${
                            checkingUpdate ? "animate-spin" : ""
                          }`}
                        />
                        <span>
                          {checkingUpdate
                            ? t("updater.checking")
                            : t("updater.checkNow")}
                        </span>
                      </button>
                    )}
                  </div>

                  {onToggleAutoCheckUpdates && (
                    <label className="flex items-center gap-2 text-xs text-zinc-300 cursor-pointer select-none">
                      <input
                        type="checkbox"
                        checked={autoCheckUpdates}
                        onChange={(e) =>
                          onToggleAutoCheckUpdates(e.target.checked)
                        }
                        className="accent-indigo-500"
                      />
                      <span>{t("updater.autoCheck")}</span>
                    </label>
                  )}

                  {pendingUpdate ? (
                    <div className="p-3.5 rounded-lg bg-emerald-500/[0.08] border border-emerald-500/25 space-y-2.5">
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-xs font-semibold text-emerald-200 flex items-center gap-1.5">
                          <ArrowDownCircle className="w-4 h-4 text-emerald-400 shrink-0" />
                          {t("updater.availableTitle", {
                            version: pendingUpdate.version,
                          })}
                        </span>
                      </div>

                      {pendingUpdate.body && (
                        <div className="text-[11px] text-zinc-300 whitespace-pre-wrap max-h-44 overflow-y-auto bg-black/25 rounded-md p-2.5 leading-relaxed">
                          {pendingUpdate.body}
                        </div>
                      )}

                      {runtimeInfo?.portable ? (
                        <div className="space-y-2">
                          <p className="text-[11px] text-amber-200/90 leading-relaxed">
                            {t("updater.portableHint")}
                          </p>
                          <button
                            type="button"
                            onClick={() => openUrl(RELEASES_LATEST_URL)}
                            className="px-3.5 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-xs font-medium text-white inline-flex items-center gap-1.5 transition-colors cursor-pointer"
                          >
                            <ExternalLink className="w-3.5 h-3.5" />
                            <span>{t("updater.openPortableRelease")}</span>
                          </button>
                        </div>
                      ) : (
                        <div className="space-y-2">
                          {installingUpdate && (
                            <div className="h-1.5 w-full rounded-full bg-white/[0.08] overflow-hidden">
                              <div
                                className={`h-full bg-emerald-400 transition-all duration-150 ${
                                  updateProgressPct === null
                                    ? "w-1/2 animate-pulse"
                                    : ""
                                }`}
                                style={
                                  updateProgressPct !== null
                                    ? { width: `${updateProgressPct}%` }
                                    : undefined
                                }
                              />
                            </div>
                          )}
                          <button
                            type="button"
                            disabled={installingUpdate}
                            onClick={onInstallUpdate}
                            className="px-3.5 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 disabled:opacity-60 text-xs font-medium text-white inline-flex items-center gap-1.5 transition-colors cursor-pointer"
                          >
                            {installingUpdate ? (
                              <>
                                <Loader2 className="w-3.5 h-3.5 animate-spin" />
                                <span>
                                  {updateProgressPct !== null &&
                                  updateProgressPct < 100
                                    ? t("updater.installing", {
                                        percent: updateProgressPct,
                                      })
                                    : t("updater.restarting")}
                                </span>
                              </>
                            ) : (
                              <>
                                <Download className="w-3.5 h-3.5" />
                                <span>{t("updater.installRestart")}</span>
                              </>
                            )}
                          </button>
                        </div>
                      )}
                    </div>
                  ) : (
                    updateCheckedUpToDate && (
                      <div className="flex items-center gap-1.5 text-xs text-emerald-300/90">
                        <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                        <span>
                          {t("updater.upToDate", {
                            version: runtimeInfo?.version || "—",
                          })}
                        </span>
                      </div>
                    )
                  )}
                </div>
              </div>
            )}

            {tab === "models" && overview && (
              <div className="space-y-5">
                {/* Sticky Top Bar: Engine, Models Directory & Real-Time DXGI VRAM Budget */}
                <div className="sticky -top-5 z-20 -mx-5 -mt-5 px-5 pt-4 pb-3.5 bg-[#17171a]/95 backdrop-blur-md border-b border-white/[0.08] shadow-[0_10px_28px_rgba(0,0,0,0.45)]">
                  <div className="p-3.5 rounded-lg bg-[#111113] border border-white/[0.06] space-y-2.5 text-xs">
                    <div className="flex items-center justify-between gap-2 flex-wrap">
                      <div className="flex items-center gap-2 flex-wrap">
                        <span className="text-zinc-400">
                          {t("settings.engineLabel")}{" "}
                          <strong className="text-emerald-300">
                            ONNX Runtime ({overview.activeProvider})
                          </strong>
                        </span>
                        {gpuSystemGb !== null &&
                          gpuTotalGb !== null &&
                          gpuAppGb !== null && (
                            <span
                              title={vramTooltipText}
                              className="px-1.5 py-0.5 rounded bg-white/[0.05] border border-white/[0.07] text-[10px] font-mono text-zinc-300"
                            >
                              {t("settings.vramLiveSummary", {
                                system: gpuSystemGb.toFixed(1),
                                total: gpuTotalGb.toFixed(1),
                                app: gpuAppGb.toFixed(1),
                              })}
                            </span>
                          )}
                      </div>
                      <div className="flex items-center gap-1.5">
                        <button
                          type="button"
                          onClick={onUnloadVram}
                          className="px-2.5 py-1 rounded-md bg-white/[0.06] hover:bg-white/[0.1] text-zinc-300 text-[11px] cursor-pointer"
                        >
                          {t("settings.freeVram")}
                        </button>
                      </div>
                    </div>

                    {/* VRAM Budget Meter + Two-Segment Bar (Other Apps + TagAll) + Ampel + Breakdown */}
                    <div
                      title={vramTooltipText}
                      className="pt-2 border-t border-white/[0.05] space-y-1.5"
                    >
                      <div className="flex items-center justify-between gap-2 flex-wrap">
                        <div className="flex items-center gap-1.5 flex-wrap text-xs">
                          <span className="text-zinc-400">
                            {t("settings.vramBudgetLabel")}
                          </span>
                          {hasHoverDelta ? (
                            <span className="font-mono font-semibold text-zinc-100">
                              <span className="text-zinc-400 font-normal">
                                ~{currentPeakGb.toFixed(1)} GB
                              </span>{" "}
                              <span className="text-zinc-500">→</span>{" "}
                              <span
                                className={
                                  vramTier === "red"
                                    ? "text-rose-300"
                                    : vramTier === "amber"
                                    ? "text-amber-300"
                                    : "text-emerald-300"
                                }
                              >
                                ~{previewPeakGb.toFixed(1)} GB
                              </span>
                            </span>
                          ) : (
                            <span
                              className={`font-mono font-semibold ${
                                vramTier === "red"
                                  ? "text-rose-300"
                                  : vramTier === "amber"
                                  ? "text-amber-300"
                                  : vramTier === "green"
                                  ? "text-emerald-300"
                                  : "text-zinc-100"
                              }`}
                            >
                              ~{currentPeakGb.toFixed(1)} GB
                            </span>
                          )}

                          {gpuInfo && gpuTotalGb !== null && (
                            <span
                              className="font-mono text-zinc-400"
                              title={gpuInfo.adapterName}
                            >
                              / {gpuTotalGb.toFixed(1)} GB ({gpuInfo.shortName}
                              {gpuInfo.isUnifiedMemory
                                ? ` · ${t("settings.vramSharedTag")}`
                                : ""}
                              )
                            </span>
                          )}
                        </div>

                        {vramTier !== "neutral" && (
                          <span
                            className={`inline-flex items-center gap-1.5 text-[11px] font-medium ${
                              vramTier === "red"
                                ? "text-rose-300"
                                : vramTier === "amber"
                                ? "text-amber-300"
                                : "text-emerald-300"
                            }`}
                          >
                            <span
                              className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                                vramTier === "red"
                                  ? "bg-rose-400"
                                  : vramTier === "amber"
                                  ? "bg-amber-400"
                                  : "bg-emerald-400"
                              }`}
                            />
                            <span>
                              {vramTier === "red"
                                ? t("settings.vramStatusRed")
                                : vramTier === "amber"
                                ? t("settings.vramStatusAmber")
                                : t("settings.vramStatusGreen")}
                            </span>
                          </span>
                        )}
                      </div>

                      {gpuTotalGb !== null && (
                        <div className="relative h-2 w-full rounded-full bg-black/60 border border-white/[0.05] overflow-hidden flex">
                          {/* Subtle 75% and 90% threshold tick marks */}
                          <div
                            style={{ left: "75%" }}
                            className="pointer-events-none absolute inset-y-0 w-px bg-white/[0.12] z-10"
                          />
                          <div
                            style={{ left: "90%" }}
                            className="pointer-events-none absolute inset-y-0 w-px bg-white/[0.16] z-10"
                          />

                          {/* Left Gray segment: Windows & Other Apps live VRAM */}
                          {otherAppsBarPct > 0.2 && (
                            <div
                              style={{ width: `${otherAppsBarPct}%` }}
                              className="h-full bg-zinc-500/85 transition-all duration-150 shrink-0"
                            />
                          )}

                          {/* Right Colored segment: TagAll selected presets + App overhead */}
                          <div
                            style={{ width: `${solidTagallBarPct}%` }}
                            className={`h-full transition-all duration-150 shrink-0 ${
                              vramTier === "red"
                                ? "bg-rose-500"
                                : vramTier === "amber"
                                ? "bg-amber-400"
                                : "bg-blue-400"
                            }`}
                          />

                          {/* Ghost preview delta when hovering over a heavier model */}
                          {ghostDeltaBarPct > 0 && (
                            <div
                              style={{ width: `${ghostDeltaBarPct}%` }}
                              className={`h-full transition-all duration-150 opacity-40 shrink-0 ${
                                vramTier === "red"
                                  ? "bg-rose-400"
                                  : vramTier === "amber"
                                  ? "bg-amber-400"
                                  : "bg-blue-400"
                              }`}
                            />
                          )}
                        </div>
                      )}

                      {/* Component breakdown formula */}
                      <div className="text-[11px] font-mono text-zinc-400 flex items-center gap-1 flex-wrap">
                        {gpuInfo && gpuOtherAppsGb >= 0.05 && (
                          <>
                            <span className="inline-flex items-center gap-1 text-zinc-400">
                              <span className="w-1.5 h-1.5 rounded-[2px] bg-zinc-500 inline-block shrink-0" />
                              <span>
                                {t("settings.vramOtherApps", {
                                  vram: gpuOtherAppsGb.toFixed(1),
                                })}
                              </span>
                            </span>
                            <span className="text-zinc-600">+</span>
                          </>
                        )}
                        {effTaggerObj && (
                          <span
                            className={`inline-flex items-center gap-1 ${
                              hoveredModelObj?.role === "tagger" &&
                              hoveredModelObj.id !== baseTaggerObj?.id
                                ? "text-indigo-300 font-semibold"
                                : "text-zinc-300"
                            }`}
                          >
                            <span
                              className={`w-1.5 h-1.5 rounded-[2px] inline-block shrink-0 ${
                                vramTier === "red"
                                  ? "bg-rose-500"
                                  : vramTier === "amber"
                                  ? "bg-amber-400"
                                  : "bg-blue-400"
                              }`}
                            />
                            <span>
                              {shortBudgetModelName(
                                effTaggerObj.id,
                                effTaggerObj.name
                              )}{" "}
                              {modelVramGb(effTaggerObj).toFixed(1)}
                              {!effSemObj && !(effIncludeOcr && ocrModelObj)
                                ? " GB"
                                : ""}
                            </span>
                          </span>
                        )}
                        {effSemObj && (
                          <>
                            <span className="text-zinc-600">+</span>
                            <span
                              className={
                                hoveredModelObj?.role === "semantic" &&
                                hoveredModelObj.id !== baseSemObj?.id
                                  ? "text-purple-300 font-semibold"
                                  : "text-zinc-300"
                              }
                            >
                              {shortBudgetModelName(
                                effSemObj.id,
                                effSemObj.name
                              )}{" "}
                              {modelVramGb(effSemObj).toFixed(1)}
                              {!(effIncludeOcr && ocrModelObj) ? " GB" : ""}
                            </span>
                          </>
                        )}
                        {effIncludeOcr && ocrModelObj && (
                          <>
                            <span className="text-zinc-600">+</span>
                            <span
                              className={
                                hoveredModelObj?.role === "ocr" &&
                                !baseIncludeOcr
                                  ? "text-sky-300 font-semibold"
                                  : "text-zinc-400"
                              }
                            >
                              OCR {modelVramGb(ocrModelObj).toFixed(1)} GB
                            </span>
                          </>
                        )}
                      </div>
                    </div>

                    <div className="pt-2 border-t border-white/[0.05] flex items-center justify-between gap-2">
                      <div className="flex items-center gap-1.5 text-[11px] text-zinc-400 truncate">
                        <HardDrive className="w-3.5 h-3.5 text-zinc-500 shrink-0" />
                        <span
                          className="truncate font-mono"
                          title={overview.modelsRoot}
                        >
                          {overview.modelsRoot}
                        </span>
                      </div>
                      <button
                        type="button"
                        onClick={handlePickModelsFolder}
                        className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md bg-white/[0.06] hover:bg-white/[0.1] text-zinc-200 text-[11px] shrink-0 cursor-pointer"
                      >
                        <FolderOpen className="w-3 h-3 text-amber-400" />
                        {t("settings.chooseModelsDir")}
                      </button>
                    </div>
                  </div>
                </div>

                {/* Section 1: Refern-style Art & Booru Tagger Preset Table (Best-First 1..4) */}
                <div className="space-y-2.5">
                  <div>
                    <div className="text-xs font-semibold uppercase tracking-wider text-zinc-300 flex items-center gap-1.5">
                      <Tag className="w-3.5 h-3.5 text-indigo-400" />
                      <span>{t("settings.taggerSectionTitle")}</span>
                    </div>
                    <p className="text-[11px] text-zinc-400 mt-0.5 leading-relaxed">
                      {t("settings.taggerSectionDesc")}
                    </p>
                  </div>

                  <div className="rounded-xl bg-[#111113] border border-white/[0.07] overflow-hidden divide-y divide-white/[0.05]">
                    {/* Table Header */}
                    <div className="px-4 py-2 grid grid-cols-[minmax(0,1fr)_136px_104px_112px] items-center gap-3 text-[10px] font-mono uppercase tracking-wider text-zinc-500 bg-white/[0.02]">
                      <span>{t("settings.colBestFirst")}</span>
                      <span>{t("settings.colIfPicked")}</span>
                      <span className="text-right">
                        {t("settings.colMemory")}
                      </span>
                      <span className="text-right" />
                    </div>

                    {/* Tagger Preset Rows */}
                    {taggerModels.map((m, idx) => {
                      const isActive = m.id === overview.activeTaggerModel;
                      const isDownloading = downloadingId === m.id;
                      const p =
                        isDownloading && progress?.modelId === m.id
                          ? progress
                          : null;
                      const missingCount = Math.max(
                        0,
                        overview.totalImages - m.indexedCount
                      );

                      return (
                        <div
                          key={m.id}
                          onMouseEnter={() => setHoveredModelId(m.id)}
                          onMouseLeave={() =>
                            setHoveredModelId((cur) =>
                              cur === m.id ? null : cur
                            )
                          }
                          onClick={() => {
                            if (
                              m.installed &&
                              !isActive &&
                              !reindexingTagger
                            ) {
                              onSelectTaggerModel(m.id);
                            }
                          }}
                          className={`px-4 py-3 transition-colors ${
                            isActive
                              ? "bg-indigo-500/[0.11]"
                              : m.installed
                              ? "hover:bg-white/[0.03] cursor-pointer"
                              : "bg-transparent"
                          }`}
                        >
                          <div className="grid grid-cols-[minmax(0,1fr)_136px_104px_112px] items-center gap-3">
                            {/* Column 1: Rank + Indicator + Name & Subtitle */}
                            <div className="min-w-0 flex items-start gap-2.5">
                              <div className="flex items-center gap-1.5 pt-0.5 shrink-0 font-mono text-[11px] text-zinc-500">
                                <span>{idx + 1}</span>
                                <span
                                  className={`inline-block w-2.5 h-2.5 rounded-[2px] border ${
                                    isActive
                                      ? "bg-indigo-400 border-indigo-300 shadow-[0_0_8px_rgba(129,140,248,0.65)]"
                                      : m.installed
                                      ? "border-zinc-500 bg-transparent"
                                      : "border-zinc-700 bg-transparent"
                                  }`}
                                />
                              </div>
                              <div className="min-w-0">
                                <div className="flex items-center gap-2 flex-wrap">
                                  <span
                                    className={`text-xs font-semibold ${
                                      isActive
                                        ? "text-indigo-200"
                                        : "text-zinc-100"
                                    }`}
                                  >
                                    {modelLabel(m)}
                                  </span>
                                  <span className="text-[10px] px-1.5 py-0.5 rounded bg-white/[0.05] text-zinc-400 font-mono">
                                    {t("settings.diskBadge", {
                                      size: formatApproxSize(m.approxSizeMb),
                                    })}
                                  </span>
                                </div>
                                <div className="text-[11px] text-zinc-400 leading-relaxed mt-0.5">
                                  {modelDesc(m)}
                                </div>
                              </div>
                            </div>

                            {/* Column 2: IF PICKED */}
                            <div className="text-[11px] font-medium">
                              {isActive ? (
                                missingCount > 0 ? (
                                  <span className="text-amber-300">
                                    {t("settings.inUseMissing", {
                                      count: missingCount,
                                    })}
                                  </span>
                                ) : (
                                  <span className="text-indigo-300">
                                    {t("settings.inUse")}
                                  </span>
                                )
                              ) : overview.totalImages === 0 ? (
                                <span className="text-zinc-500">—</span>
                              ) : missingCount > 0 ? (
                                <span className="text-amber-300/90">
                                  {t("settings.redoesUpTo", {
                                    count: missingCount,
                                  })}
                                </span>
                              ) : (
                                <span className="text-emerald-300/90">
                                  {t("settings.taggedCount", {
                                    count: m.indexedCount,
                                  })}
                                </span>
                              )}
                            </div>

                            {/* Column 3: MEMORY */}
                            <div className="text-right font-mono text-[11px] text-zinc-300">
                              {m.vramHint}
                            </div>

                            {/* Column 4: Download / Use / Active */}
                            <div
                              className="flex justify-end"
                              onClick={(e) => e.stopPropagation()}
                            >
                              {!m.installed ? (
                                <button
                                  type="button"
                                  disabled={downloadingId !== null}
                                  onClick={() => onDownloadModel(m.id)}
                                  className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-white text-[11px] font-medium cursor-pointer"
                                >
                                  {isDownloading ? (
                                    <>
                                      <Loader2 className="w-3 h-3 animate-spin" />
                                      <span>
                                        {t("settings.modelsDownloading")}
                                      </span>
                                    </>
                                  ) : (
                                    <>
                                      <Download className="w-3 h-3" />
                                      <span>
                                        {t("settings.modelsDownload")}
                                      </span>
                                    </>
                                  )}
                                </button>
                              ) : isActive ? (
                                <span className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md bg-indigo-500/20 border border-indigo-400/30 text-indigo-200 text-[11px] font-medium">
                                  <CheckCircle2 className="w-3 h-3" />
                                  {t("settings.activePreset")}
                                </span>
                              ) : (
                                <button
                                  type="button"
                                  disabled={reindexingTagger}
                                  onClick={() => onSelectTaggerModel(m.id)}
                                  className="px-2.5 py-1 rounded-md bg-white/[0.07] hover:bg-white/[0.13] disabled:opacity-40 text-zinc-200 text-[11px] font-medium cursor-pointer"
                                >
                                  {t("settings.usePreset")}
                                </button>
                              )}
                            </div>
                          </div>

                          {isDownloading && (
                            <div className="pt-2 space-y-1">
                              <div className="flex justify-between text-[10px] text-zinc-400 font-mono">
                                <span>
                                  {p?.fileName ||
                                    t("settings.modelsConnecting")}
                                </span>
                                <span>
                                  {p && p.totalBytes > 0
                                    ? `${formatBytes(
                                        p.downloadedBytes
                                      )} / ${formatBytes(
                                        p.totalBytes
                                      )} (${Math.round(p.percent)}%)`
                                    : p
                                    ? formatBytes(p.downloadedBytes)
                                    : ""}
                                </span>
                              </div>
                              <div className="w-full h-1.5 bg-black/50 rounded-full overflow-hidden">
                                <div
                                  style={{
                                    width: `${Math.min(100, p?.percent || 5)}%`,
                                  }}
                                  className="h-full bg-indigo-500 transition-all duration-150"
                                />
                              </div>
                            </div>
                          )}
                        </div>
                      );
                    })}

                    {/* Footer: Fast 1-Click Tagger-Only Re-tagger */}
                    <div className="px-3.5 py-2.5 bg-white/[0.015] space-y-2">
                      <div className="flex items-center justify-between gap-2 flex-wrap">
                        <span className="text-[11px] text-zinc-400">
                          {activeTaggerObj
                            ? t("settings.taggerIndexSummary", {
                                name: modelLabel(activeTaggerObj),
                                indexed: overview.indexedForActiveTagger,
                                total: overview.totalImages,
                              })
                            : t("settings.taggerVramLegend")}
                        </span>

                        {activeTaggerObj?.installed &&
                          overview.totalImages > 0 && (
                            <div className="flex items-center gap-1.5">
                              {missingForActiveTagger > 0 && (
                                <button
                                  type="button"
                                  disabled={reindexingTagger}
                                  onClick={() => handleRunTaggerReindex(false)}
                                  className="px-2.5 py-1 rounded-md bg-indigo-600 hover:bg-indigo-500 disabled:opacity-45 text-white text-[11px] font-medium inline-flex items-center gap-1.5 cursor-pointer"
                                >
                                  <RefreshCw
                                    className={`w-3 h-3 ${
                                      reindexingTagger ? "animate-spin" : ""
                                    }`}
                                  />
                                  <span>
                                    {t("settings.tagMissingBtn", {
                                      count: missingForActiveTagger,
                                    })}
                                  </span>
                                </button>
                              )}

                              <button
                                type="button"
                                disabled={reindexingTagger}
                                onClick={() => handleRunTaggerReindex(true)}
                                className="px-2.5 py-1 rounded-md bg-white/[0.07] hover:bg-white/[0.13] disabled:opacity-45 text-zinc-200 text-[11px] font-medium inline-flex items-center gap-1.5 cursor-pointer"
                              >
                                <RefreshCw
                                  className={`w-3 h-3 ${
                                    reindexingTagger ? "animate-spin" : ""
                                  }`}
                                />
                                <span>
                                  {t("settings.retagAllBtn", {
                                    count: overview.totalImages,
                                  })}
                                </span>
                              </button>
                            </div>
                          )}
                      </div>

                      {reindexingTagger && (
                        <div className="space-y-1">
                          <div className="flex justify-between text-[10px] text-indigo-300 font-mono">
                            <span>
                              {t("settings.retaggingProgress", {
                                name: activeTaggerObj
                                  ? modelLabel(activeTaggerObj)
                                  : overview.activeTaggerModel,
                                processed:
                                  taggerReindexProgress?.processed ?? 0,
                                total:
                                  taggerReindexProgress?.total ??
                                  overview.totalImages,
                              })}
                            </span>
                            <span>
                              {taggerReindexProgress &&
                              taggerReindexProgress.total > 0
                                ? `${Math.round(
                                    (taggerReindexProgress.processed /
                                      taggerReindexProgress.total) *
                                      100
                                  )}%`
                                : ""}
                            </span>
                          </div>
                          <div className="w-full h-1.5 bg-black/50 rounded-full overflow-hidden">
                            <div
                              style={{
                                width: `${
                                  taggerReindexProgress &&
                                  taggerReindexProgress.total > 0
                                    ? Math.min(
                                        100,
                                        (taggerReindexProgress.processed /
                                          taggerReindexProgress.total) *
                                          100
                                      )
                                    : 5
                                }%`,
                              }}
                              className="h-full bg-indigo-400 transition-all duration-150"
                            />
                          </div>
                        </div>
                      )}

                      <div className="text-[10px] text-zinc-500 font-mono">
                        {t("settings.taggerVramLegend")}
                      </div>
                    </div>
                  </div>
                </div>

                {/* Section 2: OCR Engine (PP-OCRv6s) */}
                <div className="space-y-2">
                  <div className="text-xs font-semibold uppercase tracking-wider text-zinc-400">
                    {t("settings.coreModelsTitle")}
                  </div>
                  <div className="space-y-2">
                    {coreModels.map((m) => {
                      const isDownloading = downloadingId === m.id;
                      const p =
                        isDownloading && progress?.modelId === m.id
                          ? progress
                          : null;
                      return (
                        <div
                          key={m.id}
                          onMouseEnter={() => setHoveredModelId(m.id)}
                          onMouseLeave={() =>
                            setHoveredModelId((cur) =>
                              cur === m.id ? null : cur
                            )
                          }
                          className="p-3 rounded-lg bg-white/[0.03] border border-white/[0.05] space-y-2"
                        >
                          <div className="flex items-start justify-between gap-3">
                            <div className="space-y-1">
                              <div className="text-xs font-semibold text-zinc-100 flex items-center gap-2 flex-wrap">
                                <span>{modelLabel(m)}</span>
                                <span className="text-[10px] px-1.5 py-0.5 rounded bg-white/[0.06] text-zinc-400 font-mono font-normal">
                                  {t("settings.diskBadge", {
                                    size: formatApproxSize(m.approxSizeMb),
                                  })}
                                </span>
                                <span className="text-[10px] px-1.5 py-0.5 rounded bg-indigo-500/10 border border-indigo-500/20 text-indigo-200 font-mono font-normal">
                                  {t("settings.vramBadge", {
                                    vram: m.vramHint,
                                  })}
                                </span>
                              </div>
                              <p className="text-[11px] text-zinc-400 leading-relaxed">
                                {modelDesc(m)}
                              </p>
                            </div>

                            {m.installed ? (
                              <span className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md bg-emerald-500/15 text-emerald-300 text-xs font-medium shrink-0">
                                <CheckCircle2 className="w-3.5 h-3.5" />
                                {t("settings.modelsReady")}
                              </span>
                            ) : (
                              <button
                                type="button"
                                disabled={downloadingId !== null}
                                onClick={() => onDownloadModel(m.id)}
                                className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-white text-xs font-medium shrink-0 cursor-pointer"
                              >
                                {isDownloading ? (
                                  <>
                                    <Loader2 className="w-3.5 h-3.5 animate-spin" />
                                    {t("settings.modelsDownloading")}
                                  </>
                                ) : (
                                  <>
                                    <Download className="w-3.5 h-3.5" />
                                    {t("settings.modelsDownload")}
                                  </>
                                )}
                              </button>
                            )}
                          </div>

                          {isDownloading && (
                            <div className="pt-1 space-y-1">
                              <div className="flex justify-between text-[10px] text-zinc-400 font-mono">
                                <span>
                                  {p?.fileName ||
                                    t("settings.modelsConnecting")}
                                </span>
                                <span>
                                  {p && p.totalBytes > 0
                                    ? `${formatBytes(
                                        p.downloadedBytes
                                      )} / ${formatBytes(
                                        p.totalBytes
                                      )} (${Math.round(p.percent)}%)`
                                    : p
                                    ? formatBytes(p.downloadedBytes)
                                    : ""}
                                </span>
                              </div>
                              <div className="w-full h-1.5 bg-[#111113] rounded-full overflow-hidden">
                                <div
                                  style={{
                                    width: `${Math.min(100, p?.percent || 5)}%`,
                                  }}
                                  className="h-full bg-indigo-500 transition-all duration-150"
                                />
                              </div>
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </div>

                {/* Section 2: Refern-style SigLIP 2 Preset Table (Best-First 1..5) */}
                <div className="space-y-2.5">
                  <div>
                    <div className="text-xs font-semibold uppercase tracking-wider text-zinc-300 flex items-center gap-1.5">
                      <Sparkles className="w-3.5 h-3.5 text-purple-400" />
                      <span>{t("settings.semanticSectionTitle")}</span>
                    </div>
                    <p className="text-[11px] text-zinc-400 mt-0.5 leading-relaxed">
                      {t("settings.semanticSectionDesc")}
                    </p>
                  </div>

                  <div className="rounded-xl bg-[#111113] border border-white/[0.07] overflow-hidden divide-y divide-white/[0.05]">
                    {/* Table Header */}
                    <div className="px-4 py-2 grid grid-cols-[minmax(0,1fr)_136px_104px_112px] items-center gap-3 text-[10px] font-mono uppercase tracking-wider text-zinc-500 bg-white/[0.02]">
                      <span>{t("settings.colBestFirst")}</span>
                      <span>{t("settings.colIfPicked")}</span>
                      <span className="text-right">
                        {t("settings.colMemory")}
                      </span>
                      <span className="text-right" />
                    </div>

                    {/* 5 SigLIP 2 Preset Rows */}
                    {semanticModels.map((m, idx) => {
                      const isActive = m.id === overview.activeSemanticModel;
                      const isDownloading = downloadingId === m.id;
                      const p =
                        isDownloading && progress?.modelId === m.id
                          ? progress
                          : null;
                      const missingCount = Math.max(
                        0,
                        overview.totalImages - m.indexedCount
                      );

                      return (
                        <div
                          key={m.id}
                          onMouseEnter={() => setHoveredModelId(m.id)}
                          onMouseLeave={() =>
                            setHoveredModelId((cur) =>
                              cur === m.id ? null : cur
                            )
                          }
                          onClick={() => {
                            if (
                              m.installed &&
                              !isActive &&
                              !reindexingSemantic
                            ) {
                              onSelectSemanticModel(m.id);
                            }
                          }}
                          className={`px-4 py-3 transition-colors ${
                            isActive
                              ? "bg-purple-500/[0.11]"
                              : m.installed
                              ? "hover:bg-white/[0.03] cursor-pointer"
                              : "bg-transparent"
                          }`}
                        >
                          <div className="grid grid-cols-[minmax(0,1fr)_136px_104px_112px] items-center gap-3">
                            {/* Column 1: Rank + Indicator + Name & Subtitle */}
                            <div className="min-w-0 flex items-start gap-2.5">
                              <div className="flex items-center gap-1.5 pt-0.5 shrink-0 font-mono text-[11px] text-zinc-500">
                                <span>{idx + 1}</span>
                                <span
                                  className={`inline-block w-2.5 h-2.5 rounded-[2px] border ${
                                    isActive
                                      ? "bg-purple-400 border-purple-300 shadow-[0_0_8px_rgba(192,132,252,0.65)]"
                                      : m.installed
                                      ? "border-zinc-500 bg-transparent"
                                      : "border-zinc-700 bg-transparent"
                                  }`}
                                />
                              </div>
                              <div className="min-w-0">
                                <div className="flex items-center gap-2 flex-wrap">
                                  <span
                                    className={`text-xs font-semibold ${
                                      isActive
                                        ? "text-purple-200"
                                        : "text-zinc-100"
                                    }`}
                                  >
                                    {modelLabel(m)}
                                  </span>
                                  <span className="text-[10px] px-1.5 py-0.5 rounded bg-white/[0.05] text-zinc-400 font-mono">
                                    {t("settings.diskBadge", {
                                      size: formatApproxSize(m.approxSizeMb),
                                    })}
                                  </span>
                                </div>
                                <div className="text-[11px] text-zinc-400 leading-relaxed mt-0.5">
                                  {modelDesc(m)}
                                </div>
                              </div>
                            </div>

                            {/* Column 2: IF PICKED */}
                            <div className="text-[11px] font-medium">
                              {isActive ? (
                                missingCount > 0 ? (
                                  <span className="text-amber-300">
                                    {t("settings.inUseMissing", {
                                      count: missingCount,
                                    })}
                                  </span>
                                ) : (
                                  <span className="text-purple-300">
                                    {t("settings.inUse")}
                                  </span>
                                )
                              ) : overview.totalImages === 0 ? (
                                <span className="text-zinc-500">—</span>
                              ) : missingCount > 0 ? (
                                <span className="text-amber-300/90">
                                  {t("settings.redoesUpTo", {
                                    count: missingCount,
                                  })}
                                </span>
                              ) : (
                                <span className="text-emerald-300/90">
                                  {t("settings.cachedCount", {
                                    count: m.indexedCount,
                                  })}
                                </span>
                              )}
                            </div>

                            {/* Column 3: MEMORY */}
                            <div className="text-right font-mono text-[11px] text-zinc-300">
                              {m.vramHint}
                            </div>

                            {/* Column 4: Download / Use / Active */}
                            <div
                              className="flex justify-end"
                              onClick={(e) => e.stopPropagation()}
                            >
                              {!m.installed ? (
                                <button
                                  type="button"
                                  disabled={downloadingId !== null}
                                  onClick={() => onDownloadModel(m.id)}
                                  className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-white text-[11px] font-medium cursor-pointer"
                                >
                                  {isDownloading ? (
                                    <>
                                      <Loader2 className="w-3 h-3 animate-spin" />
                                      <span>
                                        {t("settings.modelsDownloading")}
                                      </span>
                                    </>
                                  ) : (
                                    <>
                                      <Download className="w-3 h-3" />
                                      <span>
                                        {t("settings.modelsDownload")}
                                      </span>
                                    </>
                                  )}
                                </button>
                              ) : isActive ? (
                                <span className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md bg-purple-500/20 border border-purple-400/30 text-purple-200 text-[11px] font-medium">
                                  <CheckCircle2 className="w-3 h-3" />
                                  {t("settings.activePreset")}
                                </span>
                              ) : (
                                <button
                                  type="button"
                                  disabled={reindexingSemantic}
                                  onClick={() => onSelectSemanticModel(m.id)}
                                  className="px-2.5 py-1 rounded-md bg-white/[0.07] hover:bg-white/[0.13] disabled:opacity-40 text-zinc-200 text-[11px] font-medium cursor-pointer"
                                >
                                  {t("settings.usePreset")}
                                </button>
                              )}
                            </div>
                          </div>

                          {isDownloading && (
                            <div className="pt-2 space-y-1">
                              <div className="flex justify-between text-[10px] text-zinc-400 font-mono">
                                <span>
                                  {p?.fileName ||
                                    t("settings.modelsConnecting")}
                                </span>
                                <span>
                                  {p && p.totalBytes > 0
                                    ? `${formatBytes(
                                        p.downloadedBytes
                                      )} / ${formatBytes(
                                        p.totalBytes
                                      )} (${Math.round(p.percent)}%)`
                                    : p
                                    ? formatBytes(p.downloadedBytes)
                                    : ""}
                                </span>
                              </div>
                              <div className="w-full h-1.5 bg-black/50 rounded-full overflow-hidden">
                                <div
                                  style={{
                                    width: `${Math.min(100, p?.percent || 5)}%`,
                                  }}
                                  className="h-full bg-purple-500 transition-all duration-150"
                                />
                              </div>
                            </div>
                          )}
                        </div>
                      );
                    })}

                    {/* Footer: VRAM legend + Fast 1-Click Semantic & Meme Re-indexer */}
                    <div className="px-3.5 py-2.5 bg-white/[0.015] space-y-2">
                      <div className="flex items-center justify-between gap-2 flex-wrap">
                        <span className="text-[11px] text-zinc-400">
                          {activeSemanticObj
                            ? t("settings.semanticIndexSummary", {
                                name: modelLabel(activeSemanticObj),
                                indexed: overview.indexedForActiveModel,
                                total: overview.totalImages,
                              })
                            : t("settings.vramLegend")}
                        </span>

                        {activeSemanticObj?.installed &&
                          overview.totalImages > 0 && (
                            <div className="flex items-center gap-1.5">
                              {missingForActive > 0 && (
                                <button
                                  type="button"
                                  disabled={reindexingSemantic}
                                  onClick={() =>
                                    handleRunSemanticReindex(false)
                                  }
                                  className="px-2.5 py-1 rounded-md bg-purple-600 hover:bg-purple-500 disabled:opacity-45 text-white text-[11px] font-medium inline-flex items-center gap-1.5 cursor-pointer"
                                >
                                  <RefreshCw
                                    className={`w-3 h-3 ${
                                      reindexingSemantic ? "animate-spin" : ""
                                    }`}
                                  />
                                  <span>
                                    {t("settings.indexMissingBtn", {
                                      count: missingForActive,
                                    })}
                                  </span>
                                </button>
                              )}

                              <button
                                type="button"
                                disabled={reindexingSemantic}
                                onClick={() => handleRunSemanticReindex(true)}
                                className="px-2.5 py-1 rounded-md bg-white/[0.07] hover:bg-white/[0.13] disabled:opacity-45 text-zinc-200 text-[11px] font-medium inline-flex items-center gap-1.5 cursor-pointer"
                              >
                                <RefreshCw
                                  className={`w-3 h-3 ${
                                    reindexingSemantic ? "animate-spin" : ""
                                  }`}
                                />
                                <span>
                                  {t("settings.reindexAllBtn", {
                                    count: overview.totalImages,
                                  })}
                                </span>
                              </button>
                            </div>
                          )}
                      </div>

                      {reindexingSemantic && (
                        <div className="space-y-1">
                          <div className="flex justify-between text-[10px] text-purple-300 font-mono">
                            <span>
                              {t("settings.reindexingProgress", {
                                name: activeSemanticObj
                                  ? modelLabel(activeSemanticObj)
                                  : overview.activeSemanticModel,
                                processed: reindexProgress?.processed ?? 0,
                                total:
                                  reindexProgress?.total ??
                                  overview.totalImages,
                              })}
                            </span>
                            <span>
                              {reindexProgress && reindexProgress.total > 0
                                ? `${Math.round(
                                    (reindexProgress.processed /
                                      reindexProgress.total) *
                                      100
                                  )}%`
                                : ""}
                            </span>
                          </div>
                          <div className="w-full h-1.5 bg-black/50 rounded-full overflow-hidden">
                            <div
                              style={{
                                width: `${
                                  reindexProgress && reindexProgress.total > 0
                                    ? Math.min(
                                        100,
                                        (reindexProgress.processed /
                                          reindexProgress.total) *
                                          100
                                      )
                                    : 5
                                }%`,
                              }}
                              className="h-full bg-purple-400 transition-all duration-150"
                            />
                          </div>
                        </div>
                      )}

                      <div className="text-[10px] text-zinc-500 font-mono">
                        {t("settings.vramLegend")}
                      </div>
                    </div>
                  </div>
                </div>

                <p className="text-[11px] text-zinc-500">
                  {t("settings.modelsPrivacy")}
                </p>
              </div>
            )}

            {tab === "tagging" && (
              <div className="space-y-5">
                <div>
                  <div className="text-sm font-medium text-zinc-100">
                    {t("settings.thresholdsTitle")}
                  </div>
                  <p className="text-xs text-zinc-400 mt-1 leading-relaxed">
                    {t("settings.thresholdsDesc")}
                  </p>
                </div>

                <div className="space-y-4">
                  {sliders.map((s) => (
                    <div key={s.key} className="space-y-1.5">
                      <div className="flex items-center justify-between text-xs">
                        <span className="text-zinc-200">{s.label}</span>
                        <span className="font-mono text-indigo-300">
                          {draftThresholds[s.key].toFixed(2)}
                        </span>
                      </div>
                      <input
                        type="range"
                        min={0.15}
                        max={0.99}
                        step={0.01}
                        value={draftThresholds[s.key]}
                        onChange={(e) =>
                          updateField(s.key, Number(e.target.value))
                        }
                        className="w-full accent-indigo-500 cursor-pointer"
                      />
                    </div>
                  ))}
                </div>

                <div className="pt-1">
                  <button
                    type="button"
                    onClick={() => commitThresholds({ ...DEFAULT_THRESHOLDS })}
                    className="px-3 py-1.5 rounded-md bg-white/[0.06] hover:bg-white/[0.1] text-zinc-200 text-xs cursor-pointer"
                  >
                    {t("settings.resetDefaults")}
                  </button>
                </div>

                <div className="h-px bg-white/[0.06]" />

                {/* Zero-Shot Meme & Custom Tags (SigLIP 2 / custom_tags.txt) */}
                <div className="space-y-2.5">
                  <div className="flex items-center justify-between gap-2 flex-wrap">
                    <div className="text-sm font-medium text-zinc-100 flex items-center gap-2">
                      <Sparkles className="w-3.5 h-3.5 text-purple-400" />
                      <span>{t("settings.customTagsTitle")}</span>
                    </div>
                    {customConcepts && (
                      <span className="px-2 py-0.5 rounded-md bg-purple-500/15 border border-purple-500/25 text-purple-200 text-[10px] font-mono">
                        {t("settings.customTagsBadge", {
                          builtin: customConcepts.builtinCount,
                          custom: customConcepts.customCount,
                        })}
                      </span>
                    )}
                  </div>
                  <p className="text-xs text-zinc-400 leading-relaxed">
                    {t("settings.customTagsDesc", {
                      builtin: customConcepts?.builtinCount ?? 187,
                    })}
                  </p>
                  <textarea
                    rows={5}
                    value={draftCustomText}
                    onChange={(e) => setDraftCustomText(e.target.value)}
                    placeholder="# One tag per line, or tag = visual description&#10;pitbull&#10;my_car = red Mazda MX-5 sports car"
                    className="w-full bg-[#111113] border border-white/[0.07] rounded-lg px-3 py-2 text-xs font-mono text-zinc-100 placeholder:text-zinc-600 focus:outline-none focus:border-purple-500/60"
                  />

                  <div className="flex items-center justify-between gap-2 flex-wrap pt-0.5">
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        disabled={savingCustom || reindexingSemantic}
                        onClick={() => handleSaveCustomConcepts(false)}
                        className="px-3.5 py-1.5 rounded-lg bg-purple-600 hover:bg-purple-500 disabled:opacity-50 text-white text-xs font-medium inline-flex items-center gap-1.5 transition-colors cursor-pointer"
                      >
                        {savingCustom && (
                          <Loader2 className="w-3.5 h-3.5 animate-spin" />
                        )}
                        <span>{t("settings.customTagsSave")}</span>
                      </button>

                      {activeSemanticObj?.installed &&
                        (overview?.totalImages ?? 0) > 0 && (
                          <button
                            type="button"
                            disabled={savingCustom || reindexingSemantic}
                            onClick={() => handleSaveCustomConcepts(true)}
                            className="px-3 py-1.5 rounded-lg bg-white/[0.07] hover:bg-white/[0.12] disabled:opacity-50 text-zinc-200 text-xs font-medium inline-flex items-center gap-1.5 cursor-pointer"
                          >
                            <RefreshCw
                              className={`w-3.5 h-3.5 ${
                                reindexingSemantic ? "animate-spin" : ""
                              }`}
                            />
                            <span>{t("settings.customTagsSaveAndScan")}</span>
                          </button>
                        )}
                    </div>

                    {customConcepts?.filePath && (
                      <button
                        type="button"
                        onClick={() =>
                          api.revealInExplorer(customConcepts.filePath)
                        }
                        className="px-2.5 py-1 rounded-md bg-white/[0.05] hover:bg-white/[0.1] text-zinc-300 text-[11px] inline-flex items-center gap-1.5 cursor-pointer"
                        title={customConcepts.filePath}
                      >
                        <FileText className="w-3 h-3 text-zinc-400" />
                        <span>{t("settings.customTagsReveal")}</span>
                      </button>
                    )}
                  </div>
                </div>

                <div className="h-px bg-white/[0.06]" />

                {/* Tag Aliases / Remapping */}
                <div className="space-y-2.5">
                  <div>
                    <div className="text-sm font-medium text-zinc-100">
                      {t("settings.tagAliasesTitle")}
                    </div>
                    <p className="text-xs text-zinc-400 mt-1 leading-relaxed">
                      {t("settings.tagAliasesDesc")}
                    </p>
                  </div>
                  <textarea
                    rows={3}
                    value={draftRules.aliasesText}
                    onChange={(e) =>
                      setDraftRules((prev) => ({
                        ...prev,
                        aliasesText: e.target.value,
                      }))
                    }
                    placeholder="fake_screenshot = screenshot"
                    className="w-full bg-[#111113] border border-white/[0.07] rounded-lg px-3 py-2 text-xs font-mono text-zinc-100 placeholder:text-zinc-600 focus:outline-none focus:border-indigo-500/60"
                  />
                </div>

                {/* Tag Blacklist / Ignored Danbooru Meta Noise */}
                <div className="space-y-2.5">
                  <div>
                    <div className="text-sm font-medium text-zinc-100">
                      {t("settings.tagBlacklistTitle")}
                    </div>
                    <p className="text-xs text-zinc-400 mt-1 leading-relaxed">
                      {t("settings.tagBlacklistDesc")}
                    </p>
                  </div>
                  <textarea
                    rows={5}
                    value={draftRules.blacklistText}
                    onChange={(e) =>
                      setDraftRules((prev) => ({
                        ...prev,
                        blacklistText: e.target.value,
                      }))
                    }
                    placeholder="commentary_request&#10;bad_pixiv_id&#10;translation_request"
                    className="w-full bg-[#111113] border border-white/[0.07] rounded-lg px-3 py-2 text-xs font-mono text-zinc-100 placeholder:text-zinc-600 focus:outline-none focus:border-indigo-500/60"
                  />
                </div>

                <div className="flex items-center gap-2 pt-1">
                  <button
                    type="button"
                    disabled={savingRules}
                    onClick={async () => {
                      setSavingRules(true);
                      try {
                        const res = await api.setTagRules(draftRules);
                        setDraftRules(res.rules);
                        onTagRulesSaved(res);
                      } catch (err) {
                        onToast(t("toast.error", { error: String(err) }));
                      } finally {
                        setSavingRules(false);
                      }
                    }}
                    className="px-3.5 py-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white text-xs font-medium inline-flex items-center gap-1.5 transition-colors cursor-pointer"
                  >
                    {savingRules && (
                      <Loader2 className="w-3.5 h-3.5 animate-spin" />
                    )}
                    <span>
                      {savingRules
                        ? t("settings.applyingTagRules")
                        : t("settings.applyTagRules")}
                    </span>
                  </button>

                  <button
                    type="button"
                    disabled={savingRules}
                    onClick={() => setDraftRules({ ...DEFAULT_TAG_RULES })}
                    className="px-3 py-1.5 rounded-lg bg-white/[0.06] hover:bg-white/[0.1] disabled:opacity-50 text-zinc-200 text-xs cursor-pointer"
                  >
                    {t("settings.resetTagRules")}
                  </button>
                </div>
              </div>
            )}

            {tab === "library" && (
              <div className="space-y-6">
                <div className="space-y-3">
                  <div>
                    <div className="text-sm font-medium text-zinc-100">
                      {t("settings.libraryExtrasTitle")}
                    </div>
                    <p className="text-xs text-zinc-400 mt-1 leading-relaxed">
                      {t("settings.libraryExtrasDesc")}
                    </p>
                  </div>
                  <button
                    type="button"
                    disabled={recomputing || clearingDb}
                    onClick={handleRecomputeAll}
                    className="inline-flex items-center gap-2 px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white text-xs font-medium cursor-pointer"
                  >
                    <RefreshCw
                      className={`w-3.5 h-3.5 ${
                        recomputing ? "animate-spin" : ""
                      }`}
                    />
                    {recomputing
                      ? t("settings.recomputing")
                      : t("settings.recomputeAll")}
                  </button>
                </div>

                <div className="h-px bg-white/[0.06]" />

                {/* Clear Database & Thumbnail Cache (keeps models/ intact) */}
                <div className="p-4 rounded-xl bg-rose-950/20 border border-rose-500/20 space-y-3">
                  <div>
                    <div className="text-sm font-medium text-rose-200">
                      {t("settings.clearDbTitle")}
                    </div>
                    <p className="text-xs text-zinc-400 mt-1 leading-relaxed">
                      {t("settings.clearDbDesc")}
                    </p>
                  </div>

                  {!confirmClearDb ? (
                    <button
                      type="button"
                      disabled={clearingDb || recomputing}
                      onClick={() => setConfirmClearDb(true)}
                      className="inline-flex items-center gap-2 px-3.5 py-2 rounded-lg bg-rose-500/15 hover:bg-rose-500/25 text-rose-200 text-xs font-medium cursor-pointer"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                      {t("settings.clearDbBtn")}
                    </button>
                  ) : (
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        disabled={clearingDb}
                        onClick={handleClearDatabase}
                        className="inline-flex items-center gap-2 px-3.5 py-2 rounded-lg bg-rose-600 hover:bg-rose-500 disabled:opacity-50 text-white text-xs font-medium cursor-pointer"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                        {clearingDb
                          ? t("settings.clearDbClearing")
                          : t("settings.clearDbConfirm")}
                      </button>
                      <button
                        type="button"
                        disabled={clearingDb}
                        onClick={() => setConfirmClearDb(false)}
                        className="px-3 py-2 rounded-lg bg-white/[0.06] hover:bg-white/[0.1] text-zinc-300 text-xs cursor-pointer"
                      >
                        {t("common.cancel")}
                      </button>
                    </div>
                  )}
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
