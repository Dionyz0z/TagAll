use crate::ai::{model_manager::ModelId, AiRuntime};
use crate::db::{
    get_image_detail, get_setting, open_db, resolve_thumbnail_path, vector_index::VectorIndex,
    ImageDetail,
};
use crate::indexer::watcher::FolderWatcher;
use anyhow::Result;
use parking_lot::{Mutex, RwLock};
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::{atomic::AtomicBool, Arc};
use tokio::sync::{mpsc::UnboundedSender, Notify};

pub struct SharedState {
    pub db: Mutex<Connection>,
    pub vector_index: RwLock<VectorIndex>,
    pub ai: Mutex<AiRuntime>,
    pub watcher: Arc<FolderWatcher>,
    pub worker_wake: Notify,
    pub worker_paused: AtomicBool,
    pub worker_busy: AtomicBool,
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
        std::fs::create_dir_all(&thumb_dir)?;
        std::fs::create_dir_all(&default_models_dir)?;

        let conn = open_db(&db_path)?;

        let custom_models_dir = get_setting(&conn, "models_dir")?
            .map(PathBuf::from)
            .filter(|p| p.exists());
        let active_models_dir = custom_models_dir.unwrap_or_else(|| default_models_dir.clone());

        let mut vec_idx = VectorIndex::new();
        let _ = vec_idx.load_from_conn(&conn);

        let watcher = FolderWatcher::new(watcher_tx)?;

        // Re-attach watcher to all enabled folders on startup
        {
            let mut stmt =
                conn.prepare("SELECT path FROM folders WHERE enabled = 1")?;
            let paths: Vec<String> = stmt
                .query_map([], |r| r.get::<_, String>(0))?
                .flatten()
                .collect();
            for p in paths {
                let _ = watcher.watch_folder(std::path::Path::new(&p));
            }
        }

        let ai = AiRuntime::new(active_models_dir, true);

        Ok(Arc::new(Self {
            db: Mutex::new(conn),
            vector_index: RwLock::new(vec_idx),
            ai: Mutex::new(ai),
            watcher,
            worker_wake: Notify::new(),
            worker_paused: AtomicBool::new(false),
            worker_busy: AtomicBool::new(false),
            thumb_dir,
            default_models_dir,
        }))
    }

    pub fn current_models_dir(&self) -> PathBuf {
        self.ai.lock().models_root().to_path_buf()
    }

    pub fn has_any_installed_model(&self) -> bool {
        let root = self.current_models_dir();
        ModelId::all().iter().any(|m| m.is_installed(&root))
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
