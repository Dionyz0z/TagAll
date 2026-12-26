import React, { useEffect, useRef, useState } from "react";
import {
  ArrowDownCircle,
  CheckCircle2,
  Cpu,
  Download,
  ExternalLink,
  FolderOpen,
  Globe,
  HardDrive,
  Loader2,
  RefreshCw,
  Sliders,
  Trash2,
  X,
} from "lucide-react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, formatBytes } from "../lib/tauri";
import { RELEASES_LATEST_URL, type PendingUpdateInfo } from "../lib/updater";
import { useI18n } from "../i18n";
import type {
  AppRuntimeInfo,
  DownloadProgressEvent,
  ModelsOverviewDto,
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
  const [recomputing, setRecomputing] = useState(false);
  const [confirmClearDb, setConfirmClearDb] = useState(false);
  const [clearingDb, setClearingDb] = useState(false);
  const debounceRef = useRef<number | null>(null);

  useEffect(() => {
    if (open) {
      setTab(initialTab);
      setDraftThresholds(thresholds);
      setDraftRules(tagRules);
      setConfirmClearDb(false);
    }
  }, [open, initialTab, thresholds, tagRules]);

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

  const tabs: { id: SettingsTab; label: string; icon: React.ReactNode }[] = [
    { id: "general", label: t("settings.tabGeneral"), icon: <Globe className="w-4 h-4" /> },
    { id: "models", label: t("settings.tabModels"), icon: <Cpu className="w-4 h-4" /> },
    { id: "tagging", label: t("settings.tabTagging"), icon: <Sliders className="w-4 h-4" /> },
    { id: "library", label: t("settings.tabLibrary"), icon: <RefreshCw className="w-4 h-4" /> },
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
        className="w-full max-w-3xl h-[560px] max-h-[88vh] bg-[#17171a] border border-white/[0.08] rounded-xl shadow-2xl overflow-hidden flex flex-col"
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
                        <div className="text-[11px] text-zinc-300 whitespace-pre-wrap max-h-28 overflow-y-auto bg-black/25 rounded-md p-2.5 leading-relaxed">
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
              <div className="space-y-4">
                <div className="p-3.5 rounded-lg bg-[#111113] space-y-2.5 text-xs">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-zinc-400">
                      {t("settings.engineLabel")}{" "}
                      <strong className="text-emerald-300">
                        ONNX Runtime ({overview.activeProvider})
                      </strong>
                    </span>
                    <button
                      type="button"
                      onClick={onUnloadVram}
                      className="px-2.5 py-1 rounded-md bg-white/[0.06] hover:bg-white/[0.1] text-zinc-300 text-[11px] cursor-pointer"
                    >
                      {t("settings.freeVram")}
                    </button>
                  </div>

                  <div className="flex items-center justify-between gap-2">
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

                <div className="space-y-2.5">
                  {overview.models.map((m) => {
                    const isDownloading = downloadingId === m.id;
                    const p =
                      isDownloading && progress?.modelId === m.id
                        ? progress
                        : null;
                    const nameKey = `models.${m.id}.name`;
                    const descKey = `models.${m.id}.desc`;
                    const label =
                      t(nameKey) !== nameKey ? t(nameKey) : m.name;
                    const desc =
                      t(descKey) !== descKey ? t(descKey) : m.description;

                    return (
                      <div
                        key={m.id}
                        className="p-3.5 rounded-lg bg-white/[0.03] space-y-2"
                      >
                        <div className="flex items-start justify-between gap-3">
                          <div className="space-y-1">
                            <div className="text-xs font-semibold text-zinc-100 flex items-center gap-2">
                              <span>{label}</span>
                              <span className="text-[10px] px-1.5 py-0.5 rounded bg-white/[0.06] text-zinc-400 font-normal">
                                ~{m.approxSizeMb} MB
                              </span>
                            </div>
                            <p className="text-[11px] text-zinc-400 leading-relaxed">
                              {desc}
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
                                {p?.fileName || t("settings.modelsConnecting")}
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
