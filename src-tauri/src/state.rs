use crate::ai::{
    gpu_info::{GpuMonitor, GpuVramInfoDto},
    model_manager::ModelId,
    AiRuntime,
};
use crate::db::{
    get_image_detail, get_setting, open_db, resolve_thumbnail_path, set_setting,
    vector_index::VectorIndex, ImageDetail,
};
use crate::indexer::watcher::FolderWatcher;
use anyhow::Result;
use parking_lot::{Mutex, RwLock};
use rusqlite::Connection;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{atomic::AtomicBool, Arc};
use tokio::sync::{mpsc::UnboundedSender, Notify};

const DEFAULT_CUSTOM_TAGS_HEADER: &str = "\
# TagAll Custom Zero-Shot Tags (SigLIP 2 — 0 MB extra VRAM)
# Write one tag per line, or add a visual description with `=`:
#   pitbull
#   my_car = red Mazda MX-5 sports car
";

pub struct SharedState {
    pub db: Mutex<Connection>,
    pub vector_index: RwLock<VectorIndex>,
    pub ai: Mutex<AiRuntime>,
    pub gpu_monitor: Mutex<GpuMonitor>,
    pub watcher: Arc<FolderWatcher>,
    pub worker_wake: Notify,
    pub worker_paused: AtomicBool,
    pub worker_busy: AtomicBool,
    pub active_downloads: Mutex<HashSet<ModelId>>,
    pub app_data_dir: PathBuf,
    pub custom_tags_path: PathBuf,
    pub thumb_dir: PathBuf,
    pub default_models_dir: PathBuf,
}

impl SharedState {
    pub fn initialize(
        app_data_dir: PathBuf,
        watcher_tx: UnboundedSender<PathBuf>,
    ) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&app_data_dir)?;
        let db_path = app_data_dir.join("tagall.db");
        let thumb_dir = app_data_dir.join("thumbnails");
        let default_models_dir = app_data_dir.join("models");
        let concept_cache_dir = app_data_dir.join("concept_cache");
        let custom_tags_path = app_data_dir.join("custom_tags.txt");

        std::fs::create_dir_all(&thumb_dir)?;
        std::fs::create_dir_all(&default_models_dir)?;
        std::fs::create_dir_all(&concept_cache_dir)?;

        let conn = open_db(&db_path)?;

        let custom_models_dir = get_setting(&conn, "models_dir")?
            .map(PathBuf::from)
            .filter(|p| p.exists());
        let active_models_dir = custom_models_dir.unwrap_or_else(|| default_models_dir.clone());

        let active_tagger_model = get_setting(&conn, "tagger_model_id")?
            .and_then(|s| ModelId::from_id(&s).ok())
            .filter(|m| m.is_tagger())
            .unwrap_or(ModelId::CaformerB36);

        let active_semantic_model = get_setting(&conn, "semantic_model_id")?
            .and_then(|s| ModelId::from_id(&s).ok())
            .filter(|m| m.is_semantic())
            .unwrap_or(ModelId::Siglip2Base);

        // Sync custom_tags.txt on disk <-> app_settings so users can edit either the file or Settings UI
        let custom_concepts_text = if custom_tags_path.is_file() {
            let disk_txt = std::fs::read_to_string(&custom_tags_path).unwrap_or_default();
            let _ = set_setting(&conn, "custom_concepts_text", &disk_txt);
            disk_txt
        } else if let Some(db_txt) = get_setting(&conn, "custom_concepts_text")? {
            let _ = std::fs::write(&custom_tags_path, &db_txt);
            db_txt
        } else {
            let _ = std::fs::write(&custom_tags_path, DEFAULT_CUSTOM_TAGS_HEADER);
            let _ = set_setting(&conn, "custom_concepts_text", DEFAULT_CUSTOM_TAGS_HEADER);
            DEFAULT_CUSTOM_TAGS_HEADER.to_string()
        };

        let mut vec_idx = VectorIndex::new();
        let _ = vec_idx.load_from_conn(&conn, active_semantic_model.as_str());

        let watcher = FolderWatcher::new(watcher_tx)?;

        // Re-attach watcher to all enabled folders on startup
        {
            let mut stmt = conn.prepare("SELECT path FROM folders WHERE enabled = 1")?;
            let paths: Vec<String> = stmt
                .query_map([], |r| r.get::<_, String>(0))?
                .flatten()
                .collect();
            for p in paths {
                let _ = watcher.watch_folder(std::path::Path::new(&p));
            }
        }

        let ai = AiRuntime::new(
            active_models_dir,
            concept_cache_dir,
            active_tagger_model,
            active_semantic_model,
            custom_concepts_text,
            true,
        );

        Ok(Arc::new(Self {
            db: Mutex::new(conn),
            vector_index: RwLock::new(vec_idx),
            ai: Mutex::new(ai),
            gpu_monitor: Mutex::new(GpuMonitor::new()),
            watcher,
            worker_wake: Notify::new(),
            worker_paused: AtomicBool::new(false),
            worker_busy: AtomicBool::new(false),
            active_downloads: Mutex::new(HashSet::new()),
            app_data_dir,
            custom_tags_path,
            thumb_dir,
            default_models_dir,
        }))
    }

    pub fn current_models_dir(&self) -> PathBuf {
        self.ai.lock().models_root().to_path_buf()
    }

    pub fn sample_gpu_vram(&self) -> Option<GpuVramInfoDto> {
        self.gpu_monitor.lock().query()
    }

    pub fn active_tagger_model(&self) -> ModelId {
        self.ai.lock().tagger_model()
    }

    pub fn active_semantic_model(&self) -> ModelId {
        self.ai.lock().semantic_model()
    }

    pub fn has_any_installed_model(&self) -> bool {
        let (root, tagger, sem) = {
            let ai = self.ai.lock();
            (
                ai.models_root().to_path_buf(),
                ai.tagger_model(),
                ai.semantic_model(),
            )
        };
        tagger.is_installed(&root)
            || ModelId::PpOcrV6s.is_installed(&root)
            || sem.is_installed(&root)
    }

    pub fn get_image_detail_resolved(
        &self,
        conn: &Connection,
        image_id: i64,
    ) -> Result<Option<ImageDetail>, String> {
        let mut detail = get_image_detail(conn, image_id).map_err(|e| e.to_string())?;
        if let Some(ref mut d) = detail {
            d.thumbnail_path = resolve_thumbnail_path(&d.thumbnail_path, &self.thumb_dir);
        }
        Ok(detail)
    }
}
