import React, { useEffect, useState } from "react";
import { ArrowDownCircle, Copy, Minus, Square, X } from "lucide-react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useI18n } from "../i18n";

interface TitleBarProps {
  subtitle?: string;
  updateVersion?: string | null;
  onClickUpdate?: () => void;
}

export const TitleBar: React.FC<TitleBarProps> = ({
  subtitle,
  updateVersion,
  onClickUpdate,
}) => {
  const { t } = useI18n();
  const [maximized, setMaximized] = useState(false);
  const appWindow = getCurrentWindow();

  useEffect(() => {
    let mounted = true;
    appWindow
      .isMaximized()
      .then((m) => {
        if (mounted) setMaximized(m);
      })
      .catch(() => {});

    const unlistenPromise = appWindow.onResized(async () => {
      try {
        const m = await appWindow.isMaximized();
        if (mounted) setMaximized(m);
      } catch {
        // ignore outside Tauri context
      }
    });

    return () => {
      mounted = false;
      unlistenPromise.then((un) => un()).catch(() => {});
    };
  }, []);

  const handleDragMouseDown = (e: React.MouseEvent) => {
    if (e.button !== 0) return;
    if (e.detail === 2) {
      appWindow.toggleMaximize().catch(() => {});
    } else {
      appWindow.startDragging().catch(() => {});
    }
  };

  return (
    <div className="h-8 w-full bg-[#111113] border-b border-white/[0.06] flex items-center justify-between select-none shrink-0 z-50">
      {/* Draggable Brand + Breadcrumb Area */}
      <div
        data-tauri-drag-region
        onMouseDown={handleDragMouseDown}
        className="flex-1 h-full px-3 flex items-center gap-2 min-w-0 cursor-default"
      >
        <img
          src="/icon-64.png"
          alt=""
          draggable={false}
          className="w-[18px] h-[18px] rounded-[4px] pointer-events-none select-none shrink-0"
        />
        <span className="text-xs font-semibold text-zinc-200 tracking-tight pointer-events-none">
          {t("app.name")}
        </span>
        {subtitle && (
          <>
            <span className="text-zinc-600 text-xs pointer-events-none">/</span>
            <span className="text-xs text-zinc-400 truncate pointer-events-none">
              {subtitle}
            </span>
          </>
        )}
      </div>

      {/* Native Windows Style Window Controls (+ optional Update notification pill) */}
      <div className="flex items-center h-full shrink-0">
        {updateVersion && onClickUpdate && (
          <button
            type="button"
            onClick={onClickUpdate}
            title={t("updater.titlebarTitle", { version: updateVersion })}
            className="mr-2 px-2 py-0.5 rounded-full bg-emerald-500/15 hover:bg-emerald-500/25 border border-emerald-500/30 text-emerald-300 text-[11px] font-medium inline-flex items-center gap-1 transition-colors cursor-pointer"
          >
            <ArrowDownCircle className="w-3 h-3 shrink-0" />
            <span>{t("updater.titlebarBadge", { version: updateVersion })}</span>
          </button>
        )}

        <button
          type="button"
          onClick={() => appWindow.minimize()}
          title={t("titlebar.minimize")}
          className="h-full w-11 flex items-center justify-center text-zinc-400 hover:bg-white/[0.07] hover:text-zinc-100 transition-colors cursor-pointer"
        >
          <Minus className="w-3.5 h-3.5" />
        </button>

        <button
          type="button"
          onClick={() => appWindow.toggleMaximize()}
          title={maximized ? t("titlebar.restore") : t("titlebar.maximize")}
          className="h-full w-11 flex items-center justify-center text-zinc-400 hover:bg-white/[0.07] hover:text-zinc-100 transition-colors cursor-pointer"
        >
          {maximized ? (
            <Copy className="w-3 h-3 rotate-180" />
          ) : (
            <Square className="w-3 h-3" />
          )}
        </button>

        <button
          type="button"
          onClick={() => appWindow.close()}
          title={t("titlebar.close")}
          className="h-full w-11 flex items-center justify-center text-zinc-400 hover:bg-rose-600 hover:text-white transition-colors cursor-pointer"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
};
