use crate::ai::{
    build_ort_session,
    concepts::{
        build_all_concept_specs, save_cached_concepts, try_load_cached_concepts, CompiledConcept,
    },
    model_manager::ModelId,
};
use crate::db::{vector_index::l2_normalize, TAG_STORE_FLOOR};
use anyhow::{anyhow, Result};
use half::f16;
use image::{imageops::FilterType, DynamicImage};
use ndarray::{Array2, Array4};
use ort::{session::Session, value::Tensor};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokenizers::Tokenizer;

pub const SIGLIP2_DEFAULT_IMAGE_SIZE: u32 = 384;
pub const SIGLIP2_MAX_TOKENS: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZeroShotPrediction {
    pub name: String,
    pub category: String,
    pub confidence: f32,
}

pub struct Siglip2Engine {
    model_id: ModelId,
    image_size: u32,
    vision_session: Option<Session>,
    text_session: Session,
    tokenizer: Tokenizer,
    pad_token_id: i64,
    eos_token_id: Option<i64>,
    text_expects_mask: bool,
    concept_bank: Vec<CompiledConcept>,
    concepts_loaded: bool,
}

pub fn preprocess_siglip2_image(img: &DynamicImage, image_size: u32) -> Array4<f32> {
    let rgb = img
        .resize_exact(image_size, image_size, FilterType::Triangle)
        .to_rgb8();
    let sz = image_size as usize;
    let mut arr = Array4::<f32>::zeros((1, 3, sz, sz));
    for y in 0..sz {
        for x in 0..sz {
            let p = rgb.get_pixel(x as u32, y as u32);
            arr[[0, 0, y, x]] = (p[0] as f32 / 255.0 - 0.5) / 0.5;
            arr[[0, 1, y, x]] = (p[1] as f32 / 255.0 - 0.5) / 0.5;
            arr[[0, 2, y, x]] = (p[2] as f32 / 255.0 - 0.5) / 0.5;
        }
    }
    arr
}

/// Strictly lowercases text and pads/truncates to fixed length = 64 tokens per SigLIP 2 training spec
pub fn prepare_siglip2_tokens(
    tokenizer: &Tokenizer,
    raw_text: &str,
    pad_id: i64,
    eos_id: Option<i64>,
) -> Result<(Array2<i64>, Array2<i64>)> {
    let lowered = raw_text.trim().to_lowercase();
    let enc = tokenizer
        .encode(lowered, true)
        .map_err(|e| anyhow!("SigLIP 2 tokenization failed: {e}"))?;

    let mut ids: Vec<i64> = enc.get_ids().iter().map(|&id| id as i64).collect();
    if let Some(eos) = eos_id {
        if ids.last().copied() != Some(eos) {
            if ids.len() >= SIGLIP2_MAX_TOKENS {
                ids.truncate(SIGLIP2_MAX_TOKENS - 1);
            }
            ids.push(eos);
        }
    }
    if ids.len() > SIGLIP2_MAX_TOKENS {
        ids.truncate(SIGLIP2_MAX_TOKENS);
    }

    let mut id_arr = Array2::<i64>::from_elem((1, SIGLIP2_MAX_TOKENS), pad_id);
    let mut mask_arr = Array2::<i64>::zeros((1, SIGLIP2_MAX_TOKENS));

    for (i, &tok) in ids.iter().enumerate() {
        id_arr[[0, i]] = tok;
        mask_arr[[0, i]] = 1;
    }

    Ok((id_arr, mask_arr))
}

fn pool_and_normalize_2d_or_3d(shape: &[i64], data: &[f32]) -> Option<Vec<f32>> {
    if shape.len() == 2 && shape[0] == 1 && shape[1] >= 256 {
        let mut v = data.to_vec();
        l2_normalize(&mut v);
        return Some(v);
    }
    if shape.len() == 3 && shape[0] == 1 {
        let seq = shape[1] as usize;
        let dim = shape[2] as usize;
        if dim >= 256 && data.len() >= seq * dim {
            let mut pooled = vec![0.0f32; dim];
            for s in 0..seq {
                let row = &data[s * dim..(s + 1) * dim];
                for d in 0..dim {
                    pooled[d] += row[d];
                }
            }
            if seq > 0 {
                for v in &mut pooled {
                    *v /= seq as f32;
                }
            }
            l2_normalize(&mut pooled);
            return Some(pooled);
        }
    }
    None
}

fn extract_pooled_l2_embedding(outputs: &ort::session::SessionOutputs<'_>) -> Result<Vec<f32>> {
    // 1. Prefer dedicated 2D embedding output (pooler_output / image_embeds / text_embeds) in f32 or f16
    for idx in (0..outputs.len()).rev() {
        if let Ok((shape, slice)) = outputs[idx].try_extract_tensor::<f32>() {
            if shape.len() == 2 && shape[0] == 1 && shape[1] >= 256 {
                let mut v = slice.to_vec();
                l2_normalize(&mut v);
                return Ok(v);
            }
        }
        if let Ok((shape, slice)) = outputs[idx].try_extract_tensor::<f16>() {
            if shape.len() == 2 && shape[0] == 1 && shape[1] >= 256 {
                let mut v: Vec<f32> = slice.iter().map(|x| x.to_f32()).collect();
                l2_normalize(&mut v);
                return Ok(v);
            }
        }
    }

    // 2. Fallback: mean-pool 3D sequence output [1, seq_len, hidden_dim] in f32 or f16
    for idx in 0..outputs.len() {
        if let Ok((shape, slice)) = outputs[idx].try_extract_tensor::<f32>() {
            if let Some(v) = pool_and_normalize_2d_or_3d(shape, slice) {
                return Ok(v);
            }
        }
        if let Ok((shape, slice)) = outputs[idx].try_extract_tensor::<f16>() {
            let f32_data: Vec<f32> = slice.iter().map(|x| x.to_f32()).collect();
            if let Some(v) = pool_and_normalize_2d_or_3d(shape, &f32_data) {
                return Ok(v);
            }
        }
    }

    let mut desc = Vec::new();
    for idx in 0..outputs.len() {
        if let Ok((shape, _)) = outputs[idx].try_extract_tensor::<f32>() {
            desc.push(format!("#{idx}: f32 {:?}", &**shape));
        } else if let Ok((shape, _)) = outputs[idx].try_extract_tensor::<f16>() {
            desc.push(format!("#{idx}: f16 {:?}", &**shape));
        } else {
            desc.push(format!("#{idx}: non-float tensor"));
        }
    }

    Err(anyhow!(
        "Unexpected SigLIP 2 output tensor shapes: {}",
        desc.join(", ")
    ))
}

impl Siglip2Engine {
    /// Fast text-only loader for `Meaning` search & background preloading:
    /// loads ONLY `tokenizer.json` and `text_model[_fp16].onnx`, skipping the heavy
    /// `vision_model` session and zero-shot concept bank until image analysis is actually needed.
    pub fn load_text_only(
        model_id: ModelId,
        model_dir: &Path,
        prefer_gpu: bool,
    ) -> Result<(Self, String)> {
        let text_path = if model_dir.join("text_model_fp16.onnx").is_file() {
            model_dir.join("text_model_fp16.onnx")
        } else {
            model_dir.join("text_model.onnx")
        };

        let tok_path = model_dir.join("tokenizer.json");
        let mut tokenizer = Tokenizer::from_file(&tok_path)
            .map_err(|e| anyhow!("Failed to load SigLIP 2 tokenizer.json: {e}"))?;
        let _ = tokenizer.with_padding(None);
        let _ = tokenizer.with_truncation(None);

        let pad_token_id = tokenizer
            .token_to_id("<pad>")
            .or_else(|| tokenizer.token_to_id("<unk>"))
            .unwrap_or(0) as i64;
        let eos_token_id = tokenizer
            .token_to_id("<eos>")
            .or_else(|| tokenizer.token_to_id("</s>"))
            .map(|v| v as i64);

        let (text_session, provider) = build_ort_session(&text_path, prefer_gpu)?;
        let text_expects_mask = text_session.inputs().len() >= 2;
        let image_size = model_id
            .siglip_image_size()
            .unwrap_or(SIGLIP2_DEFAULT_IMAGE_SIZE);

        let engine = Self {
            model_id,
            image_size,
            vision_session: None,
            text_session,
            tokenizer,
            pad_token_id,
            eos_token_id,
            text_expects_mask,
            concept_bank: Vec::new(),
            concepts_loaded: false,
        };

        Ok((engine, provider))
    }

    pub fn ensure_vision(&mut self, model_dir: &Path, prefer_gpu: bool) -> Result<Option<String>> {
        if self.vision_session.is_some() {
            return Ok(None);
        }
        let vision_path = if model_dir.join("vision_model_fp16.onnx").is_file() {
            model_dir.join("vision_model_fp16.onnx")
        } else {
            model_dir.join("vision_model.onnx")
        };
        let (vision_session, provider) = build_ort_session(&vision_path, prefer_gpu)?;
        self.vision_session = Some(vision_session);
        Ok(Some(provider))
    }

    pub fn ensure_concepts(
        &mut self,
        concept_cache_dir: &Path,
        custom_concepts_text: &str,
    ) -> Result<()> {
        if !self.concepts_loaded {
            self.rebuild_concepts(concept_cache_dir, custom_concepts_text)?;
        }
        Ok(())
    }

    pub fn has_vision(&self) -> bool {
        self.vision_session.is_some()
    }

    pub fn load(
        model_id: ModelId,
        model_dir: &Path,
        concept_cache_dir: &Path,
        custom_concepts_text: &str,
        prefer_gpu: bool,
    ) -> Result<(Self, String)> {
        let (mut engine, mut provider) = Self::load_text_only(model_id, model_dir, prefer_gpu)?;
        if let Some(vis_prov) = engine.ensure_vision(model_dir, prefer_gpu)? {
            provider = vis_prov;
        }
        engine.rebuild_concepts(concept_cache_dir, custom_concepts_text)?;
        Ok((engine, provider))
    }

    pub fn model_id(&self) -> ModelId {
        self.model_id
    }

    /// Loads precomputed text vectors for the built-in + custom concept bank from disk in < 1 ms,
    /// or encodes and atomically caches them on disk when the model or custom_tags.txt changes.
    pub fn rebuild_concepts(
        &mut self,
        concept_cache_dir: &Path,
        custom_concepts_text: &str,
    ) -> Result<usize> {
        let specs = build_all_concept_specs(custom_concepts_text);
        let mid = self.model_id.as_str();

        if let Some(cached) = try_load_cached_concepts(concept_cache_dir, mid, &specs) {
            self.concept_bank = cached;
            self.concepts_loaded = true;
            return Ok(self.concept_bank.len());
        }

        let mut compiled = Vec::with_capacity(specs.len());
        for spec in &specs {
            let emb = self.encode_text(&spec.prompt)?;
            compiled.push(CompiledConcept {
                tag: spec.tag.clone(),
                category: spec.category.clone(),
                is_custom: spec.is_custom,
                min_ocr_chars: spec.min_ocr_chars,
                embedding: emb,
            });
        }

        let _ = save_cached_concepts(concept_cache_dir, mid, &specs, &compiled);
        self.concept_bank = compiled;
        self.concepts_loaded = true;
        Ok(self.concept_bank.len())
    }

    pub fn encode_text(&mut self, query: &str) -> Result<Vec<f32>> {
        let (ids, mask) = prepare_siglip2_tokens(
            &self.tokenizer,
            query,
            self.pad_token_id,
            self.eos_token_id,
        )?;

        let id_tensor = Tensor::from_array(ids)?;
        let outputs = if self.text_expects_mask {
            let mask_tensor = Tensor::from_array(mask)?;
            self.text_session
                .run(ort::inputs![id_tensor, mask_tensor])?
        } else {
            self.text_session.run(ort::inputs![id_tensor])?
        };

        extract_pooled_l2_embedding(&outputs)
    }

    pub fn encode_image(&mut self, img: &DynamicImage) -> Result<Vec<f32>> {
        let vision = self
            .vision_session
            .as_mut()
            .ok_or_else(|| anyhow!("SigLIP 2 vision encoder is not loaded"))?;
        let pixels = preprocess_siglip2_image(img, self.image_size);
        let pix_tensor = Tensor::from_array(pixels)?;
        let outputs = vision.run(ort::inputs![pix_tensor])?;
        extract_pooled_l2_embedding(&outputs)
    }

    pub fn analyze_image(
        &mut self,
        img: &DynamicImage,
        known_ocr_alnum_chars: Option<usize>,
    ) -> Result<(Vec<f32>, Vec<ZeroShotPrediction>)> {
        let img_emb = self.encode_image(img)?;

        let mut raw_hits: Vec<(&CompiledConcept, f32, f32)> = Vec::new();
        let mut best_cos = f32::NEG_INFINITY;

        for item in &self.concept_bank {
            if item.embedding.len() != img_emb.len() {
                continue;
            }
            // OCR text gate: suppress UI/screenshot/caption concepts when PP-OCR confirmed little/no text
            if let Some(ocr_chars) = known_ocr_alnum_chars {
                if item.min_ocr_chars > 0 && ocr_chars < item.min_ocr_chars {
                    continue;
                }
            }

            let cos: f32 = img_emb
                .iter()
                .zip(item.embedding.iter())
                .map(|(a, b)| a * b)
                .sum();
            if !cos.is_finite() {
                continue;
            }
            if cos > best_cos {
                best_cos = cos;
            }
            // Steep SigLIP 2 logit curve (midpoint = 0.140, scale = 58.0):
            //   cos ≈ 0.100 ->  8.9% (< 0.15 floor -> noise completely dropped)
            //   cos ≈ 0.128 -> 33.3% (Uncertain general >= 0.25)
            //   cos ≈ 0.140 -> 50.0% (Searchable general >= 0.50)
            //   cos ≈ 0.160 -> 76.1% (Searchable character >= 0.75, e.g. Pepe / Wojak)
            //   cos ≈ 0.185 -> 93.1% (Strong hit)
            let calibrated = (1.0 / (1.0 + (-((cos - 0.140) * 58.0)).exp())).clamp(0.0, 0.99);
            if calibrated >= TAG_STORE_FLOOR {
                raw_hits.push((item, cos, calibrated));
            }
        }

        // Prune weak tail concepts relative to the strongest visual match so pure anime portraits stay clean
        let mut scored: Vec<ZeroShotPrediction> = raw_hits
            .into_iter()
            .filter_map(|(item, cos, calibrated)| {
                let max_drop = if item.is_custom { 0.075 } else { 0.055 };
                if cos >= best_cos - max_drop {
                    Some(ZeroShotPrediction {
                        name: item.tag.clone(),
                        category: item.category.clone(),
                        confidence: calibrated,
                    })
                } else {
                    None
                }
            })
            .collect();

        scored.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
        scored.truncate(12);

        Ok((img_emb, scored))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    #[test]
    fn test_siglip2_preprocess_384_and_512_range() {
        let img = DynamicImage::ImageRgba8(RgbaImage::new(500, 300));
        let tensor_384 = preprocess_siglip2_image(&img, 384);
        assert_eq!(tensor_384.shape(), &[1, 3, 384, 384]);
        assert!((tensor_384[[0, 0, 0, 0]] - (-1.0)).abs() < 1e-5);

        let tensor_512 = preprocess_siglip2_image(&img, 512);
        assert_eq!(tensor_512.shape(), &[1, 3, 512, 512]);
    }
}
