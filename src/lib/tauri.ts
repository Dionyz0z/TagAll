import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type {
  AddFolderResponse,
  BatchRenameResult,
  FolderRecord,
  ImageDetail,
  ModelsOverviewDto,
  QueueStats,
  RenameOptions,
  RenamePreviewItem,
  ScanSummary,
  SearchParams,
  SearchResponse,
  SmartView,
  TagCount,
  TagThresholds,
} from "../types/models";

export function toAssetUrl(filePath: string): string {
  if (!filePath) return "";
  return convertFileSrc(filePath);
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export const api = {
  // Folders
  listFolders: () => invoke<FolderRecord[]>("list_watched_folders"),
  addFolder: (
    path: string,
    autoTag = false,
    autoRename = false,
    renameTemplate = "{id}_{tags}"
  ) =>
    invoke<AddFolderResponse>("add_watched_folder", {
      path,
      autoTag,
      autoRename,
      renameTemplate,
    }),
  updateFolderSettings: (
    folderId: number,
    autoTag: boolean,
    autoRename: boolean,
    renameTemplate: string
  ) =>
    invoke<FolderRecord[]>("update_folder_settings", {
      folderId,
      autoTag,
      autoRename,
      renameTemplate,
    }),
  removeFolder: (folderId: number) =>
    invoke<FolderRecord[]>("remove_watched_folder", { folderId }),
  rescanFolder: (folderId: number) =>
    invoke<ScanSummary>("rescan_watched_folder", { folderId }),

  // Images
  getImageDetails: (imageId: number) =>
    invoke<ImageDetail | null>("get_image_details", { imageId }),
  updateImageMetadata: (
    imageId: number,
    notes: string,
    creator: string,
    sourceName: string,
    sourceUrl: string,
    rating: string
  ) =>
    invoke<ImageDetail | null>("update_image_metadata", {
      imageId,
      notes,
      creator,
      sourceName,
      sourceUrl,
      rating,
    }),
  requeueImages: (imageIds: number[]) =>
    invoke<number>("requeue_images_for_tagging", { imageIds }),
  queueAllUntagged: () => invoke<number>("queue_all_untagged"),
  cancelTaggingQueue: () => invoke<number>("cancel_tagging_queue"),
  clearAutoTags: (imageId: number) =>
    invoke<ImageDetail | null>("clear_auto_tags", { imageId }),
  clearImageOcr: (imageId: number) =>
    invoke<ImageDetail | null>("clear_image_ocr", { imageId }),
  deleteOcrBlock: (imageId: number, blockId: number) =>
    invoke<ImageDetail | null>("delete_ocr_block", { imageId, blockId }),
  clearBatchOcr: (imageIds: number[]) =>
    invoke<number>("clear_batch_ocr", { imageIds }),
  getQueueStats: () => invoke<QueueStats>("get_tagging_queue_stats"),
  recomputeMediaExtras: (imageIds: number[] | null) =>
    invoke<number>("recompute_media_extras", { imageIds }),

  // Tags
  addManualTag: (imageId: number, tagName: string, category?: string) =>
    invoke<ImageDetail | null>("add_manual_tag", {
      imageId,
      tagName,
      category,
    }),
  removeImageTag: (imageId: number, tagId: number) =>
    invoke<ImageDetail | null>("remove_image_tag", { imageId, tagId }),
  promoteSuggestionTag: (imageId: number, tagId: number) =>
    invoke<ImageDetail | null>("promote_suggestion_tag", { imageId, tagId }),
  dismissSuggestionTag: (imageId: number, tagId: number) =>
    invoke<ImageDetail | null>("dismiss_suggestion_tag", { imageId, tagId }),
  promoteAllSuggestions: (imageId: number) =>
    invoke<ImageDetail | null>("promote_all_searchable_suggestions", {
      imageId,
    }),
  autocompleteTags: (prefix?: string, limit = 60) =>
    invoke<TagCount[]>("autocomplete_tags", { prefix, limit }),

  // Search & Smart Views
  queryImages: (params: SearchParams) =>
    invoke<SearchResponse>("query_images", { params }),
  getSmartViews: () => invoke<SmartView[]>("get_smart_views"),
  saveSmartView: (name: string, queryJson: string, icon?: string) =>
    invoke<SmartView[]>("save_smart_view", { name, icon, queryJson }),
  deleteSmartView: (viewId: number) =>
    invoke<SmartView[]>("delete_smart_view", { viewId }),

  // Settings
  getTagThresholds: () => invoke<TagThresholds>("get_tag_thresholds"),
  setTagThresholds: (thresholds: TagThresholds) =>
    invoke<TagThresholds>("set_tag_thresholds", { thresholds }),

  // Renamer
  previewBatchRename: (imageIds: number[], options: RenameOptions) =>
    invoke<RenamePreviewItem[]>("preview_batch_rename", { imageIds, options }),
  applyBatchRename: (imageIds: number[], options: RenameOptions) =>
    invoke<BatchRenameResult>("apply_batch_rename", { imageIds, options }),
  undoBatchRename: (batchId: string) =>
    invoke<number>("undo_batch_rename", { batchId }),
  undoSingleRename: (imageId: number) =>
    invoke<string | null>("undo_single_image_rename", { imageId }),

  // AI Models
  getModelsOverview: () => invoke<ModelsOverviewDto>("get_models_overview"),
  setCustomModelsDir: (path: string) =>
    invoke<ModelsOverviewDto>("set_custom_models_dir", { path }),
  downloadAiModel: (modelId: string) =>
    invoke<ModelsOverviewDto>("download_ai_model", { modelId }),
  unloadVramModels: () => invoke<void>("unload_vram_models"),
};
