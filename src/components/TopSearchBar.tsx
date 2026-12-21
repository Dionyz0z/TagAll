import React, { useEffect, useRef, useState } from "react";
import {
  BookmarkPlus,
  Cpu,
  EyeOff,
  FileEdit,
  Search,
  ShieldAlert,
  Sparkles,
  X,
} from "lucide-react";
import { api } from "../lib/tauri";
import type { TagCount } from "../types/models";

interface TopSearchBarProps {
  query: string;
  onQueryChange: (q: string) => void;
  semantic: boolean;
  onSemanticChange: (val: boolean) => void;
  requiredTags: string[];
  onRemoveRequiredTag: (tag: string) => void;
  onAddRequiredTag: (tag: string) => void;
  blurNsfw: boolean;
  onBlurNsfwChange: (val: boolean) => void;
  hideNsfw: boolean;
  onHideNsfwChange: (val: boolean) => void;
  thumbSize: number;
  onThumbSizeChange: (val: number) => void;
  selectedCount: number;
  totalResults: number;
  installedModelsCount: number;
  onTagTargetImages: () => void;
  onOpenBatchRename: () => void;
  onOpenModelManager: () => void;
  onSaveSmartView: (name: string) => void;
}

export const TopSearchBar: React.FC<TopSearchBarProps> = ({
  query,
  onQueryChange,
  semantic,
  onSemanticChange,
  requiredTags,
  onRemoveRequiredTag,
  onAddRequiredTag,
  blurNsfw,
  onBlurNsfwChange,
  hideNsfw,
  onHideNsfwChange,
  thumbSize,
  onThumbSizeChange,
  selectedCount,
  totalResults,
  installedModelsCount,
  onTagTargetImages,
  onOpenBatchRename,
  onOpenModelManager,
  onSaveSmartView,
}) => {
  const [suggestions, setSuggestions] = useState<TagCount[]>([]);
  const [showSuggest, setShowSuggest] = useState(false);
  const [savingView, setSavingView] = useState(false);
  const [viewName, setViewName] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const lastWord = query.split(/\s+/).pop() || "";
    if (lastWord.length < 2 || lastWord.startsWith("-") || lastWord.startsWith("ocr:")) {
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
  }, [query]);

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
    <header className="h-13 border-b border-[#25272e] bg-[#16171a] px-3.5 flex items-center gap-3 shrink-0 z-20">
      {/* Search Input Box */}
      <div className="relative flex-1 max-w-2xl flex items-center bg-[#1e2026] border border-[#2c2f38] focus-within:border-indigo-500/70 rounded-lg px-2.5 py-1.5 gap-1.5 transition-colors">
        <Search className="w-4 h-4 text-zinc-400 shrink-0" />

        {requiredTags.map((tag) => (
          <span
            key={tag}
            className="inline-flex items-center gap-1 px-2 py-0.5 rounded bg-indigo-500/20 text-indigo-200 border border-indigo-500/30 text-xs font-medium shrink-0"
          >
            {tag}
            <button
              type="button"
              onClick={() => onRemoveRequiredTag(tag)}
              className="hover:text-white cursor-pointer"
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
              ? "Bedeutung oder Tags suchen (z. B. 'katzenmädchen im regen', 'wütendes meme', -nsfw)..."
              : "Tags, Dateiname oder Text suchen (z. B. 1girl black_hair, ocr:meme, -explicit)..."
          }
          className="flex-1 bg-transparent text-xs text-zinc-100 placeholder:text-zinc-500 focus:outline-none min-w-[160px]"
        />

        {(query || requiredTags.length > 0) && (
          <button
            type="button"
            onClick={() => {
              onQueryChange("");
              requiredTags.forEach(onRemoveRequiredTag);
            }}
            title="Suche leeren"
            className="text-zinc-500 hover:text-zinc-200 cursor-pointer p-0.5"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        )}

        {/* Semantic Search Toggle inside bar */}
        <button
          type="button"
          onClick={() => onSemanticChange(!semantic)}
          title="SigLIP 2 Bedeutungssuche (Deutsch & Englisch) kombinieren"
          className={`inline-flex items-center gap-1 px-2 py-0.5 rounded text-[11px] font-medium transition-colors cursor-pointer shrink-0 ${
            semantic
              ? "bg-violet-500/25 text-violet-200 border border-violet-400/40"
              : "bg-[#272a33] text-zinc-400 hover:text-zinc-200 border border-transparent"
          }`}
        >
          <Sparkles className="w-3 h-3" />
          Bedeutung
        </button>

        {/* Save Smart View button */}
        <button
          type="button"
          onClick={() => setSavingView(!savingView)}
          title="Aktuelle Suche als Smart View in der Seitenleiste speichern"
          className="text-zinc-400 hover:text-indigo-300 p-1 rounded hover:bg-[#2a2d36] cursor-pointer shrink-0"
        >
          <BookmarkPlus className="w-3.5 h-3.5" />
        </button>

        {/* Tag Autocomplete Dropdown */}
        {showSuggest && suggestions.length > 0 && (
          <div className="absolute left-0 top-full mt-1.5 w-72 bg-[#1c1e24] border border-[#2e323d] rounded-lg shadow-2xl py-1 z-50">
            <div className="px-2.5 py-1 text-[10px] uppercase tracking-wider text-zinc-500">
              Tag-Vorschläge
            </div>
            {suggestions.map((s) => (
              <button
                key={s.name}
                type="button"
                onMouseDown={() => handlePickSuggestion(s.name)}
                className="w-full px-2.5 py-1.5 text-left text-xs flex items-center justify-between hover:bg-[#282b34] text-zinc-200 cursor-pointer"
              >
                <span className="truncate font-mono">{s.name}</span>
                <span className="text-[11px] text-zinc-500 ml-2">{s.count}</span>
              </button>
            ))}
          </div>
        )}

        {/* Save Smart View Popover */}
        {savingView && (
          <form
            onSubmit={submitSmartView}
            className="absolute right-0 top-full mt-1.5 w-72 bg-[#1c1e24] border border-[#313542] rounded-lg shadow-2xl p-2.5 z-50 flex flex-col gap-2"
          >
            <div className="text-xs font-medium text-zinc-200">
              Smart View speichern
            </div>
            <input
              type="text"
              autoFocus
              value={viewName}
              onChange={(e) => setViewName(e.target.value)}
              placeholder="z. B. Katzenmädchen, Lustige Memes..."
              className="bg-[#131418] border border-[#2d303b] rounded px-2 py-1 text-xs text-zinc-100 focus:outline-none focus:border-indigo-500"
            />
            <div className="flex justify-end gap-1.5">
              <button
                type="button"
                onClick={() => setSavingView(false)}
                className="px-2 py-1 text-xs text-zinc-400 hover:text-zinc-200 cursor-pointer"
              >
                Abbrechen
              </button>
              <button
                type="submit"
                className="px-2.5 py-1 rounded bg-indigo-600 hover:bg-indigo-500 text-xs font-medium text-white cursor-pointer"
              >
                Speichern
              </button>
            </div>
          </form>
        )}
      </div>

      {/* Result Counter */}
      <span className="text-xs text-zinc-500 shrink-0 hidden xl:inline">
        {totalResults} {totalResults === 1 ? "Bild" : "Bilder"}
        {selectedCount > 0 ? ` (${selectedCount} markiert)` : ""}
      </span>

      {/* Right Toolbar Controls */}
      <div className="ml-auto flex items-center gap-2 shrink-0">
        {/* Thumbnail Size Slider */}
        <div className="hidden md:flex items-center gap-1.5 px-2">
          <input
            type="range"
            min={130}
            max={320}
            step={10}
            value={thumbSize}
            onChange={(e) => onThumbSizeChange(Number(e.target.value))}
            title={`Kachelgröße: ${thumbSize}px`}
            className="w-20 accent-indigo-500 cursor-pointer h-1"
          />
        </div>

        {/* NSFW Blur / Hide Toggles */}
        <button
          type="button"
          onClick={() => onBlurNsfwChange(!blurNsfw)}
          title="NSFW / Explicit Vorschaubilder weichzeichnen"
          className={`inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs border transition-colors cursor-pointer ${
            blurNsfw
              ? "bg-amber-500/15 text-amber-300 border-amber-500/30"
              : "bg-[#1e2026] text-zinc-400 border-[#2c2f38] hover:text-zinc-200"
          }`}
        >
          <EyeOff className="w-3.5 h-3.5" />
          <span className="hidden lg:inline">NSFW-Blur</span>
        </button>

        <button
          type="button"
          onClick={() => onHideNsfwChange(!hideNsfw)}
          title="NSFW komplett ausblenden (Safe Mode)"
          className={`inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs border transition-colors cursor-pointer ${
            hideNsfw
              ? "bg-emerald-500/15 text-emerald-300 border-emerald-500/30"
              : "bg-[#1e2026] text-zinc-400 border-[#2c2f38] hover:text-zinc-200"
          }`}
        >
          <ShieldAlert className="w-3.5 h-3.5" />
          <span className="hidden lg:inline">Safe</span>
        </button>

        {/* Manual Tag Trigger Button */}
        <button
          type="button"
          onClick={onTagTargetImages}
          title={
            selectedCount > 0
              ? `${selectedCount} markierte Bilder mit KI taggen`
              : "Aktuell gefilterte Ansicht mit KI taggen"
          }
          className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs bg-[#1e2026] hover:bg-[#272a33] text-zinc-200 border border-[#2c2f38] transition-colors cursor-pointer"
        >
          <Sparkles className="w-3.5 h-3.5 text-emerald-400" />
          <span>Taggen{selectedCount > 0 ? ` (${selectedCount})` : ""}</span>
        </button>

        {/* Batch Renamer Button */}
        <button
          type="button"
          onClick={onOpenBatchRename}
          title="Markierte oder gefilterte Bilder im Booru-Stil umbenennen"
          className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs bg-[#1e2026] hover:bg-[#272a33] text-zinc-200 border border-[#2c2f38] transition-colors cursor-pointer"
        >
          <FileEdit className="w-3.5 h-3.5 text-indigo-400" />
          <span>
            Umbenennen{selectedCount > 0 ? ` (${selectedCount})` : ""}
          </span>
        </button>

        {/* AI Models Manager Button */}
        <button
          type="button"
          onClick={onOpenModelManager}
          className={`inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs border transition-colors cursor-pointer ${
            installedModelsCount === 3
              ? "bg-[#1e2026] text-zinc-200 border-[#2c2f38] hover:bg-[#272a33]"
              : "bg-indigo-600/25 text-indigo-200 border-indigo-500/40 hover:bg-indigo-600/35"
          }`}
        >
          <Cpu className="w-3.5 h-3.5 text-indigo-400" />
          <span>KI-Modelle ({installedModelsCount}/3)</span>
        </button>
      </div>
    </header>
  );
};
