use anyhow::{Context, Result};
use image::{DynamicImage, GenericImageView, RgbImage};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const SUPPORTED_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];

pub fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| SUPPORTED_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

#[derive(Debug, Clone)]
pub struct MediaMetadata {
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    pub file_size: u64,
    pub thumbnail_path: PathBuf,
    pub dominant_colors: Vec<String>,
}

pub fn compute_sha256(path: &Path) -> Result<(String, u64)> {
    let mut file = File::open(path)
        .with_context(|| format!("Datei konnte nicht gelesen werden: {}", path.display()))?;
    let file_size = file.metadata()?.len();
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let hash = format!("{:x}", hasher.finalize());
    Ok((hash, file_size))
}

/// Composites RGBA onto TagAll dark background (#18191c) so transparent PNG art looks clean in thumbnails
fn composite_on_dark(img: &DynamicImage) -> RgbImage {
    let (w, h) = img.dimensions();
    let rgba = img.to_rgba8();
    let mut out = RgbImage::new(w, h);
    let bg = [24f32, 25f32, 28f32];

    for (x, y, px) in rgba.enumerate_pixels() {
        let a = px[3] as f32 / 255.0;
        let r = (px[0] as f32 * a + bg[0] * (1.0 - a)).round() as u8;
        let g = (px[1] as f32 * a + bg[1] * (1.0 - a)).round() as u8;
        let b = (px[2] as f32 * a + bg[2] * (1.0 - a)).round() as u8;
        out.put_pixel(x, y, image::Rgb([r, g, b]));
    }
    out
}

#[inline]
fn srgb_channel_to_linear(c: f32) -> f32 {
    let v = c / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Converts sRGB [0..255] to Björn Ottosson's perceptual OkLab [L, a, b]
#[inline]
fn rgb_to_oklab(rgb: [f32; 3]) -> [f32; 3] {
    let r = srgb_channel_to_linear(rgb[0]);
    let g = srgb_channel_to_linear(rgb[1]);
    let b = srgb_channel_to_linear(rgb[2]);

    let l = (0.41222147 * r + 0.53633255 * g + 0.051445995 * b).cbrt();
    let m = (0.2119035 * r + 0.6806995 * g + 0.10739696 * b).cbrt();
    let s = (0.08830246 * r + 0.28171885 * g + 0.6299787 * b).cbrt();

    [
        0.21045426 * l + 0.7936178 * m - 0.004072047 * s,
        1.9779985 * l - 2.4285922 * m + 0.4505937 * s,
        0.025904037 * l + 0.78277177 * m - 0.80867577 * s,
    ]
}

#[inline]
fn oklab_dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    dl * dl + da * da + db * db
}

#[derive(Clone, Copy)]
struct ColorBin {
    weight: f32,
    rgb: [f32; 3],
    lab: [f32; 3],
}

/// Perceptual OkLab 3D-Histogram Density-Peak + Core-Cluster Quantization.
/// Samples crisp unblended pixels directly from the image, bins into a 32x32x32 histogram,
/// seeds centroids by density peaks (avoiding 1-pixel outlier traps), clusters in OkLab space,
/// and computes the high-density core RGB per cluster so lineart edges don't muddy colors.
pub fn extract_dominant_colors(img: &DynamicImage, k: usize) -> Vec<String> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 || k == 0 {
        return vec!["#18191c".to_string()];
    }

    // Stride directly across authentic image pixels (~120x120 = up to 14,400 crisp samples without interpolation blur)
    let step_x = (w / 120).max(1);
    let step_y = (h / 120).max(1);

    let mut hist: HashMap<u16, (u32, u64, u64, u64)> = HashMap::with_capacity(1024);
    let mut total_opaque = 0u32;

    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            let px = img.get_pixel(x, y).0;
            if px[3] >= 128 {
                let key = (((px[0] >> 3) as u16) << 10)
                    | (((px[1] >> 3) as u16) << 5)
                    | ((px[2] >> 3) as u16);
                let entry = hist.entry(key).or_insert((0, 0, 0, 0));
                entry.0 += 1;
                entry.1 += px[0] as u64;
                entry.2 += px[1] as u64;
                entry.3 += px[2] as u64;
                total_opaque += 1;
            }
            x += step_x;
        }
        y += step_y;
    }

    if hist.is_empty() || total_opaque == 0 {
        return vec!["#18191c".to_string()];
    }

    let mut bins: Vec<ColorBin> = hist
        .into_values()
        .map(|(cnt, sr, sg, sb)| {
            let w = cnt as f32;
            let rgb = [sr as f32 / w, sg as f32 / w, sb as f32 / w];
            ColorBin {
                weight: w,
                rgb,
                lab: rgb_to_oklab(rgb),
            }
        })
        .collect();

    // Sort bins most frequent first so density peaks dominate seeding
    bins.sort_by(|a, b| {
        b.weight
            .partial_cmp(&a.weight)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let target_clusters = (k + 2).min(bins.len()).max(1);
    let mut centers_lab: Vec<[f32; 3]> = Vec::with_capacity(target_clusters);
    centers_lab.push(bins[0].lab);

    // Multi-pass density peak seeding: prefer perceptually distinct high-volume color regions
    for &min_dist in &[0.11f32, 0.065, 0.035, 0.012] {
        let min_d2 = min_dist * min_dist;
        for b in &bins {
            if centers_lab.len() >= target_clusters {
                break;
            }
            let far_enough = centers_lab
                .iter()
                .all(|&c| oklab_dist_sq(b.lab, c) >= min_d2);
            if far_enough {
                centers_lab.push(b.lab);
            }
        }
        if centers_lab.len() >= target_clusters {
            break;
        }
    }

    let num_c = centers_lab.len();
    let mut assignments = vec![0usize; bins.len()];

    // Weighted K-Means refinement in perceptual OkLab space
    for _ in 0..10 {
        let mut sums = vec![[0.0f32; 3]; num_c];
        let mut weights = vec![0.0f32; num_c];

        for (bi, b) in bins.iter().enumerate() {
            let mut best_ci = 0usize;
            let mut best_d2 = f32::MAX;
            for (ci, &c) in centers_lab.iter().enumerate() {
                let d2 = oklab_dist_sq(b.lab, c);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_ci = ci;
                }
            }
            assignments[bi] = best_ci;
            sums[best_ci][0] += b.lab[0] * b.weight;
            sums[best_ci][1] += b.lab[1] * b.weight;
            sums[best_ci][2] += b.lab[2] * b.weight;
            weights[best_ci] += b.weight;
        }

        for ci in 0..num_c {
            if weights[ci] > 0.0 {
                centers_lab[ci][0] = sums[ci][0] / weights[ci];
                centers_lab[ci][1] = sums[ci][1] / weights[ci];
                centers_lab[ci][2] = sums[ci][2] / weights[ci];
            }
        }
    }

    // Compute representative RGB using the high-density inner core of each cluster
    // (prevents dark outline pixels from muddying vibrant surfaces)
    let mut cluster_results: Vec<(f32, [f32; 3], [f32; 3])> = Vec::with_capacity(num_c);
    for ci in 0..num_c {
        let mut member_bins: Vec<(f32, &ColorBin)> = bins
            .iter()
            .enumerate()
            .filter(|(bi, _)| assignments[*bi] == ci)
            .map(|(_, b)| (oklab_dist_sq(b.lab, centers_lab[ci]), b))
            .collect();

        if member_bins.is_empty() {
            continue;
        }

        let total_w: f32 = member_bins.iter().map(|(_, b)| b.weight).sum();
        // Sort members closest to cluster center first and average the core 70% weight
        member_bins.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

        let core_target = total_w * 0.70;
        let mut acc_w = 0.0f32;
        let mut rgb_sum = [0.0f32; 3];
        for (_, b) in &member_bins {
            rgb_sum[0] += b.rgb[0] * b.weight;
            rgb_sum[1] += b.rgb[1] * b.weight;
            rgb_sum[2] += b.rgb[2] * b.weight;
            acc_w += b.weight;
            if acc_w >= core_target {
                break;
            }
        }

        let core_rgb = [
            rgb_sum[0] / acc_w,
            rgb_sum[1] / acc_w,
            rgb_sum[2] / acc_w,
        ];
        let core_lab = rgb_to_oklab(core_rgb);
        cluster_results.push((total_w, core_rgb, core_lab));
    }

    // Sort clusters by actual pixel area descending
    cluster_results.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    // Filter near-duplicate swatches and tiny <0.8% noise specks (while keeping distinct accent colors like eyes/scarf)
    let min_share = total_opaque as f32 * 0.008;
    let dedup_d2 = 0.042f32 * 0.042f32;
    let mut chosen: Vec<([f32; 3], [f32; 3])> = Vec::with_capacity(k);

    for &(w, rgb, lab) in &cluster_results {
        if chosen.len() >= k {
            break;
        }
        if w < min_share && !chosen.is_empty() {
            continue;
        }
        if chosen.iter().all(|&(_, clab)| oklab_dist_sq(lab, clab) >= dedup_d2) {
            chosen.push((rgb, lab));
        }
    }

    // Backfill only meaningful shading gradients (>= min_share), never tiny noise specks
    if chosen.len() < k {
        for &(w, rgb, lab) in &cluster_results {
            if chosen.len() >= k {
                break;
            }
            if w < min_share {
                continue;
            }
            if chosen.iter().all(|&(_, clab)| oklab_dist_sq(lab, clab) >= 0.0004) {
                chosen.push((rgb, lab));
            }
        }
    }

    chosen
        .into_iter()
        .map(|(c, _)| {
            format!(
                "#{:02x}{:02x}{:02x}",
                c[0].round().clamp(0.0, 255.0) as u8,
                c[1].round().clamp(0.0, 255.0) as u8,
                c[2].round().clamp(0.0, 255.0) as u8
            )
        })
        .collect()
}

pub fn inspect_and_prepare_media(path: &Path, thumb_dir: &Path) -> Result<MediaMetadata> {
    let (sha256, file_size) = compute_sha256(path)?;
    std::fs::create_dir_all(thumb_dir)?;

    let thumb_path = thumb_dir.join(format!("{}.jpg", &sha256[..24]));
    let img = image::open(path)
        .with_context(|| format!("Bild konnte nicht dekodiert werden: {}", path.display()))?;
    let (width, height) = img.dimensions();
    let dominant_colors = extract_dominant_colors(&img, 5);

    if !thumb_path.exists() {
        let resized = img.thumbnail(420, 420);
        let rgb = composite_on_dark(&resized);
        let mut out_file = File::create(&thumb_path)?;
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out_file, 86);
        encoder.encode_image(&rgb)?;
    }

    Ok(MediaMetadata {
        sha256,
        width,
        height,
        file_size,
        thumbnail_path: thumb_path,
        dominant_colors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn test_dominant_colors_extraction_ignores_1px_outlier_and_preserves_true_hues() {
        let mut img = RgbaImage::new(60, 60);
        for y in 0..60 {
            for x in 0..60 {
                if x < 35 {
                    // Skin peach (dominant)
                    img.put_pixel(x, y, Rgba([214, 171, 136, 255]));
                } else if y < 42 {
                    // Navy skirt (second)
                    img.put_pixel(x, y, Rgba([44, 53, 77, 255]));
                } else {
                    // Crimson scarf accent (third)
                    img.put_pixel(x, y, Rgba([125, 41, 34, 255]));
                }
            }
        }
        // Single bright neon green outlier pixel should NOT steal a palette slot
        img.put_pixel(0, 0, Rgba([0, 255, 0, 255]));

        let colors = extract_dominant_colors(&DynamicImage::ImageRgba8(img), 5);
        assert_eq!(colors.len(), 3);
        assert_eq!(colors[0], "#d6ab88");
        assert_eq!(colors[1], "#2c354d");
        assert_eq!(colors[2], "#7d2922");
    }
}
