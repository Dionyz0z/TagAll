use crate::ai::build_ort_session;
use crate::db::normalize_tag_name;
use anyhow::{anyhow, Context, Result};
use image::{imageops::FilterType, DynamicImage, GenericImageView, Rgb, RgbImage};
use ndarray::Array4;
use ort::{session::Session, value::Tensor};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone)]
struct TagVocabItem {
    name: String,
    category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaformerPrediction {
    pub name: String,
    pub category: String,
    pub confidence: f32,
    pub status: String, // searchable_suggestion | uncertain_idea
}

#[derive(Debug, Clone)]
pub struct CaformerOutput {
    pub rating: String,
    pub tags: Vec<CaformerPrediction>,
}

#[derive(Debug, Deserialize)]
struct PreprocessConfig {
    #[serde(default = "default_size")]
    input_size: Vec<usize>,
    #[serde(default = "default_mean")]
    mean: [f32; 3],
    #[serde(default = "default_std")]
    std: [f32; 3],
}

fn default_size() -> Vec<usize> {
    vec![3, 384, 384]
}
fn default_mean() -> [f32; 3] {
    [0.485, 0.456, 0.406]
}
fn default_std() -> [f32; 3] {
    [0.229, 0.224, 0.225]
}

pub struct CaformerTagger {
    session: Session,
    vocab: Vec<TagVocabItem>,
    target_size: u32,
    mean: [f32; 3],
    std: [f32; 3],
}

fn map_danbooru_category(raw: &str) -> String {
    match raw.trim() {
        "0" | "general" => "general".to_string(),
        "1" | "artist" => "artist".to_string(),
        "3" | "copyright" => "copyright".to_string(),
        "4" | "character" => "character".to_string(),
        "5" | "meta" => "meta".to_string(),
        "9" | "rating" => "rating".to_string(),
        other if !other.is_empty() => other.to_lowercase(),
        _ => "general".to_string(),
    }
}

fn load_selected_tags_csv(csv_path: &Path) -> Result<Vec<TagVocabItem>> {
    let mut rdr = csv::Reader::from_path(csv_path)
        .with_context(|| format!("Konnte selected_tags.csv nicht lesen: {}", csv_path.display()))?;
    let headers = rdr.headers()?.clone();

    let name_idx = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case("name") || h.eq_ignore_ascii_case("tag"))
        .unwrap_or(1);
    let cat_idx = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case("category"))
        .unwrap_or(2);

    let mut vocab = Vec::with_capacity(13000);
    for result in rdr.records() {
        let rec = result?;
        let raw_name = rec.get(name_idx).unwrap_or("").trim();
        let raw_cat = rec.get(cat_idx).unwrap_or("0").trim();
        vocab.push(TagVocabItem {
            name: normalize_tag_name(raw_name),
            category: map_danbooru_category(raw_cat),
        });
    }

    if vocab.is_empty() {
        return Err(anyhow!("selected_tags.csv enthält keine Tags"));
    }
    Ok(vocab)
}

pub fn preprocess_caformer_image(
    img: &DynamicImage,
    target_size: u32,
    mean: [f32; 3],
    std: [f32; 3],
) -> Array4<f32> {
    let (w, h) = img.dimensions();
    let scale = (target_size as f32 / w.max(h).max(1) as f32).min(10.0);
    let new_w = ((w as f32 * scale).round() as u32).clamp(1, target_size);
    let new_h = ((h as f32 * scale).round() as u32).clamp(1, target_size);

    // Composite alpha onto white (standard Danbooru/WDTagger training background) and pad centered
    let rgba = img.resize_exact(new_w, new_h, FilterType::Lanczos3).to_rgba8();
    let mut canvas = RgbImage::from_pixel(target_size, target_size, Rgb([255, 255, 255]));
    let offset_x = (target_size - new_w) / 2;
    let offset_y = (target_size - new_h) / 2;

    for (x, y, px) in rgba.enumerate_pixels() {
        let a = px[3] as f32 / 255.0;
        let r = (px[0] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        let g = (px[1] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        let b = (px[2] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        canvas.put_pixel(offset_x + x, offset_y + y, Rgb([r, g, b]));
    }

    let ts = target_size as usize;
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

impl CaformerTagger {
    pub fn load(model_dir: &Path, prefer_gpu: bool) -> Result<(Self, String)> {
        let onnx_path = model_dir.join("model.onnx");
        let csv_path = model_dir.join("selected_tags.csv");
        let prep_path = model_dir.join("preprocess.json");

        let mut target_size = 384u32;
        let mut mean = default_mean();
        let mut std = default_std();

        if prep_path.is_file() {
            if let Ok(txt) = std::fs::read_to_string(&prep_path) {
                if let Ok(cfg) = serde_json::from_str::<PreprocessConfig>(&txt) {
                    if let Some(&last_dim) = cfg.input_size.last() {
                        if last_dim >= 128 && last_dim <= 1024 {
                            target_size = last_dim as u32;
                        }
                    }
                    mean = cfg.mean;
                    std = cfg.std;
                }
            }
        }

        let vocab = load_selected_tags_csv(&csv_path)?;
        let (session, provider) = build_ort_session(&onnx_path, prefer_gpu)?;

        Ok((
            Self {
                session,
                vocab,
                target_size,
                mean,
                std,
            },
            provider,
        ))
    }

    pub fn predict(&mut self, img: &DynamicImage) -> Result<CaformerOutput> {
        let input_arr = preprocess_caformer_image(img, self.target_size, self.mean, self.std);
        let input_tensor = Tensor::from_array(input_arr)?;
        let outputs = self.session.run(ort::inputs![input_tensor])?;

        let (_shape, raw_scores) = outputs[0].try_extract_tensor::<f32>()?;
        // Detect if model outputs raw logits outside [0, 1] or pre-activated sigmoid probabilities
        let needs_sigmoid = raw_scores.iter().take(64).any(|&v| v < -0.001 || v > 1.001);

        let mut best_rating = ("general".to_string(), 0.0f32);
        let mut searchable: Vec<CaformerPrediction> = Vec::new();
        let mut uncertain: Vec<CaformerPrediction> = Vec::new();

        for (idx, item) in self.vocab.iter().enumerate() {
            let Some(&raw_v) = raw_scores.get(idx) else {
                break;
            };
            let prob = if needs_sigmoid {
                1.0 / (1.0 + (-raw_v).exp())
            } else {
                raw_v
            };

            if item.category == "rating" {
                let clean_r = item.name.strip_prefix("rating:").unwrap_or(&item.name);
                if prob > best_rating.1 {
                    best_rating = (clean_r.to_string(), prob);
                }
                continue;
            }

            let high_thresh = if item.category == "character" {
                0.50
            } else {
                0.35
            };
            let low_thresh = if item.category == "character" {
                0.30
            } else {
                0.18
            };

            if prob >= high_thresh {
                searchable.push(CaformerPrediction {
                    name: item.name.clone(),
                    category: item.category.clone(),
                    confidence: prob,
                    status: "searchable_suggestion".to_string(),
                });
            } else if prob >= low_thresh {
                uncertain.push(CaformerPrediction {
                    name: item.name.clone(),
                    category: item.category.clone(),
                    confidence: prob,
                    status: "uncertain_idea".to_string(),
                });
            }
        }

        searchable.sort_by(|a, b| {
            b.confidence
                .partial_cmp(&a.confidence)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        searchable.truncate(35);

        uncertain.sort_by(|a, b| {
            b.confidence
                .partial_cmp(&a.confidence)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        uncertain.truncate(20);

        if (best_rating.0 == "explicit" || best_rating.0 == "questionable") && best_rating.1 >= 0.35
        {
            searchable.push(CaformerPrediction {
                name: "nsfw".to_string(),
                category: "rating".to_string(),
                confidence: best_rating.1,
                status: "searchable_suggestion".to_string(),
            });
        }

        let mut tags = searchable;
        tags.extend(uncertain);

        Ok(CaformerOutput {
            rating: best_rating.0,
            tags,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    #[test]
    fn test_caformer_preprocess_shape_384() {
        let img = DynamicImage::ImageRgba8(RgbaImage::new(800, 450));
        let arr = preprocess_caformer_image(&img, 384, default_mean(), default_std());
        assert_eq!(arr.shape(), &[1, 3, 384, 384]);
    }
}
