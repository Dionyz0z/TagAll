import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type {
  AddFolderResponse,
  AppRuntimeInfo,
  BatchRenameResult,
  CustomConceptsDto,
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
  TagRules,
  TagRulesSaveResponse,
  TagThresholds,
} from "../types/models";

export function toAssetUrl(filePath: string, cacheBust?: number): string {
  if (!filePath) return "";
  const url = convertFileSrc(filePath);
  if (!cacheBust) return url;
  return url.includes("?") ? `${url}&v=${cacheBust}` : `${url}?v=${cacheBust}`;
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

  // Images & OS Integration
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
  revealInExplorer: (path: string) =>
    invoke<void>("reveal_in_explorer", { path }),
  copyImageToClipboard: (imageId: number) =>
    invoke<void>("copy_image_to_clipboard", { imageId }),
  trashImages: (imageIds: number[]) =>
    invoke<number>("trash_images", { imageIds }),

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
  renameOrMergeLibraryTag: (
    oldName: string,
    newName: string,
    saveAsAlias: boolean
  ) =>
    invoke<number>("rename_or_merge_library_tag", {
      oldName,
      newName,
      saveAsAlias,
    }),
  blacklistLibraryTag: (tagName: string) =>
    invoke<number>("blacklist_library_tag", { tagName }),

  // Search & Smart Views
  preloadSemanticModel: () => invoke<boolean>("preload_semantic_model"),
  queryImages: (params: SearchParams) =>
    invoke<SearchResponse>("query_images", { params }),
  findSimilarImages: (
    imageId: number,
    folderId?: number | null,
    hideNsfw = false
  ) =>
    invoke<SearchResponse>("find_similar_images", {
      imageId,
      folderId,
      hideNsfw,
    }),
  getSmartViews: () => invoke<SmartView[]>("get_smart_views"),
  saveSmartView: (name: string, queryJson: string, icon?: string) =>
    invoke<SmartView[]>("save_smart_view", { name, icon, queryJson }),
  deleteSmartView: (viewId: number) =>
    invoke<SmartView[]>("delete_smart_view", { viewId }),

  // Settings & Maintenance
  getAppRuntimeInfo: () => invoke<AppRuntimeInfo>("get_app_runtime_info"),
  getTagThresholds: () => invoke<TagThresholds>("get_tag_thresholds"),
  setTagThresholds: (thresholds: TagThresholds) =>
    invoke<TagThresholds>("set_tag_thresholds", { thresholds }),
  getTagRules: () => invoke<TagRules>("get_tag_rules"),
  setTagRules: (rules: TagRules) =>
    invoke<TagRulesSaveResponse>("set_tag_rules", { rules }),
  getCustomConcepts: () => invoke<CustomConceptsDto>("get_custom_concepts"),
  setCustomConcepts: (text: string) =>
    invoke<CustomConceptsDto>("set_custom_concepts", { text }),
  clearLibraryDatabase: () => invoke<void>("clear_library_database"),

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
  setActiveTaggerModel: (modelId: string) =>
    invoke<ModelsOverviewDto>("set_active_tagger_model", { modelId }),
  setActiveSemanticModel: (modelId: string) =>
    invoke<ModelsOverviewDto>("set_active_semantic_model", { modelId }),
  setCustomModelsDir: (path: string) =>
    invoke<ModelsOverviewDto>("set_custom_models_dir", { path }),
  downloadAiModel: (modelId: string) =>
    invoke<ModelsOverviewDto>("download_ai_model", { modelId }),
  reindexTaggerTags: (forceAll = false) =>
    invoke<number>("reindex_tagger_tags", { forceAll }),
  reindexSemanticEmbeddings: (forceAll = false) =>
    invoke<number>("reindex_semantic_embeddings", { forceAll }),
  unloadVramModels: () => invoke<ModelsOverviewDto>("unload_vram_models"),
};
