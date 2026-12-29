pub mod caformer;
pub mod concepts;
pub mod gpu_info;
pub mod model_manager;
pub mod pp_ocr;
pub mod siglip2;
pub mod worker;

use crate::ai::{
    caformer::{CaformerOutput, CaformerPrediction, CaformerTagger},
    model_manager::ModelId,
    pp_ocr::{OcrLineResult, PpOcrEngine},
    siglip2::{Siglip2Engine, ZeroShotPrediction},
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
    pub tagger_model_id: Option<String>,
    pub caformer_tags: Vec<CaformerPrediction>,
    pub siglip_tags: Vec<ZeroShotPrediction>,
    pub semantic_model_id: Option<String>,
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
        .context("Failed to initialize global ONNX Runtime environment")
}

fn try_build_gpu_session(env: &Environment, model_path: &Path) -> Result<Session> {
    let dml = match crate::ai::gpu_info::preferred_directml_device_id() {
        Some(device_id) => DirectML::default().with_device_id(device_id),
        None => DirectML::default(),
    };
    let session = Session::builder(env)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .with_memory_pattern(false)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .with_parallel_execution(false)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .with_execution_providers([dml.build(), CPU::default().build()])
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
            return Ok((session, "DirectML · GPU".to_string()));
        }
    }

    let cpu_session = try_build_cpu_session(env, model_path)
        .with_context(|| format!("Failed to load ONNX model: {}", model_path.display()))?;

    Ok((cpu_session, "CPU".to_string()))
}

pub struct AiRuntime {
    models_root: PathBuf,
    concept_cache_dir: PathBuf,
    tagger_model: ModelId,
    semantic_model: ModelId,
    custom_concepts_text: String,
    prefer_gpu: bool,
    caformer: Option<CaformerTagger>,
    siglip2: Option<Siglip2Engine>,
    pp_ocr: Option<PpOcrEngine>,
    last_used: Instant,
    active_provider: String,
}

impl AiRuntime {
    pub fn new(
        models_root: PathBuf,
        concept_cache_dir: PathBuf,
        tagger_model: ModelId,
        semantic_model: ModelId,
        custom_concepts_text: String,
        prefer_gpu: bool,
    ) -> Self {
        let tagger = if tagger_model.is_tagger() {
            tagger_model
        } else {
            ModelId::CaformerB36
        };
        let sem = if semantic_model.is_semantic() {
            semantic_model
        } else {
            ModelId::Siglip2Base
        };
        Self {
            models_root,
            concept_cache_dir,
            tagger_model: tagger,
            semantic_model: sem,
            custom_concepts_text,
            prefer_gpu,
            caformer: None,
            siglip2: None,
            pp_ocr: None,
            last_used: Instant::now(),
            active_provider: if prefer_gpu {
                "DirectML · Ready".to_string()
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

    pub fn tagger_model(&self) -> ModelId {
        self.tagger_model
    }

    pub fn set_tagger_model(&mut self, model: ModelId) {
        if !model.is_tagger() {
            return;
        }
        if self.tagger_model != model {
            self.caformer = None;
            self.tagger_model = model;
        }
    }

    pub fn semantic_model(&self) -> ModelId {
        self.semantic_model
    }

    pub fn set_semantic_model(&mut self, model: ModelId) {
        if !model.is_semantic() {
            return;
        }
        if self.semantic_model != model {
            self.siglip2 = None;
            self.semantic_model = model;
        }
    }

    pub fn custom_concepts_text(&self) -> &str {
        &self.custom_concepts_text
    }

    pub fn set_custom_concepts(&mut self, text: String) -> Result<()> {
        self.custom_concepts_text = text;
        let cache_dir = self.concept_cache_dir.clone();
        let txt = self.custom_concepts_text.clone();
        if let Some(ref mut engine) = self.siglip2 {
            engine.rebuild_concepts(&cache_dir, &txt)?;
        }
        Ok(())
    }

    pub fn active_provider(&self) -> &str {
        &self.active_provider
    }

    pub fn loaded_model_ids(&self) -> Vec<ModelId> {
        let mut loaded = Vec::with_capacity(3);
        if let Some(ref t) = self.caformer {
            loaded.push(t.model_id());
        }
        if self.pp_ocr.is_some() {
            loaded.push(ModelId::PpOcrV6s);
        }
        if let Some(ref s) = self.siglip2 {
            if s.has_vision() {
                loaded.push(s.model_id());
            }
        }
        loaded
    }

    pub fn is_semantic_text_loaded(&self) -> bool {
        self.siglip2
            .as_ref()
            .map(|s| s.model_id() == self.semantic_model)
            .unwrap_or(false)
    }

    pub fn unload_all(&mut self) {
        self.caformer = None;
        self.siglip2 = None;
        self.pp_ocr = None;
        if self.prefer_gpu {
            self.active_provider = "DirectML · Ready".to_string();
        }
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

    pub fn ensure_tagger(&mut self) -> Result<Option<&mut CaformerTagger>> {
        let target = self.tagger_model;
        if !target.is_installed(&self.models_root) {
            return Ok(None);
        }
        let needs_load = self
            .caformer
            .as_ref()
            .map(|t| t.model_id() != target)
            .unwrap_or(true);
        if needs_load {
            let dir = self.models_root.join(target.folder_name());
            let (tagger, prov) = CaformerTagger::load(target, &dir, self.prefer_gpu)?;
            self.active_provider = prov;
            self.caformer = Some(tagger);
        }
        self.last_used = Instant::now();
        Ok(self.caformer.as_mut())
    }

    /// Ensures ONLY the SigLIP 2 text encoder & tokenizer are loaded in VRAM (fast path for `Meaning` search).
    pub fn ensure_siglip2_text(&mut self) -> Result<Option<&mut Siglip2Engine>> {
        let target = self.semantic_model;
        if !target.is_installed(&self.models_root) {
            return Ok(None);
        }
        let needs_load = self
            .siglip2
            .as_ref()
            .map(|e| e.model_id() != target)
            .unwrap_or(true);
        if needs_load {
            let dir = self.models_root.join(target.folder_name());
            let (engine, prov) = Siglip2Engine::load_text_only(target, &dir, self.prefer_gpu)?;
            self.active_provider = prov;
            self.siglip2 = Some(engine);
        }
        self.last_used = Instant::now();
        Ok(self.siglip2.as_mut())
    }

    /// Ensures BOTH the SigLIP 2 text encoder AND vision encoder + zero-shot concept bank are loaded.
    /// Reuses an already-preloaded text encoder without reloading it.
    pub fn ensure_siglip2(&mut self) -> Result<Option<&mut Siglip2Engine>> {
        if self.ensure_siglip2_text()?.is_none() {
            return Ok(None);
        }
        let target = self.semantic_model;
        let dir = self.models_root.join(target.folder_name());
        let cache_dir = self.concept_cache_dir.clone();
        let custom_txt = self.custom_concepts_text.clone();
        let prefer_gpu = self.prefer_gpu;
        if let Some(ref mut engine) = self.siglip2 {
            if let Some(prov) = engine.ensure_vision(&dir, prefer_gpu)? {
                self.active_provider = prov;
            }
            engine.ensure_concepts(&cache_dir, &custom_txt)?;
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
        let Some(siglip) = self.ensure_siglip2_text()? else {
            return Ok(None);
        };
        let vec = siglip.encode_text(query)?;
        Ok(Some(vec))
    }

    /// Runs ONLY the currently selected Art/Booru Tagger preset (skipping PP-OCR and SigLIP 2)
    /// for fast 1-click re-tagging when switching tagger presets.
    pub fn analyze_tagger_only(
        &mut self,
        img: &DynamicImage,
    ) -> Result<Option<(ModelId, CaformerOutput)>> {
        self.last_used = Instant::now();
        let model = self.tagger_model;
        let Some(tagger) = self.ensure_tagger()? else {
            return Ok(None);
        };
        let out = tagger.predict(img)?;
        Ok(Some((model, out)))
    }

    /// Runs ONLY the currently selected SigLIP 2 preset (skipping Art Tagger and PP-OCR)
    /// for fast 1-click semantic & meme/custom tag re-indexing when switching presets or custom_tags.txt.
    pub fn analyze_semantic_only(
        &mut self,
        img: &DynamicImage,
        known_ocr_alnum_chars: Option<usize>,
    ) -> Result<Option<(ModelId, Vec<f32>, Vec<ZeroShotPrediction>)>> {
        self.last_used = Instant::now();
        let model = self.semantic_model;
        let Some(siglip) = self.ensure_siglip2()? else {
            return Ok(None);
        };
        let (emb, zs_tags) = siglip.analyze_image(img, known_ocr_alnum_chars)?;
        Ok(Some((model, emb, zs_tags)))
    }

    pub fn analyze_image(&mut self, img: &DynamicImage) -> Result<ImageAiAnalysis> {
        self.last_used = Instant::now();
        let mut rating = "general".to_string();
        let mut tagger_model_id = None;
        let mut caformer_tags = Vec::new();
        let mut siglip_tags = Vec::new();
        let mut semantic_model_id = None;
        let mut embedding = None;
        let mut ocr_lines = Vec::new();
        let mut known_ocr_alnum_chars: Option<usize> = None;

        let active_tagger = self.tagger_model;
        if let Some(tagger) = self.ensure_tagger()? {
            let out = tagger.predict(img)?;
            rating = out.rating;
            caformer_tags = out.tags;
            tagger_model_id = Some(active_tagger.as_str().to_string());
        }

        // Run PP-OCR before SigLIP 2 so UI/text-dependent concepts (`4chan_screenshot`, `discord_screenshot`, etc.)
        // are automatically gated by whether actual readable text exists in the image.
        if let Some(ocr) = self.ensure_pp_ocr()? {
            ocr_lines = ocr.recognize(img)?;
            let total_alnum: usize = ocr_lines
                .iter()
                .map(|l| crate::ai::concepts::count_ocr_alnum_chars(&l.text))
                .sum();
            known_ocr_alnum_chars = Some(total_alnum);
        }

        let active_sem = self.semantic_model;
        if let Some(siglip) = self.ensure_siglip2()? {
            let (emb, zs_tags) = siglip.analyze_image(img, known_ocr_alnum_chars)?;
            embedding = Some(emb);
            siglip_tags = zs_tags;
            semantic_model_id = Some(active_sem.as_str().to_string());
        }

        Ok(ImageAiAnalysis {
            rating,
            tagger_model_id,
            caformer_tags,
            siglip_tags,
            semantic_model_id,
            embedding,
            ocr_lines,
            active_provider: self.active_provider.clone(),
        })
    }
}
