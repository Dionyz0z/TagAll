pub mod caformer;
pub mod model_manager;
pub mod pp_ocr;
pub mod siglip2;
pub mod worker;

use crate::ai::{
    caformer::{CaformerPrediction, CaformerTagger},
    model_manager::ModelId,
    pp_ocr::{OcrLineResult, PpOcrEngine},
    siglip2::Siglip2Engine,
};
use anyhow::{Context, Result};
use image::DynamicImage;
use ort::{
    environment::Environment,
    ep::{CPU, DirectML},
    session::{builder::GraphOptimizationLevel, Session},
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageAiAnalysis {
    pub rating: String,
    pub caformer_tags: Vec<CaformerPrediction>,
    pub siglip_tags: Vec<(String, f32)>,
    pub embedding: Option<Vec<f32>>,
    pub ocr_lines: Vec<OcrLineResult>,
    pub active_provider: String,
}

static GLOBAL_ORT_ENV: OnceLock<Environment> = OnceLock::new();

fn get_ort_env() -> Result<&'static Environment> {
    if let Some(env) = GLOBAL_ORT_ENV.get() {
        return Ok(env);
    }
    let env = ort::init().with_name("TagAll").build()?;
    let _ = GLOBAL_ORT_ENV.set(env);
    GLOBAL_ORT_ENV
        .get()
        .context("Konnte globale ONNX-Runtime-Umgebung nicht initialisieren")
}

fn try_build_gpu_session(env: &Environment, model_path: &Path) -> Result<Session> {
    let session = Session::builder(env)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .with_execution_providers([DirectML::default().build(), CPU::default().build()])
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .commit_from_file(model_path)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(session)
}

fn try_build_cpu_session(env: &Environment, model_path: &Path) -> Result<Session> {
    let session = Session::builder(env)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .with_execution_providers([CPU::default().build()])
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .commit_from_file(model_path)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(session)
}

pub fn build_ort_session(model_path: &Path, prefer_gpu: bool) -> Result<(Session, String)> {
    let env = get_ort_env()?;
    if prefer_gpu {
        if let Ok(session) = try_build_gpu_session(env, model_path) {
            return Ok((session, "DirectML (GPU)".to_string()));
        }
    }

    let cpu_session = try_build_cpu_session(env, model_path).with_context(|| {
        format!(
            "ONNX-Modell konnte nicht geladen werden: {}",
            model_path.display()
        )
    })?;

    Ok((cpu_session, "CPU".to_string()))
}

pub struct AiRuntime {
    models_root: PathBuf,
    prefer_gpu: bool,
    caformer: Option<CaformerTagger>,
    siglip2: Option<Siglip2Engine>,
    pp_ocr: Option<PpOcrEngine>,
    last_used: Instant,
    active_provider: String,
}

impl AiRuntime {
    pub fn new(models_root: PathBuf, prefer_gpu: bool) -> Self {
        Self {
            models_root,
            prefer_gpu,
            caformer: None,
            siglip2: None,
            pp_ocr: None,
            last_used: Instant::now(),
            active_provider: if prefer_gpu {
                "DirectML (Bereit)".to_string()
            } else {
                "CPU".to_string()
            },
        }
    }

    pub fn set_models_root(&mut self, new_root: PathBuf) {
        self.unload_all();
        self.models_root = new_root;
    }

    pub fn models_root(&self) -> &Path {
        &self.models_root
    }

    pub fn active_provider(&self) -> &str {
        &self.active_provider
    }

    pub fn unload_all(&mut self) {
        self.caformer = None;
        self.siglip2 = None;
        self.pp_ocr = None;
    }

    pub fn unload_if_idle(&mut self, max_idle_secs: u64) -> bool {
        if (self.caformer.is_some() || self.siglip2.is_some() || self.pp_ocr.is_some())
            && self.last_used.elapsed().as_secs() >= max_idle_secs
        {
            self.unload_all();
            return true;
        }
        false
    }

    fn ensure_caformer(&mut self) -> Result<Option<&mut CaformerTagger>> {
        let dir = self.models_root.join(ModelId::CaformerB36.folder_name());
        if !ModelId::CaformerB36.is_installed(&self.models_root) {
            return Ok(None);
        }
        if self.caformer.is_none() {
            let (tagger, prov) = CaformerTagger::load(&dir, self.prefer_gpu)?;
            self.active_provider = prov;
            self.caformer = Some(tagger);
        }
        self.last_used = Instant::now();
        Ok(self.caformer.as_mut())
    }

    pub fn ensure_siglip2(&mut self) -> Result<Option<&mut Siglip2Engine>> {
        let dir = self.models_root.join(ModelId::Siglip2Base.folder_name());
        if !ModelId::Siglip2Base.is_installed(&self.models_root) {
            return Ok(None);
        }
        if self.siglip2.is_none() {
            let (engine, prov) = Siglip2Engine::load(&dir, self.prefer_gpu)?;
            self.active_provider = prov;
            self.siglip2 = Some(engine);
        }
        self.last_used = Instant::now();
        Ok(self.siglip2.as_mut())
    }

    fn ensure_pp_ocr(&mut self) -> Result<Option<&mut PpOcrEngine>> {
        let dir = self.models_root.join(ModelId::PpOcrV6s.folder_name());
        if !ModelId::PpOcrV6s.is_installed(&self.models_root) {
            return Ok(None);
        }
        if self.pp_ocr.is_none() {
            let (engine, prov) = PpOcrEngine::load(&dir, self.prefer_gpu)?;
            self.active_provider = prov;
            self.pp_ocr = Some(engine);
        }
        self.last_used = Instant::now();
        Ok(self.pp_ocr.as_mut())
    }

    pub fn encode_search_query(&mut self, query: &str) -> Result<Option<Vec<f32>>> {
        let Some(siglip) = self.ensure_siglip2()? else {
            return Ok(None);
        };
        let vec = siglip.encode_text(query)?;
        Ok(Some(vec))
    }

    pub fn analyze_image(&mut self, img: &DynamicImage) -> Result<ImageAiAnalysis> {
        self.last_used = Instant::now();
        let mut rating = "general".to_string();
        let mut caformer_tags = Vec::new();
        let mut siglip_tags = Vec::new();
        let mut embedding = None;
        let mut ocr_lines = Vec::new();

        if let Some(caformer) = self.ensure_caformer()? {
            let out = caformer.predict(img)?;
            rating = out.rating;
            caformer_tags = out.tags;
        }

        if let Some(siglip) = self.ensure_siglip2()? {
            let (emb, zs_tags) = siglip.analyze_image(img)?;
            embedding = Some(emb);
            siglip_tags = zs_tags;
        }

        if let Some(ocr) = self.ensure_pp_ocr()? {
            ocr_lines = ocr.recognize(img)?;
        }

        Ok(ImageAiAnalysis {
            rating,
            caformer_tags,
            siglip_tags,
            embedding,
            ocr_lines,
            active_provider: self.active_provider.clone(),
        })
    }
}
