use crate::ai::build_ort_session;
use anyhow::{anyhow, Context, Result};
use image::{imageops::FilterType, DynamicImage, GenericImageView, GrayImage, Luma};
use imageproc::contours::find_contours;
use ndarray::Array4;
use ort::{session::Session, value::Tensor};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub fn sort_ocr_boxes_reading_order(boxes: &mut Vec<(u32, u32, u32, u32)>) {
    if boxes.len() <= 1 {
        return;
    }
    // Pass 1: strict total-order sort by top Y, then left X
    boxes.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| a.3.cmp(&b.3))
            .then_with(|| a.2.cmp(&b.2))
    });

    // Pass 2: sequential line clustering, then strict total-order X sort within each line
    let mut lines: Vec<(u32, u32, Vec<(u32, u32, u32, u32)>)> = Vec::new();
    for b in boxes.drain(..) {
        if let Some((anchor_y, line_h, items)) = lines.last_mut() {
            let line_tol = ((*line_h).min(b.3) / 2).max(8);
            if b.1.abs_diff(*anchor_y) <= line_tol {
                *line_h = (*line_h).min(b.3);
                items.push(b);
                continue;
            }
        }
        lines.push((b.1, b.3, vec![b]));
    }

    for (_, _, mut items) in lines {
        items.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        boxes.extend(items);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrLineResult {
    pub text: String,
    pub confidence: f32,
    pub bbox: Vec<[f32; 2]>,
}

pub struct PpOcrEngine {
    det_session: Session,
    rec_session: Session,
    dictionary: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct PaddleInferenceYml {
    #[serde(rename = "PostProcess")]
    post_process: Option<PaddlePostProcess>,
}

#[derive(Debug, Deserialize)]
struct PaddlePostProcess {
    character_dict: Option<Vec<String>>,
}

fn load_ocr_dictionary(model_dir: &Path) -> Result<Vec<String>> {
    let yml_path = model_dir.join("rec.yml");
    if yml_path.is_file() {
        let content = std::fs::read_to_string(&yml_path)?;
        if let Ok(parsed) = serde_yaml::from_str::<PaddleInferenceYml>(&content) {
            if let Some(pp) = parsed.post_process {
                if let Some(dict) = pp.character_dict {
                    if !dict.is_empty() {
                        let mut chars = dict;
                        chars.push(" ".to_string());
                        return Ok(chars);
                    }
                }
            }
        }
    }

    let txt_path = model_dir.join("dict.txt");
    if txt_path.is_file() {
        let content = std::fs::read_to_string(&txt_path)
            .with_context(|| format!("Failed to read OCR dict.txt: {}", txt_path.display()))?;
        let mut chars: Vec<String> = content.lines().map(|l| l.to_string()).collect();
        chars.push(" ".to_string());
        if chars.len() > 1 {
            return Ok(chars);
        }
    }

    Err(anyhow!(
        "No valid OCR character dictionary (rec.yml or dict.txt) found in {}",
        model_dir.display()
    ))
}

pub fn preprocess_det_image(img: &DynamicImage, max_side: u32) -> (Array4<f32>, f32, f32) {
    let (orig_w, orig_h) = img.dimensions();
    let ratio = if orig_w.max(orig_h) > max_side {
        max_side as f32 / orig_w.max(orig_h) as f32
    } else {
        1.0
    };

    let target_w = (((orig_w as f32 * ratio) / 32.0).round() as u32 * 32).max(32);
    let target_h = (((orig_h as f32 * ratio) / 32.0).round() as u32 * 32).max(32);

    let resized = img
        .resize_exact(target_w, target_h, FilterType::Triangle)
        .to_rgb8();

    let mean = [0.485f32, 0.456, 0.406];
    let std = [0.229f32, 0.224, 0.225];

    let tw = target_w as usize;
    let th = target_h as usize;
    let mut arr = Array4::<f32>::zeros((1, 3, th, tw));

    for y in 0..th {
        for x in 0..tw {
            let p = resized.get_pixel(x as u32, y as u32);
            arr[[0, 0, y, x]] = (p[0] as f32 / 255.0 - mean[0]) / std[0];
            arr[[0, 1, y, x]] = (p[1] as f32 / 255.0 - mean[1]) / std[1];
            arr[[0, 2, y, x]] = (p[2] as f32 / 255.0 - mean[2]) / std[2];
        }
    }

    let scale_x = orig_w as f32 / target_w as f32;
    let scale_y = orig_h as f32 / target_h as f32;
    (arr, scale_x, scale_y)
}

fn preprocess_rec_crop(crop: &DynamicImage) -> Array4<f32> {
    let (cw, ch) = crop.dimensions();
    let oriented = if ch > cw.saturating_mul(2) {
        crop.rotate270()
    } else {
        crop.clone()
    };
    let (ow, oh) = oriented.dimensions();
    let rec_h = 48u32;
    let ratio = ow as f32 / oh.max(1) as f32;
    let rec_w = ((rec_h as f32 * ratio).ceil() as u32).clamp(32, 640);

    let rgb = oriented
        .resize_exact(rec_w, rec_h, FilterType::Triangle)
        .to_rgb8();

    let mut arr = Array4::<f32>::zeros((1, 3, rec_h as usize, rec_w as usize));
    for y in 0..rec_h as usize {
        for x in 0..rec_w as usize {
            let p = rgb.get_pixel(x as u32, y as u32);
            arr[[0, 0, y, x]] = (p[0] as f32 / 255.0 - 0.5) / 0.5;
            arr[[0, 1, y, x]] = (p[1] as f32 / 255.0 - 0.5) / 0.5;
            arr[[0, 2, y, x]] = (p[2] as f32 / 255.0 - 0.5) / 0.5;
        }
    }
    arr
}

fn ctc_greedy_decode(
    probs: &[f32],
    time_steps: usize,
    num_classes: usize,
    dictionary: &[String],
) -> (String, f32) {
    let mut text = String::new();
    let mut conf_sum = 0.0f32;
    let mut conf_cnt = 0usize;
    let mut prev_idx = 0usize;

    for t in 0..time_steps {
        let step_slice = &probs[t * num_classes..(t + 1) * num_classes];
        let mut best_idx = 0usize;
        let mut best_val = f32::MIN;
        for (c, &val) in step_slice.iter().enumerate() {
            if val > best_val {
                best_val = val;
                best_idx = c;
            }
        }

        // Index 0 is CTC blank token in PP-OCR
        if best_idx > 0 && best_idx != prev_idx {
            let dict_pos = best_idx - 1;
            if let Some(ch) = dictionary.get(dict_pos) {
                text.push_str(ch);
            } else if dict_pos == dictionary.len() {
                text.push(' ');
            }
            let prob = if best_val > 1.001 || best_val < 0.0 {
                // Softmax normalization fallback if logits
                let max_logit = best_val;
                let denom: f32 = step_slice.iter().map(|&v| (v - max_logit).exp()).sum();
                1.0 / denom.max(1.0)
            } else {
                best_val
            };
            conf_sum += prob;
            conf_cnt += 1;
        }
        prev_idx = best_idx;
    }

    let trimmed = text.trim().to_string();
    let avg_conf = if conf_cnt > 0 {
        conf_sum / conf_cnt as f32
    } else {
        0.0
    };
    (trimmed, avg_conf)
}

impl PpOcrEngine {
    pub fn load(model_dir: &Path, prefer_gpu: bool) -> Result<(Self, String)> {
        let det_path = model_dir.join("det.onnx");
        let rec_path = model_dir.join("rec.onnx");
        let dictionary = load_ocr_dictionary(model_dir)?;

        let (det_session, provider) = build_ort_session(&det_path, prefer_gpu)?;
        let (rec_session, _) = build_ort_session(&rec_path, prefer_gpu)?;

        Ok((
            Self {
                det_session,
                rec_session,
                dictionary,
            },
            provider,
        ))
    }

    pub fn recognize(&mut self, img: &DynamicImage) -> Result<Vec<OcrLineResult>> {
        let (orig_w, orig_h) = img.dimensions();
        if orig_w < 8 || orig_h < 8 {
            return Ok(Vec::new());
        }

        let (det_input, scale_x, scale_y) = preprocess_det_image(img, 960);
        let map_h = det_input.shape()[2];
        let map_w = det_input.shape()[3];

        let det_tensor = Tensor::from_array(det_input)?;
        let det_outputs = self.det_session.run(ort::inputs![det_tensor])?;
        let (_det_shape, prob_map) = det_outputs[0].try_extract_tensor::<f32>()?;

        if prob_map.len() < map_w * map_h {
            return Ok(Vec::new());
        }

        let mut bin_mask = GrayImage::new(map_w as u32, map_h as u32);
        for y in 0..map_h {
            for x in 0..map_w {
                let p = prob_map[y * map_w + x];
                bin_mask.put_pixel(x as u32, y as u32, Luma([if p > 0.30 { 255 } else { 0 }]));
            }
        }

        let contours = find_contours::<i32>(&bin_mask);
        let mut boxes: Vec<(u32, u32, u32, u32)> = Vec::new();

        for contour in contours {
            if contour.border_type != imageproc::contours::BorderType::Outer || contour.points.len() < 4 {
                continue;
            }
            let mut min_x = i32::MAX;
            let mut min_y = i32::MAX;
            let mut max_x = i32::MIN;
            let mut max_y = i32::MIN;
            for pt in &contour.points {
                min_x = min_x.min(pt.x);
                min_y = min_y.min(pt.y);
                max_x = max_x.max(pt.x);
                max_y = max_y.max(pt.y);
            }

            let bw = (max_x - min_x).max(0) as usize;
            let bh = (max_y - min_y).max(0) as usize;
            if bw < 5 || bh < 5 {
                continue;
            }

            // Compute mean DBNet probability inside bounding box
            let mut sum_p = 0.0f32;
            let mut cnt_p = 0usize;
            for yy in (min_y.max(0) as usize)..=(max_y.min(map_h as i32 - 1) as usize) {
                for xx in (min_x.max(0) as usize)..=(max_x.min(map_w as i32 - 1) as usize) {
                    sum_p += prob_map[yy * map_w + xx];
                    cnt_p += 1;
                }
            }
            if cnt_p == 0 || (sum_p / cnt_p as f32) < 0.58 {
                continue;
            }

            // Unclip margin expansion so ascenders & German umlaut dots aren't clipped
            let pad = ((bw.min(bh) as f32) * 0.45).ceil() as i32 + 2;
            let x0 = (((min_x - pad).max(0) as f32) * scale_x).floor() as u32;
            let y0 = (((min_y - pad).max(0) as f32) * scale_y).floor() as u32;
            let x1 = ((((max_x + pad).min(map_w as i32) as f32) * scale_x).ceil() as u32).min(orig_w);
            let y1 = ((((max_y + pad).min(map_h as i32) as f32) * scale_y).ceil() as u32).min(orig_h);

            if x1 > x0 + 12 && y1 > y0 + 12 {
                boxes.push((x0, y0, x1 - x0, y1 - y0));
            }
        }

        // Sort reading order: top-to-bottom line clustering, then left-to-right (strict total order)
        sort_ocr_boxes_reading_order(&mut boxes);

        let mut raw_candidates: Vec<(OcrLineResult, usize)> = Vec::new();
        for (bx, by, bw, bh) in boxes.into_iter().take(64) {
            let crop = img.crop_imm(bx, by, bw, bh);
            let rec_arr = preprocess_rec_crop(&crop);
            let rec_tensor = Tensor::from_array(rec_arr)?;
            let rec_out = self.rec_session.run(ort::inputs![rec_tensor])?;
            let (rec_shape, rec_probs) = rec_out[0].try_extract_tensor::<f32>()?;

            if rec_shape.len() == 3 {
                let time_steps = rec_shape[1] as usize;
                let num_classes = rec_shape[2] as usize;
                let (decoded, conf) =
                    ctc_greedy_decode(rec_probs, time_steps, num_classes, &self.dictionary);

                let alnum_count = decoded.chars().filter(|c| c.is_alphanumeric()).count();
                if alnum_count == 0 {
                    continue;
                }

                // Stricter thresholds for short strings to suppress single-letter hallucinations on anime hair/lineart
                let min_conf = match alnum_count {
                    1 => 0.94,
                    2 => 0.84,
                    _ => 0.72,
                };

                if conf >= min_conf {
                    let x0 = bx as f32;
                    let y0 = by as f32;
                    let x1 = (bx + bw) as f32;
                    let y1 = (by + bh) as f32;
                    raw_candidates.push((
                        OcrLineResult {
                            text: decoded,
                            confidence: conf,
                            bbox: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
                        },
                        alnum_count,
                    ));
                }
            }
        }

        // Only keep 1-character detections if the image actually contains real multi-character text lines
        let multi_char_lines = raw_candidates.iter().filter(|(_, n)| *n >= 3).count();
        let results: Vec<OcrLineResult> = raw_candidates
            .into_iter()
            .filter(|(_, alnum_len)| *alnum_len >= 2 || multi_char_lines >= 2)
            .map(|(line, _)| line)
            .collect();

        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    #[test]
    fn test_det_preprocess_multiple_of_32() {
        let img = DynamicImage::ImageRgba8(RgbaImage::new(1234, 777));
        let (arr, sx, sy) = preprocess_det_image(&img, 960);
        assert_eq!(arr.shape()[2] % 32, 0);
        assert_eq!(arr.shape()[3] % 32, 0);
        assert!(sx > 1.0 && sy > 1.0);
    }

    #[test]
    fn test_ctc_greedy_decode_umlauts() {
        let dict = vec![
            "M".into(),
            "ä".into(),
            "d".into(),
            "c".into(),
            "h".into(),
            "e".into(),
            "n".into(),
        ];
        // Sequence: blank(0), M(1), M(1), ä(2), blank(0), d(3) -> "Mäd"
        let num_classes = 8;
        let steps = [0usize, 1, 1, 2, 0, 3];
        let mut probs = vec![0.01f32; steps.len() * num_classes];
        for (t, &cls) in steps.iter().enumerate() {
            probs[t * num_classes + cls] = 0.94;
        }
        let (txt, conf) = ctc_greedy_decode(&probs, steps.len(), num_classes, &dict);
        assert_eq!(txt, "Mäd");
        assert!(conf > 0.90);
    }

    #[test]
    fn test_ocr_box_reading_order_never_panics_on_many_staggered_boxes() {
        // 80 staggered boxes where |y_i - y_{i+1}| = 4 <= tol(10), which formed cycles
        // and panicked Rust's driftsort under the old epsilon comparator
        let mut boxes: Vec<(u32, u32, u32, u32)> = (0..80u32)
            .map(|i| (((i * 73) % 400), i * 4, 50, 20))
            .collect();
        sort_ocr_boxes_reading_order(&mut boxes);
        assert_eq!(boxes.len(), 80);
    }
}
