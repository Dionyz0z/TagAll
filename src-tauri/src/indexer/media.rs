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
        .with_context(|| format!("Failed to read file: {}", path.display()))?;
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

/// Perceptual OkLab 3D-Histogram Density-Peak + Core-Cluster Quantization with Accent Preservation.
/// Picks up to 3 dominant surface colors by area (from OkLab K-means core clusters),
/// then up to 2 saturated accent colors directly from histogram bins so small vivid details
/// (e.g. red eyes, scarf, neon accents on dark art) aren't swallowed by gray background clusters.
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

    let total_f = total_opaque as f32;
    let min_share = total_f * 0.008;
    let dedup_d2 = 0.042f32 * 0.042f32;
    let accent_slots = if k >= 5 { 2 } else { 0 };
    let dominant_cap = k.saturating_sub(accent_slots).max(1);
    let mut chosen: Vec<([f32; 3], [f32; 3])> = Vec::with_capacity(k);

    // 1. Up to 3 dominant surface colors by area
    for &(w, rgb, lab) in &cluster_results {
        if chosen.len() >= dominant_cap {
            break;
        }
        if w < min_share && !chosen.is_empty() {
            continue;
        }
        if chosen
            .iter()
            .all(|&(_, clab)| oklab_dist_sq(lab, clab) >= dedup_d2)
        {
            chosen.push((rgb, lab));
        }
    }

    // 2. Up to 2 saturated accent colors extracted directly from histogram bins
    if chosen.len() < k && accent_slots > 0 {
        let mut accent_bins: Vec<(f32, f32, &ColorBin)> = bins
            .iter()
            .filter_map(|b| {
                let l = b.lab[0];
                let chroma = (b.lab[1] * b.lab[1] + b.lab[2] * b.lab[2]).sqrt();
                if chroma >= 0.08 && (0.22..=0.92).contains(&l) {
                    Some((b.weight * chroma, chroma, b))
                } else {
                    None
                }
            })
            .collect();
        accent_bins.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        let group_d2 = 0.06f32 * 0.06f32;
        struct AccentGroup {
            weight: f32,
            rgb_sum: [f32; 3],
            seed_lab: [f32; 3],
        }
        let mut groups: Vec<AccentGroup> = Vec::new();
        for (_, _, b) in accent_bins {
            if let Some(g) = groups
                .iter_mut()
                .find(|g| oklab_dist_sq(b.lab, g.seed_lab) <= group_d2)
            {
                g.weight += b.weight;
                g.rgb_sum[0] += b.rgb[0] * b.weight;
                g.rgb_sum[1] += b.rgb[1] * b.weight;
                g.rgb_sum[2] += b.rgb[2] * b.weight;
            } else {
                groups.push(AccentGroup {
                    weight: b.weight,
                    rgb_sum: [b.rgb[0] * b.weight, b.rgb[1] * b.weight, b.rgb[2] * b.weight],
                    seed_lab: b.lab,
                });
            }
        }

        let min_accent_share = total_f * 0.0025;
        let mut scored_accents: Vec<(f32, [f32; 3], [f32; 3])> = groups
            .into_iter()
            .filter(|g| g.weight >= min_accent_share)
            .map(|g| {
                let avg_rgb = [
                    g.rgb_sum[0] / g.weight,
                    g.rgb_sum[1] / g.weight,
                    g.rgb_sum[2] / g.weight,
                ];
                let avg_lab = rgb_to_oklab(avg_rgb);
                let chroma = (avg_lab[1] * avg_lab[1] + avg_lab[2] * avg_lab[2]).sqrt();
                let share = g.weight / total_f;
                let score = chroma * share.sqrt();
                (score, avg_rgb, avg_lab)
            })
            .collect();
        scored_accents.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        let mut added_accents = 0usize;
        for &(_, rgb, lab) in &scored_accents {
            if added_accents >= accent_slots || chosen.len() >= k {
                break;
            }
            if chosen
                .iter()
                .all(|&(_, clab)| oklab_dist_sq(lab, clab) >= group_d2)
            {
                chosen.push((rgb, lab));
                added_accents += 1;
            }
        }
    }

    // 3. Fill remaining slots with next dominant clusters if fewer than 2 accents exist
    if chosen.len() < k {
        for &(w, rgb, lab) in &cluster_results {
            if chosen.len() >= k {
                break;
            }
            if w < min_share {
                continue;
            }
            if chosen
                .iter()
                .all(|&(_, clab)| oklab_dist_sq(lab, clab) >= dedup_d2)
            {
                chosen.push((rgb, lab));
            }
        }
    }

    if chosen.len() < k {
        for &(w, rgb, lab) in &cluster_results {
            if chosen.len() >= k {
                break;
            }
            if w < min_share {
                continue;
            }
            if chosen
                .iter()
                .all(|&(_, clab)| oklab_dist_sq(lab, clab) >= 0.0004)
            {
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

fn write_thumbnail_640(img: &DynamicImage, thumb_path: &Path, force_overwrite: bool) -> Result<()> {
    if force_overwrite || !thumb_path.exists() {
        let resized = img.thumbnail(640, 640);
        let rgb = composite_on_dark(&resized);
        let encoder = webp::Encoder::from_rgb(rgb.as_raw(), rgb.width(), rgb.height());
        let webp_mem = encoder.encode(82.0);
        std::fs::write(thumb_path, &*webp_mem)?;
    }
    Ok(())
}

fn cleanup_legacy_jpg_thumbs(thumb_dir: &Path, sha24: &str) {
    let _ = std::fs::remove_file(thumb_dir.join(format!("{sha24}_640.jpg")));
    let _ = std::fs::remove_file(thumb_dir.join(format!("{sha24}.jpg")));
}

pub fn decode_image_forgiving(path: &Path) -> Result<DynamicImage> {
    let reader = image::ImageReader::open(path)
        .with_context(|| format!("Failed to open image file: {}", path.display()))?
        .with_guessed_format()
        .with_context(|| format!("Failed to inspect image header: {}", path.display()))?;
    reader
        .decode()
        .or_else(|_| image::open(path))
        .with_context(|| format!("Failed to decode image: {}", path.display()))
}

pub fn regenerate_media_extras(path: &Path, thumb_dir: &Path) -> Result<(Vec<String>, PathBuf)> {
    let (sha256, _) = compute_sha256(path)?;
    std::fs::create_dir_all(thumb_dir)?;
    let sha24 = &sha256[..24];
    let thumb_path = thumb_dir.join(format!("{sha24}_640.webp"));
    let img = decode_image_forgiving(path)?;
    let dominant_colors = extract_dominant_colors(&img, 5);
    write_thumbnail_640(&img, &thumb_path, true)?;
    cleanup_legacy_jpg_thumbs(thumb_dir, sha24);
    Ok((dominant_colors, thumb_path))
}

pub fn inspect_and_prepare_media(path: &Path, thumb_dir: &Path) -> Result<MediaMetadata> {
    let (sha256, file_size) = compute_sha256(path)?;
    std::fs::create_dir_all(thumb_dir)?;

    let sha24 = &sha256[..24];
    let thumb_path = thumb_dir.join(format!("{sha24}_640.webp"));
    let img = decode_image_forgiving(path)?;
    let (width, height) = img.dimensions();
    let dominant_colors = extract_dominant_colors(&img, 5);
    write_thumbnail_640(&img, &thumb_path, false)?;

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

    #[test]
    fn test_dark_image_with_red_accent_keeps_red() {
        let mut img = RgbaImage::new(100, 100);
        for y in 0..100 {
            for x in 0..100 {
                if y < 60 {
                    img.put_pixel(x, y, Rgba([0x1a, 0x1a, 0x1d, 255]));
                } else {
                    img.put_pixel(x, y, Rgba([0x2b, 0x2b, 0x30, 255]));
                }
            }
        }
        // Small 6x6 red accent (0.36% of image)
        for y in 20..26 {
            for x in 40..46 {
                img.put_pixel(x, y, Rgba([0xc0, 0x39, 0x2b, 255]));
            }
        }

        let colors = extract_dominant_colors(&DynamicImage::ImageRgba8(img), 5);
        let has_red = colors.iter().any(|hex| {
            let r = u8::from_str_radix(&hex[1..3], 16).unwrap_or(0);
            let g = u8::from_str_radix(&hex[3..5], 16).unwrap_or(0);
            r > 150 && r > g.saturating_add(60)
        });
        assert!(has_red, "Expected red accent in palette, got: {colors:?}");
    }

    #[test]
    fn test_webp_thumbnail_generation_and_force_overwrite() {
        let tmp = tempfile::tempdir().unwrap();
        let src_path = tmp.path().join("sample.png");
        let thumb_dir = tmp.path().join("thumbs");

        let mut img = RgbaImage::new(1200, 800);
        for p in img.pixels_mut() {
            *p = Rgba([32, 128, 224, 255]);
        }
        img.save(&src_path).unwrap();

        let meta = inspect_and_prepare_media(&src_path, &thumb_dir).unwrap();
        assert!(
            meta.thumbnail_path
                .to_string_lossy()
                .ends_with("_640.webp")
        );
        let bytes = std::fs::read(&meta.thumbnail_path).unwrap();
        assert!(bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP");

        // Write dummy content and verify regenerate_media_extras force-overwrites it
        std::fs::write(&meta.thumbnail_path, b"stale").unwrap();
        let (_, regen_path) = regenerate_media_extras(&src_path, &thumb_dir).unwrap();
        assert_eq!(regen_path, meta.thumbnail_path);
        let new_bytes = std::fs::read(&regen_path).unwrap();
        assert!(new_bytes.starts_with(b"RIFF") && &new_bytes[8..12] == b"WEBP");
    }
}
