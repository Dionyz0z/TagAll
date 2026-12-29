import React, { useEffect, useRef, useState } from "react";
import {
  BookmarkPlus,
  EyeOff,
  FileEdit,
  Loader2,
  PanelLeftClose,
  PanelLeftOpen,
  PanelRightClose,
  PanelRightOpen,
  Search,
  Settings,
  Shield,
  SlidersHorizontal,
  Sparkles,
  X,
} from "lucide-react";
import { api } from "../lib/tauri";
import { useI18n } from "../i18n";
import type { TagCount } from "../types/models";

interface TopSearchBarProps {
  locationTitle: string;
  query: string;
  onQueryChange: (q: string) => void;
  semantic: boolean;
  onSemanticChange: (val: boolean) => void;
  semanticModelStatus?: "idle" | "loading" | "ready";
  semanticModelName?: string;
  isSearching?: boolean;
  requiredTags: string[];
  onRemoveRequiredTag: (tag: string) => void;
  onAddRequiredTag: (tag: string) => void;
  similarAnchorName?: string | null;
  onClearSimilar?: () => void;
  blurNsfw: boolean;
  onBlurNsfwChange: (val: boolean) => void;
  hideNsfw: boolean;
  onHideNsfwChange: (val: boolean) => void;
  thumbSize: number;
  onThumbSizeChange: (val: number) => void;
  totalResults: number;
  missingModels: boolean;
  missingEmbeddings: number;
  onTagView: () => void;
  onRenameView: () => void;
  onOpenSettings: () => void;
  onSaveSmartView: (name: string) => void;
  leftCollapsed?: boolean;
  onToggleLeftSidebar?: () => void;
  rightCollapsed?: boolean;
  onToggleRightSidebar?: () => void;
}

export const TopSearchBar: React.FC<TopSearchBarProps> = ({
  locationTitle,
  query,
  onQueryChange,
  semantic,
  onSemanticChange,
  semanticModelStatus = "idle",
  semanticModelName = "SigLIP 2",
  isSearching = false,
  requiredTags,
  onRemoveRequiredTag,
  onAddRequiredTag,
  similarAnchorName,
  onClearSimilar,
  blurNsfw,
  onBlurNsfwChange,
  hideNsfw,
  onHideNsfwChange,
  thumbSize,
  onThumbSizeChange,
  totalResults,
  missingModels,
  missingEmbeddings,
  onTagView,
  onRenameView,
  onOpenSettings,
  onSaveSmartView,
  leftCollapsed = false,
  onToggleLeftSidebar,
  rightCollapsed = false,
  onToggleRightSidebar,
}) => {
  const { t } = useI18n();
  const [suggestions, setSuggestions] = useState<TagCount[]>([]);
  const [showSuggest, setShowSuggest] = useState(false);
  const [savingView, setSavingView] = useState(false);
  const [showViewMenu, setShowViewMenu] = useState(false);
  const [viewName, setViewName] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!savingView && !showViewMenu) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopImmediatePropagation();
        setSavingView(false);
        setShowViewMenu(false);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [savingView, showViewMenu]);

  useEffect(() => {
    const lastWord = query.split(/\s+/).pop() || "";
    if (
      semantic ||
      lastWord.length < 2 ||
      lastWord.startsWith("-") ||
      lastWord.startsWith("ocr:")
    ) {
      setSuggestions([]);
      return;
    }
    let cancelled = false;
    api.autocompleteTags(lastWord, 8).then((res) => {
      if (!cancelled) setSuggestions(res);
    });
    return () => {
      cancelled = true;
    };
  }, [query, semantic]);

  const handlePickSuggestion = (tagName: string) => {
    const parts = query.split(/\s+/);
    parts.pop();
    const rest = parts.join(" ").trim();
    onQueryChange(rest);
    onAddRequiredTag(tagName);
    setShowSuggest(false);
    inputRef.current?.focus();
  };

  const submitSmartView = (e: React.FormEvent) => {
    e.preventDefault();
    if (viewName.trim()) {
      onSaveSmartView(viewName.trim());
      setViewName("");
      setSavingView(false);
    }
  };

  return (
    <div className="shrink-0 z-20 bg-[#17171a] border-b border-white/[0.06]">
      <header className="h-14 px-3.5 flex items-center gap-2.5">
        {onToggleLeftSidebar && (
          <button
            type="button"
            onClick={onToggleLeftSidebar}
            title={t("sidebar.toggleLeft")}
            className={`p-1.5 rounded-lg transition-colors cursor-pointer shrink-0 ${
              leftCollapsed
                ? "bg-white/[0.08] text-zinc-100"
                : "text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.05]"
            }`}
          >
            {leftCollapsed ? (
              <PanelLeftOpen className="w-4 h-4" />
            ) : (
              <PanelLeftClose className="w-4 h-4" />
            )}
          </button>
        )}

        {/* Left: Current location title + count */}
        <div className="hidden lg:flex items-baseline gap-2 shrink-0 max-w-[200px]">
          <h1
            className="text-[14px] font-semibold text-zinc-100 truncate"
            title={locationTitle}
          >
            {locationTitle}
          </h1>
          <span className="text-[11px] text-zinc-500 whitespace-nowrap">
            {totalResults}
          </span>
        </div>

        {/* Center: Search Input with Segmented Tags | Meaning Control */}
        <div
          className={`relative flex-1 max-w-2xl flex items-center bg-white/[0.05] focus-within:bg-white/[0.07] rounded-lg px-2.5 h-9 gap-1.5 transition-all ${
            (semantic || Boolean(similarAnchorName)) &&
            semanticModelStatus === "loading"
              ? "ring-1 ring-violet-500/35"
              : ""
          }`}
        >
          {!((semantic || Boolean(similarAnchorName)) &&
            semanticModelStatus === "loading") && isSearching ? (
            <Loader2 className="w-4 h-4 text-violet-400 animate-spin shrink-0" />
          ) : (
            <Search className="w-4 h-4 text-zinc-500 shrink-0" />
          )}

          {similarAnchorName && (
            <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-violet-500/25 text-violet-100 text-[11px] font-medium shrink-0 max-w-[200px]">
              <Sparkles className="w-3 h-3 shrink-0" />
              <span className="truncate">
                {t("search.similarTo", { name: similarAnchorName })}
              </span>
              <button
                type="button"
                onClick={onClearSimilar}
                className="text-violet-200/70 hover:text-white cursor-pointer shrink-0"
              >
                <X className="w-3 h-3" />
              </button>
            </span>
          )}

          {requiredTags.map((tag) => (
            <span
              key={tag}
              className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-indigo-500/20 text-indigo-100 text-[11px] font-mono shrink-0"
            >
              {tag}
              <button
                type="button"
                title={t("search.removeTag")}
                onClick={() => onRemoveRequiredTag(tag)}
                className="text-indigo-200/70 hover:text-white cursor-pointer"
              >
                <X className="w-3 h-3" />
              </button>
            </span>
          ))}

          <input
            ref={inputRef}
            type="text"
            value={query}
            onFocus={() => setShowSuggest(true)}
            onBlur={() => setTimeout(() => setShowSuggest(false), 160)}
            onChange={(e) => onQueryChange(e.target.value)}
            placeholder={
              semantic
                ? t("search.placeholderMeaning")
                : t("search.placeholderTags")
            }
            className="flex-1 bg-transparent text-[13px] text-zinc-100 placeholder:text-zinc-500 focus:outline-none min-w-[140px]"
          />

          {(query || requiredTags.length > 0) && (
            <button
              type="button"
              onClick={() => {
                onQueryChange("");
                requiredTags.forEach(onRemoveRequiredTag);
              }}
              title={t("search.clearSearch")}
              className="text-zinc-500 hover:text-zinc-200 cursor-pointer p-0.5"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          )}

          {/* Model VRAM loading pill while SigLIP 2 text/vision encoder warms up */}
          {(semantic || Boolean(similarAnchorName)) &&
            semanticModelStatus === "loading" && (
              <span
                className="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-md bg-violet-500/15 border border-violet-400/25 text-violet-200 text-[11px] font-medium shrink-0"
                title={t("search.loadingSemanticModel", {
                  name: semanticModelName,
                })}
              >
                <Loader2 className="w-3 h-3 text-violet-300 animate-spin shrink-0" />
                <span className="max-w-[180px] truncate">
                  {t("search.loadingSemanticModel", {
                    name: semanticModelName,
                  })}
                </span>
              </span>
            )}

          {/* Segmented Tags | Meaning switch */}
          <div
            className="inline-flex p-0.5 rounded-md bg-black/25 shrink-0"
            title={
              semantic && semanticModelStatus === "ready"
                ? t("search.semanticModelReady", { name: semanticModelName })
                : t("search.modeMeaningTitle")
            }
          >
            <button
              type="button"
              onClick={() => {
                onSemanticChange(false);
                inputRef.current?.focus();
              }}
              className={`px-2 py-0.5 rounded text-[11px] font-medium transition-colors cursor-pointer ${
                !semantic
                  ? "bg-white/[0.12] text-white"
                  : "text-zinc-400 hover:text-zinc-200"
              }`}
            >
              {t("search.modeTags")}
            </button>
            <button
              type="button"
              onClick={() => {
                onSemanticChange(true);
                inputRef.current?.focus();
              }}
              className={`inline-flex items-center gap-1 px-2 py-0.5 rounded text-[11px] font-medium transition-colors cursor-pointer ${
                semantic
                  ? "bg-violet-500/30 text-violet-100"
                  : "text-zinc-400 hover:text-zinc-200"
              }`}
            >
              <Sparkles className="w-3 h-3" />
              <span>{t("search.modeMeaning")}</span>
              {semantic && semanticModelStatus === "ready" && (
                <span className="w-1.5 h-1.5 rounded-full bg-emerald-400 shrink-0" />
              )}
            </button>
          </div>

          <button
            type="button"
            onClick={() => setSavingView(!savingView)}
            title={t("search.saveView")}
            className="text-zinc-400 hover:text-zinc-100 p-1 rounded hover:bg-white/[0.06] cursor-pointer shrink-0"
          >
            <BookmarkPlus className="w-4 h-4" />
          </button>

          {/* Fine indeterminate loading line along the bottom of the search bar while SigLIP 2 loads into VRAM */}
          {(semantic || Boolean(similarAnchorName)) &&
            semanticModelStatus === "loading" && (
              <div className="pointer-events-none absolute inset-x-0 bottom-0 h-[2px] rounded-b-lg overflow-hidden bg-violet-500/15">
                <div className="h-full rounded-full bg-gradient-to-r from-transparent via-violet-400 to-indigo-400 semantic-loading-bar" />
              </div>
            )}

          {/* Tag Autocomplete Dropdown */}
          {showSuggest && suggestions.length > 0 && (
            <div className="absolute left-0 top-full mt-1.5 w-72 bg-[#1e1e23] border border-white/[0.08] rounded-lg shadow-2xl py-1 z-50">
              <div className="px-3 py-1 text-[10px] uppercase tracking-wider text-zinc-500">
                {t("search.tagSuggestions")}
              </div>
              {suggestions.map((s) => (
                <button
                  key={s.name}
                  type="button"
                  onMouseDown={(e) => {
                    e.preventDefault();
                    handlePickSuggestion(s.name);
                  }}
                  className="w-full px-3 py-1.5 text-left text-xs flex items-center justify-between hover:bg-white/[0.06] text-zinc-200 cursor-pointer"
                >
                  <span className="truncate font-mono flex items-center gap-2">
                    <span
                      className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                        s.category === "character"
                          ? "bg-emerald-400"
                          : s.category === "copyright"
                          ? "bg-purple-400"
                          : s.category === "artist"
                          ? "bg-amber-400"
                          : s.category === "rating"
                          ? "bg-rose-400"
                          : s.category === "meta"
                          ? "bg-zinc-500"
                          : "bg-sky-400"
                      }`}
                    />
                    <span className="truncate">{s.name}</span>
                  </span>
                  <span className="text-[11px] text-zinc-500 ml-2">
                    {s.count}
                  </span>
                </button>
              ))}
            </div>
          )}

          {/* Save Smart View Popover */}
          {savingView && (
            <form
              onSubmit={submitSmartView}
              className="absolute right-0 top-full mt-1.5 w-72 bg-[#1e1e23] border border-white/[0.08] rounded-lg shadow-2xl p-3 z-50 flex flex-col gap-2.5"
            >
              <div className="text-xs font-medium text-zinc-200">
                {t("search.saveViewTitle")}
              </div>
              <input
                type="text"
                autoFocus
                value={viewName}
                onChange={(e) => setViewName(e.target.value)}
                placeholder={t("search.saveViewPlaceholder")}
                className="bg-[#111113] border border-white/[0.08] rounded-md px-2.5 py-1.5 text-xs text-zinc-100 focus:outline-none focus:border-indigo-500"
              />
              <div className="flex justify-end gap-1.5">
                <button
                  type="button"
                  onClick={() => setSavingView(false)}
                  className="px-2.5 py-1 text-xs text-zinc-400 hover:text-zinc-200 cursor-pointer"
                >
                  {t("common.cancel")}
                </button>
                <button
                  type="submit"
                  className="px-3 py-1 rounded-md bg-indigo-600 hover:bg-indigo-500 text-xs font-medium text-white cursor-pointer"
                >
                  {t("common.save")}
                </button>
              </div>
            </form>
          )}
        </div>

        {/* Right: Quiet Icon-Only Controls */}
        <div className="ml-auto flex items-center gap-1 shrink-0 relative">
          <button
            type="button"
            onClick={() => onBlurNsfwChange(!blurNsfw)}
            title={t("search.blurNsfw")}
            className={`p-2 rounded-lg transition-colors cursor-pointer ${
              blurNsfw
                ? "bg-amber-500/20 text-amber-300"
                : "text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.05]"
            }`}
          >
            <EyeOff className="w-4 h-4" />
          </button>

          <button
            type="button"
            onClick={() => onHideNsfwChange(!hideNsfw)}
            title={t("search.safeMode")}
            className={`p-2 rounded-lg transition-colors cursor-pointer ${
              hideNsfw
                ? "bg-emerald-500/20 text-emerald-300"
                : "text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.05]"
            }`}
          >
            <Shield className="w-4 h-4" />
          </button>

          <button
            type="button"
            onClick={() => setShowViewMenu(!showViewMenu)}
            title={t("search.viewOptions")}
            className={`p-2 rounded-lg transition-colors cursor-pointer ${
              showViewMenu
                ? "bg-white/[0.08] text-white"
                : "text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.05]"
            }`}
          >
            <SlidersHorizontal className="w-4 h-4" />
          </button>

          <button
            type="button"
            onClick={onOpenSettings}
            title={t("search.settings")}
            className="relative p-2 rounded-lg text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.05] transition-colors cursor-pointer"
          >
            <Settings className="w-4 h-4" />
            {missingModels && (
              <span className="absolute top-1.5 right-1.5 w-2 h-2 rounded-full bg-indigo-400" />
            )}
          </button>

          {onToggleRightSidebar && (
            <button
              type="button"
              onClick={onToggleRightSidebar}
              title={t("sidebar.toggleRight")}
              className={`p-2 rounded-lg transition-colors cursor-pointer ${
                rightCollapsed
                  ? "bg-white/[0.08] text-zinc-100"
                  : "text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.05]"
              }`}
            >
              {rightCollapsed ? (
                <PanelRightOpen className="w-4 h-4" />
              ) : (
                <PanelRightClose className="w-4 h-4" />
              )}
            </button>
          )}

          {showViewMenu && (
            <>
              <div
                className="fixed inset-0 z-40"
                onClick={() => setShowViewMenu(false)}
              />
              <div className="absolute right-0 top-full mt-1.5 w-60 bg-[#1e1e23] border border-white/[0.08] rounded-xl shadow-2xl p-3 z-50 space-y-3 text-xs">
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between text-zinc-400">
                    <span>{t("search.thumbnailSize")}</span>
                    <span className="font-mono text-zinc-300">
                      {thumbSize}px
                    </span>
                  </div>
                  <input
                    type="range"
                    min={150}
                    max={360}
                    step={10}
                    value={thumbSize}
                    onChange={(e) => onThumbSizeChange(Number(e.target.value))}
                    className="w-full accent-indigo-500 cursor-pointer h-1"
                  />
                </div>

                <div className="h-px bg-white/[0.06]" />

                <div className="space-y-1">
                  <button
                    type="button"
                    onClick={() => {
                      setShowViewMenu(false);
                      onTagView();
                    }}
                    className="w-full px-2.5 py-1.5 rounded-lg hover:bg-white/[0.06] text-zinc-200 flex items-center gap-2 cursor-pointer"
                  >
                    <Sparkles className="w-3.5 h-3.5 text-emerald-400" />
                    <span>{t("search.tagView")}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setShowViewMenu(false);
                      onRenameView();
                    }}
                    className="w-full px-2.5 py-1.5 rounded-lg hover:bg-white/[0.06] text-zinc-200 flex items-center gap-2 cursor-pointer"
                  >
                    <FileEdit className="w-3.5 h-3.5 text-indigo-400" />
                    <span>{t("search.renameView")}</span>
                  </button>
                </div>
              </div>
            </>
          )}
        </div>
      </header>

      {/* Subtle hint when semantic mode is active and some images lack embeddings */}
      {semantic && missingEmbeddings > 0 && (
        <div className="px-4 py-1.5 bg-violet-500/10 border-t border-white/[0.04] text-[11px] text-violet-200/90 flex items-center gap-2">
          <Sparkles className="w-3 h-3 shrink-0" />
          <span>
            {missingEmbeddings === 1
              ? t("search.missingEmbeddingOne")
              : t("search.missingEmbeddings", { count: missingEmbeddings })}
          </span>
        </div>
      )}
    </div>
  );
};
