import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  Copy,
  FileEdit,
  FolderOpen,
  RefreshCw,
  Sparkles,
  Trash2,
} from "lucide-react";
import { useI18n } from "../i18n";

export interface ContextMenuState {
  x: number;
  y: number;
  imageId: number;
  filePath: string;
  fileName: string;
  targetIds: number[];
}

interface ContextMenuProps {
  menu: ContextMenuState | null;
  onClose: () => void;
  onCopyImage: (imageId: number) => void;
  onFindSimilar: (imageId: number, fileName: string) => void;
  onShowInExplorer: (filePath: string) => void;
  onRetag: (imageIds: number[]) => void;
  onRename: (imageIds: number[]) => void;
  onTrash: (imageIds: number[]) => void;
}

export const ContextMenu: React.FC<ContextMenuProps> = ({
  menu,
  onClose,
  onCopyImage,
  onFindSimilar,
  onShowInExplorer,
  onRetag,
  onRename,
  onTrash,
}) => {
  const { t } = useI18n();
  const menuRef = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number }>({
    left: 0,
    top: 0,
  });

  useLayoutEffect(() => {
    if (!menu) return;
    const el = menuRef.current;
    const w = el?.offsetWidth || 224;
    const h = el?.offsetHeight || 236;
    const left = Math.max(8, Math.min(menu.x, window.innerWidth - w - 8));
    const top = Math.max(36, Math.min(menu.y, window.innerHeight - h - 8));
    setPos({ left, top });
  }, [menu]);

  useEffect(() => {
    if (!menu) return;
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    const handleGlobalDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };
    window.addEventListener("keydown", handleKey);
    window.addEventListener("mousedown", handleGlobalDown);
    window.addEventListener("wheel", onClose, { passive: true });
    return () => {
      window.removeEventListener("keydown", handleKey);
      window.removeEventListener("mousedown", handleGlobalDown);
      window.removeEventListener("wheel", onClose);
    };
  }, [menu, onClose]);

  if (!menu) return null;

  const multiCount = menu.targetIds.length;
  const isMulti = multiCount > 1;

  return (
    <div
      ref={menuRef}
      style={{ left: `${pos.left}px`, top: `${pos.top}px` }}
      onContextMenu={(e) => e.preventDefault()}
      className="fixed z-50 w-56 py-1.5 rounded-xl bg-[#1b1b20]/98 border border-white/[0.1] shadow-2xl backdrop-blur-md text-xs text-zinc-200 select-none"
    >
      <button
        type="button"
        onClick={() => {
          onCopyImage(menu.imageId);
          onClose();
        }}
        className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-white/[0.08] text-left cursor-pointer"
      >
        <Copy className="w-3.5 h-3.5 text-zinc-400 shrink-0" />
        <span>{t("ctx.copyImage")}</span>
      </button>

      <button
        type="button"
        onClick={() => {
          onFindSimilar(menu.imageId, menu.fileName);
          onClose();
        }}
        className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-white/[0.08] text-left cursor-pointer"
      >
        <Sparkles className="w-3.5 h-3.5 text-violet-400 shrink-0" />
        <span>{t("ctx.findSimilar")}</span>
      </button>

      <button
        type="button"
        onClick={() => {
          onShowInExplorer(menu.filePath);
          onClose();
        }}
        className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-white/[0.08] text-left cursor-pointer"
      >
        <FolderOpen className="w-3.5 h-3.5 text-amber-400/90 shrink-0" />
        <span>{t("ctx.showInExplorer")}</span>
      </button>

      <div className="my-1 h-px bg-white/[0.07]" />

      <button
        type="button"
        onClick={() => {
          onRetag(menu.targetIds);
          onClose();
        }}
        className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-white/[0.08] text-left cursor-pointer"
      >
        <RefreshCw className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
        <span>
          {isMulti
            ? t("ctx.retagMany", { count: multiCount })
            : t("ctx.retag")}
        </span>
      </button>

      <button
        type="button"
        onClick={() => {
          onRename(menu.targetIds);
          onClose();
        }}
        className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-white/[0.08] text-left cursor-pointer"
      >
        <FileEdit className="w-3.5 h-3.5 text-indigo-400 shrink-0" />
        <span>
          {isMulti
            ? t("ctx.renameMany", { count: multiCount })
            : t("ctx.rename")}
        </span>
      </button>

      <div className="my-1 h-px bg-white/[0.07]" />

      <button
        type="button"
        onClick={() => {
          onTrash(menu.targetIds);
          onClose();
        }}
        className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-rose-500/15 text-rose-300 hover:text-rose-200 text-left cursor-pointer"
      >
        <Trash2 className="w-3.5 h-3.5 shrink-0" />
        <span>
          {isMulti
            ? t("ctx.trashMany", { count: multiCount })
            : t("ctx.trash")}
        </span>
      </button>
    </div>
  );
};
