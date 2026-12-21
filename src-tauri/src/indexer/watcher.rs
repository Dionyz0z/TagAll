use crate::indexer::media::is_supported_image;
use anyhow::Result;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::Mutex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

pub struct FolderWatcher {
    watcher: Mutex<RecommendedWatcher>,
    watched_paths: Mutex<HashSet<PathBuf>>,
}

impl FolderWatcher {
    pub fn new(tx: UnboundedSender<PathBuf>) -> Result<Arc<Self>> {
        let watcher = RecommendedWatcher::new(
            move |res: notify::Result<Event>| {
                if let Ok(event) = res {
                    match event.kind {
                        EventKind::Create(_) | EventKind::Modify(_) => {
                            for path in event.paths {
                                if path.is_file() && is_supported_image(&path) {
                                    let _ = tx.send(path);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            },
            Config::default(),
        )?;

        Ok(Arc::new(Self {
            watcher: Mutex::new(watcher),
            watched_paths: Mutex::new(HashSet::new()),
        }))
    }

    pub fn watch_folder(&self, path: &Path) -> Result<()> {
        let canonical = path.to_path_buf();
        let mut set = self.watched_paths.lock();
        if set.contains(&canonical) {
            return Ok(());
        }
        if canonical.exists() {
            self.watcher
                .lock()
                .watch(&canonical, RecursiveMode::Recursive)?;
            set.insert(canonical);
        }
        Ok(())
    }

    pub fn unwatch_folder(&self, path: &Path) {
        let canonical = path.to_path_buf();
        let mut set = self.watched_paths.lock();
        if set.remove(&canonical) {
            let _ = self.watcher.lock().unwatch(&canonical);
        }
    }

    pub fn unwatch_all(&self) {
        let mut set = self.watched_paths.lock();
        let mut watcher = self.watcher.lock();
        for p in set.drain() {
            let _ = watcher.unwatch(&p);
        }
    }
}
