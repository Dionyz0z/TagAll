export interface FolderRecord {
  id: number;
  path: string;
  autoTag: boolean;
  autoRename: boolean;
  renameTemplate: string;
  enabled: boolean;
  imageCount: number;
}

export interface ScanSummary {
  added: number;
  relocated: number;
  skipped: number;
  removed: number;
  newImageIds: number[];
}

export interface AddFolderResponse {
  folder: FolderRecord;
  scan: ScanSummary;
}

export interface FolderScanProgressEvent {
  folderId: number;
  folderName: string;
  processed: number;
  total: number;
  added: number;
  currentFile: string;
  done: boolean;
}

export interface ImageSummary {
  id: number;
  folderId: number;
  filePath: string;
  fileName: string;
  thumbnailPath: string;
  width: number;
  height: number;
  fileSize: number;
  rating: string;
  tagStatus: "untagged" | "pending" | "processing" | "done" | "error" | string;
  dominantColors: string[];
  hasOcr: boolean;
  topTags: string[];
  score?: number | null;
}

export interface TagEntry {
  id: number;
  name: string;
  category: string;
  status:
    | "confirmed"
    | "searchable_suggestion"
    | "uncertain_idea"
    | "hidden"
    | "dismissed"
    | string;
  source: string;
  confidence: number;
}

export interface TagCount {
  name: string;
  category: string;
  count: number;
}

export interface OcrBlockRecord {
  id: number;
  text: string;
  confidence: number;
  bbox: [number, number][];
}

export interface RenameHistoryItem {
  id: number;
  batchId: string;
  imageId: number;
  oldPath: string;
  newPath: string;
  undone: boolean;
  renamedAt: string;
}

export interface ImageDetail {
  id: number;
  folderId: number;
  filePath: string;
  fileName: string;
  originalName: string;
  sha256: string;
  width: number;
  height: number;
  fileSize: number;
  thumbnailPath: string;
  dominantColors: string[];
  rating: string;
  notes: string;
  creator: string;
  sourceName: string;
  sourceUrl: string;
  ocrFullText: string;
  tagStatus: string;
  tagError: string;
  confirmedTags: TagEntry[];
  searchableSuggestions: TagEntry[];
  uncertainIdeas: TagEntry[];
  ocrBlocks: OcrBlockRecord[];
  lastRename?: RenameHistoryItem | null;
}

export interface SmartView {
  id: number;
  name: string;
  icon: string;
  queryJson: string;
  sortOrder: number;
}

export interface SearchParams {
  query: string;
  semantic: boolean;
  folderId?: number | null;
  rating?: string | null;
  hideNsfw: boolean;
  hasOcr?: boolean | null;
  tagStatus?: string | null;
  requiredTags: string[];
  limit?: number;
}

export interface SearchResponse {
  images: ImageSummary[];
  semanticActive: boolean;
  semanticError?: string | null;
  missingEmbeddings: number;
}

export interface TagThresholds {
  generalActive: number;
  generalUncertain: number;
  characterActive: number;
  characterUncertain: number;
}

export interface TagRules {
  aliasesText: string;
  blacklistText: string;
}

export interface TagRulesApplyStats {
  mergedUsages: number;
  blacklistedRemoved: number;
}

export interface TagRulesSaveResponse {
  rules: TagRules;
  stats: TagRulesApplyStats;
}

export interface QueueStats {
  untagged: number;
  pending: number;
  processing: number;
  done: number;
  error: number;
}

export interface WorkerProgressPayload {
  stats: QueueStats;
  activeImageId?: number | null;
  activeProvider: string;
  gpu?: GpuVramInfoDto | null;
}

export interface RenameOptions {
  template: string;
  maxTags: number;
  keepExistingNumericId: boolean;
  includeSuggestions: boolean;
  excludeMetaTags: boolean;
  ignoreCharacterTags: boolean;
}

export interface RenamePreviewItem {
  imageId: number;
  oldName: string;
  newName: string;
  oldPath: string;
  newPath: string;
  unchanged: boolean;
}

export interface BatchRenameResult {
  batchId: string;
  renamedCount: number;
  skippedCount: number;
  failedCount: number;
  firstError?: string | null;
  items: RenamePreviewItem[];
}

export interface CustomConceptsDto {
  text: string;
  filePath: string;
  builtinCount: number;
  customCount: number;
}

export interface SemanticReindexProgress {
  modelId: string;
  processed: number;
  total: number;
}

export interface GpuVramInfoDto {
  adapterName: string;
  shortName: string;
  totalBytes: number;
  appUsedBytes: number;
  systemUsedBytes: number;
  otherAppsBytes: number;
  isUnifiedMemory: boolean;
}

export interface ModelInfoDto {
  id: string;
  role: "tagger" | "ocr" | "semantic" | string;
  name: string;
  description: string;
  approxSizeMb: number;
  vramMb: number;
  vramHint: string;
  embeddingDim?: number | null;
  imageSize?: number | null;
  installed: boolean;
  loaded?: boolean;
  indexedCount: number;
  localDir: string;
}

export interface ModelsOverviewDto {
  modelsRoot: string;
  activeProvider: string;
  activeTaggerModel: string;
  activeSemanticModel: string;
  totalImages: number;
  indexedForActiveTagger: number;
  indexedForActiveModel: number;
  gpu?: GpuVramInfoDto | null;
  models: ModelInfoDto[];
}

export interface DownloadProgressEvent {
  modelId: string;
  fileName: string;
  downloadedBytes: number;
  totalBytes: number;
  percent: number;
  status: string;
}

export interface SemanticStatusEvent {
  status: "idle" | "loading" | "ready";
  modelId: string;
  modelName: string;
}

export interface AppRuntimeInfo {
  version: string;
  portable: boolean;
}
