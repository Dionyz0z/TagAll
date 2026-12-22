use crate::ai::model_manager::{
    download_model_bundle, list_models_status, ModelId, ModelInfoDto,
};
use crate::db::set_setting;
use crate::state::SharedState;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsOverviewDto {
    pub models_root: String,
    pub active_provider: String,
    pub models: Vec<ModelInfoDto>,
}

#[tauri::command]
pub fn get_models_overview(state: State<'_, Arc<SharedState>>) -> Result<ModelsOverviewDto, String> {
    let (root, provider) = {
        let ai = state.ai.lock();
        (
            ai.models_root().to_path_buf(),
            ai.active_provider().to_string(),
        )
    };
    let models = list_models_status(&root);
    Ok(ModelsOverviewDto {
        models_root: root.to_string_lossy().to_string(),
        active_provider: provider,
        models,
    })
}

#[tauri::command]
pub fn set_custom_models_dir(
    state: State<'_, Arc<SharedState>>,
    path: String,
) -> Result<ModelsOverviewDto, String> {
    let target = PathBuf::from(&path);
    std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    {
        let conn = state.db.lock();
        if target == state.default_models_dir {
            let _ = conn.execute("DELETE FROM app_settings WHERE key = 'models_dir'", []);
        } else {
            set_setting(&conn, "models_dir", &path).map_err(|e| e.to_string())?;
        }
    }
    {
        let mut ai = state.ai.lock();
        ai.set_models_root(target);
    }
    if state.has_any_installed_model() {
        state.worker_wake.notify_one();
    }
    get_models_overview(state)
}

#[tauri::command]
pub async fn download_ai_model(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    model_id: String,
) -> Result<ModelsOverviewDto, String> {
    let model = ModelId::from_id(&model_id).map_err(|e| e.to_string())?;
    let root = state.current_models_dir();
    let app_for_events = app.clone();

    download_model_bundle(model, &root, move |ev| {
        let _ = app_for_events.emit("models://download-progress", ev);
    })
    .await
    .map_err(|e| e.to_string())?;

    state.worker_wake.notify_one();
    get_models_overview(state)
}

#[tauri::command]
pub fn unload_vram_models(state: State<'_, Arc<SharedState>>) -> Result<(), String> {
    state.ai.lock().unload_all();
    Ok(())
}
