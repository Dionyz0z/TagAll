use crate::ai::{build_ort_session, model_manager::ModelId};
use crate::db::TAG_STORE_FLOOR;
use anyhow::{anyhow, Context, Result};
use half::f16;
use image::{imageops::FilterType, DynamicImage, GenericImageView, Rgb, RgbImage};
use ndarray::Array4;
use ort::{session::Session, value::Tensor};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct TagVocabItem {
    pub name: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaformerPrediction {
    pub name: String,
    pub category: String,
    pub confidence: f32,
}

#[derive(Debug, Clone)]
pub struct CaformerOutput {
    pub rating: String,
    pub tags: Vec<CaformerPrediction>,
}

#[derive(Debug, Deserialize)]
struct PreprocessConfig {
    #[serde(default)]
    input_size: Vec<usize>,
    mean: Option<[f32; 3]>,
    std: Option<[f32; 3]>,
}

fn imagenet_mean() -> [f32; 3] {
    [0.485, 0.456, 0.406]
}
fn imagenet_std() -> [f32; 3] {
    [0.229, 0.224, 0.225]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TaggerInputFormat {
    /// Standard PyTorch/ONNX `[1, 3, H, W]` RGB normalized via `(px / 255.0 - mean) / std`
    NchwRgbNormalized {
        mean: [f32; 3],
        std: [f32; 3],
        pad_rgb: [u8; 3],
    },
    /// SmilingWolf WD v3 `[1, H, W, 3]` BGR float32 in `[0.0, 255.0]` padded on white
    NhwcBgrRaw255 { pad_rgb: [u8; 3] },
}

pub struct CaformerTagger {
    model_id: ModelId,
    session: Session,
    vocab: Vec<TagVocabItem>,
    target_size: u32,
    input_format: TaggerInputFormat,
}

pub fn map_tagger_category(raw: &str, model_id: ModelId) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "0" | "general" => "general".to_string(),
        "1" => {
            if model_id == ModelId::PixaiTaggerV1 {
                "style".to_string()
            } else {
                "artist".to_string()
            }
        }
        "artist" => "artist".to_string(),
        "2" | "style" => "style".to_string(),
        "3" | "copyright" | "series" | "ip" => "copyright".to_string(),
        "4" | "character" | "characters" => "character".to_string(),
        "5" | "meta" | "year" | "6" | "7" => "meta".to_string(),
        "9" | "rating" | "ratings" => "rating".to_string(),
        other if !other.is_empty() => other.to_string(),
        _ => "general".to_string(),
    }
}

pub fn normalize_rating_label(raw: &str) -> &'static str {
    let stripped = raw
        .trim()
        .to_ascii_lowercase();
    let tail = stripped
        .strip_prefix("rating:")
        .or_else(|| stripped.strip_prefix("rating_"))
        .unwrap_or(&stripped);
    match tail {
        "e" | "explicit" | "nsfw" => "explicit",
        "q" | "questionable" => "questionable",
        "s" | "sensitive" => "sensitive",
        "g" | "general" | "safe" | "sfw" => "general",
        _ => "general",
    }
}

fn load_selected_tags_csv(csv_path: &Path, model_id: ModelId) -> Result<Vec<TagVocabItem>> {
    let mut rdr = csv::Reader::from_path(csv_path)
        .with_context(|| format!("Failed to read selected_tags.csv: {}", csv_path.display()))?;
    let headers = rdr.headers()?.clone();

    let name_idx = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case("name") || h.eq_ignore_ascii_case("tag"))
        .unwrap_or(1);
    let cat_idx = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case("category"))
        .unwrap_or(2);

    let mut vocab = Vec::with_capacity(32000);
    for result in rdr.records() {
        let rec = result?;
        let raw_name = rec.get(name_idx).unwrap_or("").trim();
        let raw_cat = rec.get(cat_idx).unwrap_or("0").trim();
        vocab.push(TagVocabItem {
            name: raw_name.to_lowercase().replace(' ', "_"),
            category: map_tagger_category(raw_cat, model_id),
        });
    }

    if vocab.is_empty() {
        return Err(anyhow!("selected_tags.csv contains no tags"));
    }
    Ok(vocab)
}

pub fn parse_camie_metadata_json(json_txt: &str, model_id: ModelId) -> Result<Vec<TagVocabItem>> {
    let root: Value =
        serde_json::from_str(json_txt).context("Failed to parse tagger metadata JSON")?;

    let mapping_node = root
        .pointer("/dataset_info/tag_mapping")
        .or_else(|| root.get("tag_mapping"))
        .unwrap_or(&root);

    // Format A: Camie Tagger v2 (`idx_to_tag` + optional `tag_to_category`)
    if let Some(idx_to_tag) = mapping_node.get("idx_to_tag").and_then(Value::as_object) {
        let tag_to_cat = mapping_node
            .get("tag_to_category")
            .and_then(Value::as_object);

        let mut max_idx = 0usize;
        let mut pairs: Vec<(usize, String, String)> = Vec::with_capacity(idx_to_tag.len());
        for (k, v) in idx_to_tag {
            let idx: usize = k
                .parse()
                .with_context(|| format!("Non-numeric idx_to_tag key: {k}"))?;
            let raw_tag = v.as_str().unwrap_or("").trim();
            let raw_cat = tag_to_cat
                .and_then(|m| m.get(raw_tag))
                .and_then(Value::as_str)
                .unwrap_or(if raw_tag.starts_with("rating_") || raw_tag.starts_with("rating:") {
                    "rating"
                } else {
                    "general"
                });
            if idx > max_idx {
                max_idx = idx;
            }
            pairs.push((
                idx,
                raw_tag.to_lowercase().replace(' ', "_"),
                map_tagger_category(raw_cat, model_id),
            ));
        }

        if pairs.is_empty() {
            return Err(anyhow!("idx_to_tag in metadata JSON is empty"));
        }

        let mut vocab = vec![
            TagVocabItem {
                name: String::new(),
                category: "general".to_string(),
            };
            max_idx + 1
        ];
        for (idx, name, category) in pairs {
            vocab[idx] = TagVocabItem { name, category };
        }
        return Ok(vocab);
    }

    // Format B: Array of tag objects `tags: [{ "id": 0, "name": "1girl", "category": "general" }, ...]`
    if let Some(tags_arr) = root.get("tags").and_then(Value::as_array) {
        let mut vocab = Vec::with_capacity(tags_arr.len());
        for entry in tags_arr {
            if let Some(s) = entry.as_str() {
                vocab.push(TagVocabItem {
                    name: s.trim().to_lowercase().replace(' ', "_"),
                    category: "general".to_string(),
                });
            } else if let Some(obj) = entry.as_object() {
                let raw_name = obj
                    .get("name")
                    .or_else(|| obj.get("tag"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let raw_cat = match obj.get("category") {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Number(n)) => n.to_string(),
                    _ => "general".to_string(),
                };
                vocab.push(TagVocabItem {
                    name: raw_name.to_lowercase().replace(' ', "_"),
                    category: map_tagger_category(&raw_cat, model_id),
                });
            }
        }
        if !vocab.is_empty() {
            return Ok(vocab);
        }
    }

    Err(anyhow!(
        "Unrecognized tagger metadata JSON schema (expected idx_to_tag or tags array)"
    ))
}

fn load_tagger_vocab(model_dir: &Path, model_id: ModelId) -> Result<Vec<TagVocabItem>> {
    let csv_path = model_dir.join("selected_tags.csv");
    if csv_path.is_file() {
        return load_selected_tags_csv(&csv_path, model_id);
    }

    for json_name in [
        "camie-tagger-v2-metadata.json",
        "metadata.json",
        "tags_v1.0.json",
        "tags.json",
    ] {
        let p = model_dir.join(json_name);
        if p.is_file() {
            let txt = std::fs::read_to_string(&p)
                .with_context(|| format!("Failed to read {}", p.display()))?;
            return parse_camie_metadata_json(&txt, model_id);
        }
    }

    Err(anyhow!(
        "No tag vocabulary file (selected_tags.csv or metadata.json) found in {}",
        model_dir.display()
    ))
}

fn resolve_tagger_onnx_path(model_dir: &Path) -> Result<std::path::PathBuf> {
    for candidate in [
        "model_fp16_mha.onnx",
        "wd-eva02-large-tagger-v3-fp16.onnx",
        "model_fp16.onnx",
        "model.onnx",
        "camie-tagger-v2.onnx",
    ] {
        let p = model_dir.join(candidate);
        if p.is_file() {
            return Ok(p);
        }
    }
    Err(anyhow!(
        "No ONNX weights file found in {}",
        model_dir.display()
    ))
}

fn render_letterboxed_canvas(
    img: &DynamicImage,
    target_size: u32,
    pad_rgb: [u8; 3],
) -> RgbImage {
    let (w, h) = img.dimensions();
    let scale = (target_size as f32 / w.max(h).max(1) as f32).min(10.0);
    let new_w = ((w as f32 * scale).round() as u32).clamp(1, target_size);
    let new_h = ((h as f32 * scale).round() as u32).clamp(1, target_size);

    // Composite alpha onto white (standard Danbooru/illustration foreground alpha compositing),
    // while using the model's trained letterbox border color around the resized image.
    let filter = if target_size >= 768 {
        FilterType::CatmullRom
    } else {
        FilterType::Lanczos3
    };
    let rgba = img.resize_exact(new_w, new_h, filter).to_rgba8();
    let mut canvas = RgbImage::from_pixel(target_size, target_size, Rgb(pad_rgb));
    let offset_x = (target_size - new_w) / 2;
    let offset_y = (target_size - new_h) / 2;

    for (x, y, px) in rgba.enumerate_pixels() {
        let a = px[3] as f32 / 255.0;
        let r = (px[0] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        let g = (px[1] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        let b = (px[2] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        canvas.put_pixel(offset_x + x, offset_y + y, Rgb([r, g, b]));
    }
    canvas
}

pub fn preprocess_caformer_image(
    img: &DynamicImage,
    target_size: u32,
    mean: [f32; 3],
    std: [f32; 3],
) -> Array4<f32> {
    preprocess_tagger_image(
        img,
        target_size,
        TaggerInputFormat::NchwRgbNormalized {
            mean,
            std,
            pad_rgb: [255, 255, 255],
        },
    )
}

pub fn preprocess_tagger_image(
    img: &DynamicImage,
    target_size: u32,
    format: TaggerInputFormat,
) -> Array4<f32> {
    let ts = target_size as usize;
    match format {
        TaggerInputFormat::NchwRgbNormalized { mean, std, pad_rgb } => {
            let canvas = render_letterboxed_canvas(img, target_size, pad_rgb);
            let mut tensor = Array4::<f32>::zeros((1, 3, ts, ts));
            for y in 0..ts {
                for x in 0..ts {
                    let p = canvas.get_pixel(x as u32, y as u32);
                    tensor[[0, 0, y, x]] = (p[0] as f32 / 255.0 - mean[0]) / std[0];
                    tensor[[0, 1, y, x]] = (p[1] as f32 / 255.0 - mean[1]) / std[1];
                    tensor[[0, 2, y, x]] = (p[2] as f32 / 255.0 - mean[2]) / std[2];
                }
            }
            tensor
        }
        TaggerInputFormat::NhwcBgrRaw255 { pad_rgb } => {
            let canvas = render_letterboxed_canvas(img, target_size, pad_rgb);
            let mut tensor = Array4::<f32>::zeros((1, ts, ts, 3));
            for y in 0..ts {
                for x in 0..ts {
                    let p = canvas.get_pixel(x as u32, y as u32);
                    // SmilingWolf WD v3 expects BGR in [0.0, 255.0]
                    tensor[[0, y, x, 0]] = p[2] as f32;
                    tensor[[0, y, x, 1]] = p[1] as f32;
                    tensor[[0, y, x, 2]] = p[0] as f32;
                }
            }
            tensor
        }
    }
}

fn default_tagger_spec(model_id: ModelId) -> (u32, TaggerInputFormat) {
    match model_id {
        ModelId::PixaiTaggerV1 => (
            1008,
            TaggerInputFormat::NchwRgbNormalized {
                mean: [0.5, 0.5, 0.5],
                std: [0.5, 0.5, 0.5],
                pad_rgb: [0, 0, 0],
            },
        ),
        ModelId::CamieTaggerV2 => (
            512,
            TaggerInputFormat::NchwRgbNormalized {
                mean: imagenet_mean(),
                std: imagenet_std(),
                pad_rgb: [124, 116, 104],
            },
        ),
        ModelId::WdEva02LargeV3 => (
            448,
            TaggerInputFormat::NhwcBgrRaw255 {
                pad_rgb: [255, 255, 255],
            },
        ),
        _ => (
            384,
            TaggerInputFormat::NchwRgbNormalized {
                mean: imagenet_mean(),
                std: imagenet_std(),
                pad_rgb: [255, 255, 255],
            },
        ),
    }
}

fn extract_tagger_scores(
    outputs: &ort::session::SessionOutputs<'_>,
    vocab_len: usize,
) -> Result<Vec<f32>> {
    // Prefer the last output tensor whose element count matches `vocab_len`
    // (handles Camie dual-output [initial_predictions, refined_predictions] as well as single-output graphs).
    for idx in (0..outputs.len()).rev() {
        if let Ok((_shape, slice)) = outputs[idx].try_extract_tensor::<f32>() {
            if slice.len() == vocab_len {
                return Ok(slice.to_vec());
            }
        }
        if let Ok((_shape, slice)) = outputs[idx].try_extract_tensor::<f16>() {
            if slice.len() == vocab_len {
                return Ok(slice.iter().map(|v| v.to_f32()).collect());
            }
        }
    }

    // Fallback: return first float tensor even if vocab size differs slightly
    if let Ok((_shape, slice)) = outputs[0].try_extract_tensor::<f32>() {
        return Ok(slice.to_vec());
    }
    if let Ok((_shape, slice)) = outputs[0].try_extract_tensor::<f16>() {
        return Ok(slice.iter().map(|v| v.to_f32()).collect());
    }

    Err(anyhow!("Unable to extract float output scores from tagger ONNX session"))
}

impl CaformerTagger {
    pub fn load(model_id: ModelId, model_dir: &Path, prefer_gpu: bool) -> Result<(Self, String)> {
        let onnx_path = resolve_tagger_onnx_path(model_dir)?;
        let prep_path = model_dir.join("preprocess.json");

        let (mut target_size, mut input_format) = default_tagger_spec(model_id);

        if prep_path.is_file() {
            if let Ok(txt) = std::fs::read_to_string(&prep_path) {
                if let Ok(cfg) = serde_json::from_str::<PreprocessConfig>(&txt) {
                    if let Some(&last_dim) = cfg.input_size.last() {
                        if (128..=2048).contains(&last_dim) {
                            target_size = last_dim as u32;
                        }
                    }
                    let pad_rgb = match input_format {
                        TaggerInputFormat::NchwRgbNormalized { pad_rgb, .. } => pad_rgb,
                        TaggerInputFormat::NhwcBgrRaw255 { pad_rgb } => pad_rgb,
                    };
                    if let (Some(mean), Some(std)) = (cfg.mean, cfg.std) {
                        input_format = TaggerInputFormat::NchwRgbNormalized { mean, std, pad_rgb };
                    }
                }
            }
        }

        let vocab = load_tagger_vocab(model_dir, model_id)?;
        let (session, provider) = build_ort_session(&onnx_path, prefer_gpu)?;

        // Inspect actual ONNX graph input tensor dimensions so NHWC vs NCHW and resolution never mismatch
        if let Some(first_input) = session.inputs().first() {
            if let Some(shape) = first_input.dtype().tensor_shape() {
                let dims: Vec<i64> = shape.iter().copied().collect();
                if dims.len() == 4 {
                    if dims[3] == 3 && dims[1] >= 128 && dims[1] == dims[2] {
                        target_size = dims[1] as u32;
                        if !matches!(input_format, TaggerInputFormat::NhwcBgrRaw255 { .. }) {
                            input_format = TaggerInputFormat::NhwcBgrRaw255 {
                                pad_rgb: [255, 255, 255],
                            };
                        }
                    } else if dims[1] == 3 && dims[2] >= 128 && dims[2] == dims[3] {
                        target_size = dims[2] as u32;
                        if matches!(input_format, TaggerInputFormat::NhwcBgrRaw255 { .. }) {
                            input_format = TaggerInputFormat::NchwRgbNormalized {
                                mean: [0.5, 0.5, 0.5],
                                std: [0.5, 0.5, 0.5],
                                pad_rgb: [255, 255, 255],
                            };
                        }
                    }
                }
            }
        }

        Ok((
            Self {
                model_id,
                session,
                vocab,
                target_size,
                input_format,
            },
            provider,
        ))
    }

    pub fn model_id(&self) -> ModelId {
        self.model_id
    }

    pub fn predict(&mut self, img: &DynamicImage) -> Result<CaformerOutput> {
        let input_arr = preprocess_tagger_image(img, self.target_size, self.input_format);
        let input_tensor = Tensor::from_array(input_arr)?;
        let outputs = self.session.run(ort::inputs![input_tensor])?;

        let raw_scores = extract_tagger_scores(&outputs, self.vocab.len())?;
        // Detect if model outputs raw logits outside [0, 1] or pre-activated sigmoid probabilities
        let needs_sigmoid = raw_scores.iter().any(|&v| v < -0.001 || v > 1.001);

        let mut best_rating = ("general".to_string(), 0.0f32);
        let mut tags: Vec<CaformerPrediction> = Vec::new();

        for (idx, item) in self.vocab.iter().enumerate() {
            let Some(&raw_v) = raw_scores.get(idx) else {
                break;
            };
            let prob = if needs_sigmoid {
                1.0 / (1.0 + (-raw_v).exp())
            } else {
                raw_v
            };
            if !prob.is_finite() {
                continue;
            }

            if item.category == "rating" {
                let clean_r = normalize_rating_label(&item.name);
                if prob > best_rating.1 {
                    best_rating = (clean_r.to_string(), prob);
                }
                continue;
            }

            if item.name.is_empty() {
                continue;
            }
            if prob >= TAG_STORE_FLOOR {
                tags.push(CaformerPrediction {
                    name: item.name.clone(),
                    category: item.category.clone(),
                    confidence: prob,
                });
            }
        }

        tags.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
        tags.truncate(150);

        if (best_rating.0 == "explicit" || best_rating.0 == "questionable") && best_rating.1 >= 0.35
        {
            tags.push(CaformerPrediction {
                name: "nsfw".to_string(),
                category: "rating".to_string(),
                confidence: best_rating.1,
            });
        }

        Ok(CaformerOutput {
            rating: best_rating.0,
            tags,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn test_caformer_preprocess_shape_384() {
        let img = DynamicImage::ImageRgba8(RgbaImage::new(800, 450));
        let arr = preprocess_caformer_image(&img, 384, imagenet_mean(), imagenet_std());
        assert_eq!(arr.shape(), &[1, 3, 384, 384]);
    }

    #[test]
    fn test_pixai_1008_black_pad_and_wd_448_bgr_nhwc() {
        let img = DynamicImage::ImageRgba8(RgbaImage::from_pixel(200, 100, Rgba([255, 0, 0, 255])));
        let (_, pix_fmt) = default_tagger_spec(ModelId::PixaiTaggerV1);
        let pix_arr = preprocess_tagger_image(&img, 1008, pix_fmt);
        assert_eq!(pix_arr.shape(), &[1, 3, 1008, 1008]);
        // Top border (y=0, x=0) is black padded -> (0.0 - 0.5) / 0.5 == -1.0
        assert!((pix_arr[[0, 0, 0, 0]] - (-1.0)).abs() < 1e-4);
        // Center pixel is pure red (R=255 -> +1.0, G=0 -> -1.0, B=0 -> -1.0)
        assert!((pix_arr[[0, 0, 504, 504]] - 1.0).abs() < 1e-4);
        assert!((pix_arr[[0, 2, 504, 504]] - (-1.0)).abs() < 1e-4);

        let (_, wd_fmt) = default_tagger_spec(ModelId::WdEva02LargeV3);
        let wd_arr = preprocess_tagger_image(&img, 448, wd_fmt);
        assert_eq!(wd_arr.shape(), &[1, 448, 448, 3]);
        // Top border is white padded [255, 255, 255]
        assert_eq!(wd_arr[[0, 0, 0, 0]], 255.0);
        // Center pixel is pure red in BGR -> B=0.0, G=0.0, R=255.0
        assert!((wd_arr[[0, 224, 224, 0]] - 0.0).abs() < 1e-2);
        assert!((wd_arr[[0, 224, 224, 2]] - 255.0).abs() < 1e-2);
    }

    #[test]
    fn test_camie_metadata_json_and_rating_normalization() {
        let sample = r#"{
            "dataset_info": {
                "tag_mapping": {
                    "idx_to_tag": {
                        "0": "1girl",
                        "1": "hatsune_miku",
                        "2": "2024",
                        "3": "rating_explicit"
                    },
                    "tag_to_category": {
                        "1girl": "general",
                        "hatsune_miku": "character",
                        "2024": "year",
                        "rating_explicit": "rating"
                    }
                }
            }
        }"#;
        let vocab = parse_camie_metadata_json(sample, ModelId::CamieTaggerV2).unwrap();
        assert_eq!(vocab.len(), 4);
        assert_eq!(vocab[0].name, "1girl");
        assert_eq!(vocab[1].category, "character");
        assert_eq!(vocab[2].category, "meta");
        assert_eq!(vocab[3].category, "rating");
        assert_eq!(normalize_rating_label(&vocab[3].name), "explicit");
        assert_eq!(normalize_rating_label("rating:q"), "questionable");
        assert_eq!(normalize_rating_label("rating:g"), "general");
        assert_eq!(map_tagger_category("1", ModelId::PixaiTaggerV1), "style");
        assert_eq!(map_tagger_category("1", ModelId::CaformerB36), "artist");
    }
}
