import React from "react";
import {
  CheckCircle2,
  Cpu,
  Download,
  FolderOpen,
  HardDrive,
  Loader2,
  X,
} from "lucide-react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { formatBytes } from "../lib/tauri";
import type {
  DownloadProgressEvent,
  ModelsOverviewDto,
} from "../types/models";

interface ModelManagerModalProps {
  open: boolean;
  overview: ModelsOverviewDto | null;
  downloadingId: string | null;
  progress: DownloadProgressEvent | null;
  onClose: () => void;
  onDownloadModel: (modelId: string) => void;
  onChangeModelsDir: (newPath: string) => void;
  onUnloadVram: () => void;
}

export const ModelManagerModal: React.FC<ModelManagerModalProps> = ({
  open,
  overview,
  downloadingId,
  progress,
  onClose,
  onDownloadModel,
  onChangeModelsDir,
  onUnloadVram,
}) => {
  if (!open || !overview) return null;

  const handlePickModelsFolder = async () => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
      title: "Lokalen ONNX-Modellordner auswählen",
    });
    if (typeof selected === "string" && selected.trim()) {
      onChangeModelsDir(selected);
    }
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/75 backdrop-blur-xs flex items-center justify-center p-4">
      <div className="w-full max-w-2xl bg-[#18191e] border border-[#2c2f3a] rounded-xl shadow-2xl overflow-hidden flex flex-col max-h-[88vh]">
        {/* Header */}
        <div className="px-5 py-3.5 border-b border-[#262932] flex items-center justify-between">
          <div className="flex items-center gap-2">
            <Cpu className="w-4 h-4 text-indigo-400" />
            <h2 className="text-sm font-semibold text-zinc-100">
              Lokale ONNX KI-Modelle & GPU-Engine
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="text-zinc-400 hover:text-zinc-100 cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Runtime Status & Folder Picker */}
        <div className="p-4 border-b border-[#262932] bg-[#141519] space-y-2.5 text-xs">
          <div className="flex items-center justify-between">
            <span className="text-zinc-400">
              Aktive Inferenz-Engine:{" "}
              <strong className="text-emerald-300">
                ONNX Runtime ({overview.activeProvider})
              </strong>
            </span>
            <button
              type="button"
              onClick={onUnloadVram}
              className="px-2.5 py-1 rounded bg-[#232630] hover:bg-[#2c303d] text-zinc-300 text-[11px] cursor-pointer"
            >
              GPU-VRAM jetzt freigeben
            </button>
          </div>

          <div className="flex items-center justify-between gap-2 pt-1">
            <div className="flex items-center gap-1.5 text-[11px] text-zinc-400 truncate">
              <HardDrive className="w-3.5 h-3.5 text-zinc-500 shrink-0" />
              <span className="truncate font-mono" title={overview.modelsRoot}>
                {overview.modelsRoot}
              </span>
            </div>
            <button
              type="button"
              onClick={handlePickModelsFolder}
              className="inline-flex items-center gap-1 px-2.5 py-1 rounded bg-[#232630] hover:bg-[#2c303d] text-zinc-200 text-[11px] shrink-0 cursor-pointer"
            >
              <FolderOpen className="w-3 h-3 text-amber-400" />
              Ordner wählen...
            </button>
          </div>
        </div>

        {/* Modular Model Cards (Refern style) */}
        <div className="p-4 space-y-3 overflow-y-auto">
          {overview.models.map((m) => {
            const isDownloading = downloadingId === m.id;
            const p =
              isDownloading && progress?.modelId === m.id ? progress : null;

            return (
              <div
                key={m.id}
                className="p-3.5 rounded-lg bg-[#1d1f26] border border-[#2b2e39] space-y-2"
              >
                <div className="flex items-start justify-between gap-3">
                  <div className="space-y-1">
                    <div className="text-xs font-semibold text-zinc-100 flex items-center gap-2">
                      <span>{m.name}</span>
                      <span className="text-[10px] px-1.5 py-0.5 rounded bg-[#282b36] text-zinc-400 font-normal">
                        ~{m.approxSizeMb} MB
                      </span>
                    </div>
                    <p className="text-[11px] text-zinc-400 leading-relaxed">
                      {m.description}
                    </p>
                  </div>

                  {m.installed ? (
                    <span className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md bg-emerald-500/15 border border-emerald-500/30 text-emerald-300 text-xs font-medium shrink-0">
                      <CheckCircle2 className="w-3.5 h-3.5" />
                      Bereit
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
                          Lädt...
                        </>
                      ) : (
                        <>
                          <Download className="w-3.5 h-3.5" />
                          Herunterladen
                        </>
                      )}
                    </button>
                  )}
                </div>

                {isDownloading && (
                  <div className="pt-1 space-y-1">
                    <div className="flex justify-between text-[10px] text-zinc-400 font-mono">
                      <span>{p?.fileName || "Verbinde mit Hugging Face..."}</span>
                      <span>
                        {p && p.totalBytes > 0
                          ? `${formatBytes(p.downloadedBytes)} / ${formatBytes(
                              p.totalBytes
                            )} (${Math.round(p.percent)}%)`
                          : p
                          ? formatBytes(p.downloadedBytes)
                          : ""}
                      </span>
                    </div>
                    <div className="w-full h-1.5 bg-[#121318] rounded-full overflow-hidden">
                      <div
                        style={{ width: `${Math.min(100, p?.percent || 5)}%` }}
                        className="h-full bg-indigo-500 transition-all duration-150"
                      />
                    </div>
                  </div>
                )}
              </div>
            );
          })}
        </div>

        <div className="px-5 py-3 border-t border-[#262932] bg-[#141519] flex items-center justify-between text-[11px] text-zinc-500">
          <span>
            100 % lokal & privat – Bilder verlassen niemals deinen PC.
          </span>
          <button
            type="button"
            onClick={onClose}
            className="px-3.5 py-1.5 rounded-md bg-[#232630] hover:bg-[#2c303d] text-zinc-200 text-xs cursor-pointer"
          >
            Fertig
          </button>
        </div>
      </div>
    </div>
  );
};
