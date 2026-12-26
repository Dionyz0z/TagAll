use crate::ai::build_ort_session;
use crate::db::{vector_index::l2_normalize, TAG_STORE_FLOOR};
use anyhow::{anyhow, Result};
use half::f16;
use image::{imageops::FilterType, DynamicImage};
use ndarray::{Array2, Array4};
use ort::{session::Session, value::Tensor};
use std::path::Path;
use tokenizers::Tokenizer;

pub const SIGLIP2_IMAGE_SIZE: u32 = 384;
pub const SIGLIP2_MAX_TOKENS: usize = 64;

const ZERO_SHOT_GENERAL_CONCEPTS: &[(&str, &str)] = &[
    ("meme", "internet meme with funny caption"),
    ("reaction_image", "funny reaction face meme"),
    ("screenshot", "computer or phone screen capture"),
    ("chat_log", "messaging chat conversation screenshot"),
    ("comic", "comic strip panels with dialogue"),
    ("manga", "black and white manga page"),
    ("infographic", "diagram chart or infographic"),
    ("photograph", "real world camera photograph"),
    ("3d_render", "3d cgi rendered image"),
    ("pixel_art", "retro pixel art sprite illustration"),
    ("sketch", "hand drawn pencil or line sketch"),
    ("landscape", "scenic outdoor nature landscape"),
    ("cityscape", "urban street buildings architecture"),
    ("indoors", "indoor room interior scene"),
    ("food", "delicious meal food or drink"),
    ("cat", "cat or kitten animal"),
    ("dog", "dog or puppy animal"),
    ("vehicle", "car motorcycle train or aircraft"),
    ("sci_fi", "futuristic science fiction technology"),
    ("dark_fantasy", "dark gothic fantasy artwork"),
    ("wallpaper", "wide desktop background wallpaper"),
];

pub struct Siglip2Engine {
    vision_session: Session,
    text_session: Session,
    tokenizer: Tokenizer,
    pad_token_id: i64,
    eos_token_id: Option<i64>,
    text_expects_mask: bool,
    concept_bank: Vec<(String, Vec<f32>)>,
}

pub fn preprocess_siglip2_image(img: &DynamicImage) -> Array4<f32> {
    let rgb = img
        .resize_exact(
            SIGLIP2_IMAGE_SIZE,
            SIGLIP2_IMAGE_SIZE,
            FilterType::Triangle,
        )
        .to_rgb8();
    let sz = SIGLIP2_IMAGE_SIZE as usize;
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

    let valid_len = ids.len();
    let mut id_arr = Array2::<i64>::from_elem((1, SIGLIP2_MAX_TOKENS), pad_id);
    let mut mask_arr = Array2::<i64>::zeros((1, SIGLIP2_MAX_TOKENS));

    for (i, &tok) in ids.iter().enumerate() {
        id_arr[[0, i]] = tok;
        mask_arr[[0, i]] = 1;
    }
    let _ = valid_len;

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
    pub fn load(model_dir: &Path, prefer_gpu: bool) -> Result<(Self, String)> {
        let vision_path = if model_dir.join("vision_model_fp16.onnx").is_file() {
            model_dir.join("vision_model_fp16.onnx")
        } else {
            model_dir.join("vision_model.onnx")
        };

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

        let (vision_session, provider) = build_ort_session(&vision_path, prefer_gpu)?;
        let (text_session, _) = build_ort_session(&text_path, prefer_gpu)?;
        let text_expects_mask = text_session.inputs().len() >= 2;

        let mut engine = Self {
            vision_session,
            text_session,
            tokenizer,
            pad_token_id,
            eos_token_id,
            text_expects_mask,
            concept_bank: Vec::new(),
        };

        engine.precompute_concept_bank()?;
        Ok((engine, provider))
    }

    fn precompute_concept_bank(&mut self) -> Result<()> {
        let mut bank = Vec::with_capacity(ZERO_SHOT_GENERAL_CONCEPTS.len());
        for &(tag, desc) in ZERO_SHOT_GENERAL_CONCEPTS {
            let prompt = format!("this is a photo of {desc}.");
            let emb = self.encode_text(&prompt)?;
            bank.push((tag.to_string(), emb));
        }
        self.concept_bank = bank;
        Ok(())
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
        let pixels = preprocess_siglip2_image(img);
        let pix_tensor = Tensor::from_array(pixels)?;
        let outputs = self.vision_session.run(ort::inputs![pix_tensor])?;
        extract_pooled_l2_embedding(&outputs)
    }

    pub fn analyze_image(&mut self, img: &DynamicImage) -> Result<(Vec<f32>, Vec<(String, f32)>)> {
        let img_emb = self.encode_image(img)?;
        let mut scored: Vec<(String, f32)> = self
            .concept_bank
            .iter()
            .filter_map(|(tag, txt_emb)| {
                if txt_emb.len() != img_emb.len() {
                    return None;
                }
                let cos: f32 = img_emb.iter().zip(txt_emb.iter()).map(|(a, b)| a * b).sum();
                if !cos.is_finite() {
                    return None;
                }
                // Map typical SigLIP2 cosine range (~0.08 .. 0.28) to calibrated confidence [0..1]
                let calibrated = (1.0 / (1.0 + (-((cos - 0.12) * 18.0)).exp())).clamp(0.0, 0.99);
                if calibrated >= TAG_STORE_FLOOR {
                    Some((tag.clone(), calibrated))
                } else {
                    None
                }
            })
            .collect();

        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        scored.truncate(8);

        Ok((img_emb, scored))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    #[test]
    fn test_siglip2_preprocess_384_and_range() {
        let img = DynamicImage::ImageRgba8(RgbaImage::new(500, 300));
        let tensor = preprocess_siglip2_image(&img);
        assert_eq!(tensor.shape(), &[1, 3, 384, 384]);
        // Zero pixel -> (0 - 0.5)/0.5 = -1.0
        assert!((tensor[[0, 0, 0, 0]] - (-1.0)).abs() < 1e-5);
    }
}
