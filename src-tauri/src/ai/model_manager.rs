use anyhow::{anyhow, Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelId {
    CaformerB36,
    PpOcrV6s,
    Siglip2Giant,
    Siglip2So400m512,
    Siglip2So400m,
    Siglip2Large,
    Siglip2Base,
}

impl ModelId {
    /// Core models + all 5 SigLIP 2 semantic presets (ordered Best-First for semantic presets)
    pub fn all() -> [ModelId; 7] {
        [
            ModelId::CaformerB36,
            ModelId::PpOcrV6s,
            ModelId::Siglip2Giant,
            ModelId::Siglip2So400m512,
            ModelId::Siglip2So400m,
            ModelId::Siglip2Large,
            ModelId::Siglip2Base,
        ]
    }

    pub fn semantic_presets() -> [ModelId; 5] {
        [
            ModelId::Siglip2Giant,
            ModelId::Siglip2So400m512,
            ModelId::Siglip2So400m,
            ModelId::Siglip2Large,
            ModelId::Siglip2Base,
        ]
    }

    pub fn is_semantic(&self) -> bool {
        matches!(
            self,
            ModelId::Siglip2Giant
                | ModelId::Siglip2So400m512
                | ModelId::Siglip2So400m
                | ModelId::Siglip2Large
                | ModelId::Siglip2Base
        )
    }

    pub fn role(&self) -> &'static str {
        match self {
            ModelId::CaformerB36 => "tagger",
            ModelId::PpOcrV6s => "ocr",
            _ => "semantic",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ModelId::CaformerB36 => "caformer_b36",
            ModelId::PpOcrV6s => "pp_ocrv6s",
            ModelId::Siglip2Giant => "siglip2_giant",
            ModelId::Siglip2So400m512 => "siglip2_so400m_512",
            ModelId::Siglip2So400m => "siglip2_so400m",
            ModelId::Siglip2Large => "siglip2_large",
            ModelId::Siglip2Base => "siglip2_base",
        }
    }

    pub fn from_id(s: &str) -> Result<Self> {
        match s {
            "caformer_b36" => Ok(ModelId::CaformerB36),
            "pp_ocrv6s" => Ok(ModelId::PpOcrV6s),
            "siglip2_giant" => Ok(ModelId::Siglip2Giant),
            "siglip2_so400m_512" => Ok(ModelId::Siglip2So400m512),
            "siglip2_so400m" => Ok(ModelId::Siglip2So400m),
            "siglip2_large" => Ok(ModelId::Siglip2Large),
            "siglip2_base" => Ok(ModelId::Siglip2Base),
            _ => Err(anyhow!("Unknown model ID: {s}")),
        }
    }

    pub fn folder_name(&self) -> &'static str {
        self.as_str()
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ModelId::CaformerB36 => "CAFormer B36 (Art & Anime/NSFW Tagger)",
            ModelId::PpOcrV6s => "PP-OCRv6s / Latin (Text Recognition & Memes)",
            ModelId::Siglip2Giant => "SigLIP 2 Giant",
            ModelId::Siglip2So400m512 => "SigLIP 2 So400m, 512 px",
            ModelId::Siglip2So400m => "SigLIP 2 So400m",
            ModelId::Siglip2Large => "SigLIP 2 Large",
            ModelId::Siglip2Base => "SigLIP 2 Base",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            ModelId::CaformerB36 => {
                "12,476 Danbooru v4 tags in snake_case (characters, outfits, traits, NSFW rating)."
            }
            ModelId::PpOcrV6s => {
                "Reads text inside memes, comics, speech bubbles, and UI screenshots across 50 languages."
            }
            ModelId::Siglip2Giant => {
                "Ranked highest · 1536-D · 384 px · ~2.5× indexing time"
            }
            ModelId::Siglip2So400m512 => {
                "Ranked higher for small UI & text details · 1152-D · 512 px · ~1.9× indexing time"
            }
            ModelId::Siglip2So400m => {
                "Sweet spot quality & speed · 1152-D · 384 px"
            }
            ModelId::Siglip2Large => {
                "Strong multilingual accuracy, moderate memory · 1024-D · 384 px"
            }
            ModelId::Siglip2Base => {
                "Fastest & lightest preset (default) · 768-D · 384 px"
            }
        }
    }

    pub fn approx_size_mb(&self) -> u32 {
        match self {
            ModelId::CaformerB36 => 270,
            ModelId::PpOcrV6s => 25,
            ModelId::Siglip2Giant => 3750,
            ModelId::Siglip2So400m512 => 2280,
            ModelId::Siglip2So400m => 2275,
            ModelId::Siglip2Large => 1765,
            ModelId::Siglip2Base => 745,
        }
    }

    pub fn vram_hint(&self) -> &'static str {
        // Real DirectML Windows DX12 loaded GPU VRAM (fp16 weights + vision & text encoders + DirectML execution workspaces)
        match self {
            ModelId::CaformerB36 => "~1.1 GB",
            ModelId::PpOcrV6s => "~0.4 GB",
            ModelId::Siglip2Giant => "~7.2 GB",
            ModelId::Siglip2So400m512 => "~5.0 GB",
            ModelId::Siglip2So400m => "~4.2 GB",
            ModelId::Siglip2Large => "~3.3 GB",
            ModelId::Siglip2Base => "~1.5 GB",
        }
    }

    pub fn siglip_hf_repo(&self) -> Option<&'static str> {
        match self {
            ModelId::Siglip2Giant => Some("onnx-community/siglip2-giant-opt-patch16-384-ONNX"),
            ModelId::Siglip2So400m512 => Some("onnx-community/siglip2-so400m-patch16-512-ONNX"),
            ModelId::Siglip2So400m => Some("onnx-community/siglip2-so400m-patch14-384-ONNX"),
            ModelId::Siglip2Large => Some("onnx-community/siglip2-large-patch16-384-ONNX"),
            ModelId::Siglip2Base => Some("onnx-community/siglip2-base-patch16-384-ONNX"),
            _ => None,
        }
    }

    pub fn siglip_image_size(&self) -> Option<u32> {
        match self {
            ModelId::Siglip2So400m512 => Some(512),
            ModelId::Siglip2Giant
            | ModelId::Siglip2So400m
            | ModelId::Siglip2Large
            | ModelId::Siglip2Base => Some(384),
            _ => None,
        }
    }

    pub fn embedding_dim(&self) -> Option<usize> {
        match self {
            ModelId::Siglip2Giant => Some(1536),
            ModelId::Siglip2So400m512 | ModelId::Siglip2So400m => Some(1152),
            ModelId::Siglip2Large => Some(1024),
            ModelId::Siglip2Base => Some(768),
            _ => None,
        }
    }

    pub fn is_installed(&self, models_root: &Path) -> bool {
        let dir = models_root.join(self.folder_name());
        match self {
            ModelId::CaformerB36 => {
                onnx_weight_file_ready(&dir, "model.onnx") && dir.join("selected_tags.csv").is_file()
            }
            ModelId::PpOcrV6s => {
                let has_dict = dir.join("rec.yml").is_file() || dir.join("dict.txt").is_file();
                dir.join("det.onnx").is_file() && dir.join("rec.onnx").is_file() && has_dict
            }
            _ if self.is_semantic() => {
                let has_vis = onnx_weight_file_ready(&dir, "vision_model_fp16.onnx")
                    || onnx_weight_file_ready(&dir, "vision_model.onnx");
                let has_txt = onnx_weight_file_ready(&dir, "text_model_fp16.onnx")
                    || onnx_weight_file_ready(&dir, "text_model.onnx");
                has_vis && has_txt && dir.join("tokenizer.json").is_file()
            }
            _ => false,
        }
    }
}

fn onnx_weight_file_ready(dir: &Path, name: &str) -> bool {
    let p = dir.join(name);
    let Ok(meta) = std::fs::metadata(&p) else {
        return false;
    };
    if !meta.is_file() || meta.len() == 0 {
        return false;
    }
    // External-data ONNX graphs (such as SigLIP 2 Giant vision_model_fp16.onnx) have a < 16 MB
    // graph header and store weights in `{name}_data`. Ensure the companion weights file is complete.
    if meta.len() < 16 * 1024 * 1024 {
        let data_p = dir.join(format!("{name}_data"));
        return std::fs::metadata(&data_p)
            .map(|m| m.is_file() && m.len() > 16 * 1024 * 1024)
            .unwrap_or(false);
    }
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfoDto {
    pub id: String,
    pub role: String,
    pub name: String,
    pub description: String,
    pub approx_size_mb: u32,
    pub vram_hint: String,
    pub embedding_dim: Option<usize>,
    pub image_size: Option<u32>,
    pub installed: bool,
    pub indexed_count: i64,
    pub local_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgressEvent {
    pub model_id: String,
    pub file_name: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f32,
    pub status: String,
}

pub fn list_models_status(
    models_root: &Path,
    indexed_by_model: &HashMap<String, i64>,
) -> Vec<ModelInfoDto> {
    ModelId::all()
        .into_iter()
        .map(|m| {
            let dir = models_root.join(m.folder_name());
            let id_str = m.as_str().to_string();
            let indexed_count = indexed_by_model.get(&id_str).copied().unwrap_or(0);
            ModelInfoDto {
                id: id_str,
                role: m.role().to_string(),
                name: m.display_name().to_string(),
                description: m.description().to_string(),
                approx_size_mb: m.approx_size_mb(),
                vram_hint: m.vram_hint().to_string(),
                embedding_dim: m.embedding_dim(),
                image_size: m.siglip_image_size(),
                installed: m.is_installed(models_root),
                indexed_count,
                local_dir: dir.to_string_lossy().to_string(),
            }
        })
        .collect()
}

#[derive(Debug, Deserialize)]
struct HfTreeEntry {
    path: String,
    #[serde(rename = "type")]
    entry_type: String,
}

async fn list_hf_repo_files(
    client: &reqwest::Client,
    repo: &str,
    subpath: Option<&str>,
) -> Result<Vec<String>> {
    let url = match subpath {
        Some(sub) if !sub.is_empty() => {
            format!("https://huggingface.co/api/models/{repo}/tree/main/{sub}")
        }
        _ => format!("https://huggingface.co/api/models/{repo}/tree/main"),
    };
    let resp = client
        .get(&url)
        .header("User-Agent", "TagAll-Desktop/0.1")
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(anyhow!("HF API status {} for {}", resp.status(), url));
    }
    let entries: Vec<HfTreeEntry> = resp.json().await?;
    Ok(entries
        .into_iter()
        .filter(|e| e.entry_type == "file")
        .map(|e| e.path)
        .collect())
}

async fn download_hf_file<F>(
    client: &reqwest::Client,
    model_id: &str,
    repo: &str,
    remote_path: &str,
    dest_path: &Path,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(DownloadProgressEvent),
{
    if let Some(parent) = dest_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let url = format!("https://huggingface.co/{repo}/resolve/main/{remote_path}");
    let file_label = dest_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| remote_path.to_string());

    let resp = client
        .get(&url)
        .header("User-Agent", "TagAll-Desktop/0.1")
        .send()
        .await
        .with_context(|| format!("Download failed: {url}"))?;

    if !resp.status().is_success() {
        return Err(anyhow!("HTTP {} while downloading {url}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    let tmp_path = dest_path.with_extension("part");
    let mut out = tokio::fs::File::create(&tmp_path).await?;
    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;
    let mut last_emit: u64 = 0;

    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        out.write_all(&bytes).await?;
        downloaded += bytes.len() as u64;

        if downloaded - last_emit >= 256 * 1024 || (total > 0 && downloaded == total) {
            last_emit = downloaded;
            let percent = if total > 0 {
                (downloaded as f32 / total as f32) * 100.0
            } else {
                0.0
            };
            on_progress(DownloadProgressEvent {
                model_id: model_id.to_string(),
                file_name: file_label.clone(),
                downloaded_bytes: downloaded,
                total_bytes: total,
                percent,
                status: "downloading".to_string(),
            });
        }
    }

    out.flush().await?;
    drop(out);

    if dest_path.exists() {
        let _ = tokio::fs::remove_file(dest_path).await;
    }
    tokio::fs::rename(&tmp_path, dest_path).await?;

    on_progress(DownloadProgressEvent {
        model_id: model_id.to_string(),
        file_name: file_label,
        downloaded_bytes: downloaded,
        total_bytes: total.max(downloaded),
        percent: 100.0,
        status: "file_done".to_string(),
    });

    Ok(())
}

async fn download_siglip2_repo<F>(
    client: &reqwest::Client,
    id_str: &str,
    repo: &str,
    target_dir: &Path,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(DownloadProgressEvent),
{
    let onnx_files = list_hf_repo_files(client, repo, Some("onnx")).await?;

    // Prefer fp16 weights for fast GPU DirectML execution & half download size, fallback to fp32
    let vision_remote = if onnx_files.iter().any(|f| f == "onnx/vision_model_fp16.onnx") {
        "onnx/vision_model_fp16.onnx"
    } else {
        "onnx/vision_model.onnx"
    };
    let vision_local_name = Path::new(vision_remote)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();

    download_hf_file(
        client,
        id_str,
        repo,
        vision_remote,
        &target_dir.join(&vision_local_name),
        on_progress,
    )
    .await?;

    // Companion .onnx_data external weights file (required for Giant vision_model_fp16.onnx_data)
    let vision_data_remote = format!("{vision_remote}_data");
    if onnx_files.iter().any(|f| f == &vision_data_remote) {
        download_hf_file(
            client,
            id_str,
            repo,
            &vision_data_remote,
            &target_dir.join(format!("{vision_local_name}_data")),
            on_progress,
        )
        .await?;
    }

    let text_remote = if onnx_files.iter().any(|f| f == "onnx/text_model_fp16.onnx") {
        "onnx/text_model_fp16.onnx"
    } else {
        "onnx/text_model.onnx"
    };
    let text_local_name = Path::new(text_remote)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();

    download_hf_file(
        client,
        id_str,
        repo,
        text_remote,
        &target_dir.join(&text_local_name),
        on_progress,
    )
    .await?;

    let text_data_remote = format!("{text_remote}_data");
    if onnx_files.iter().any(|f| f == &text_data_remote) {
        download_hf_file(
            client,
            id_str,
            repo,
            &text_data_remote,
            &target_dir.join(format!("{text_local_name}_data")),
            on_progress,
        )
        .await?;
    }

    download_hf_file(
        client,
        id_str,
        repo,
        "tokenizer.json",
        &target_dir.join("tokenizer.json"),
        on_progress,
    )
    .await?;

    let _ = download_hf_file(
        client,
        id_str,
        repo,
        "preprocessor_config.json",
        &target_dir.join("preprocessor_config.json"),
        on_progress,
    )
    .await;

    Ok(())
}

pub async fn download_model_bundle<F>(
    model: ModelId,
    models_root: &Path,
    mut on_progress: F,
) -> Result<PathBuf>
where
    F: FnMut(DownloadProgressEvent),
{
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()?;

    let target_dir = models_root.join(model.folder_name());
    tokio::fs::create_dir_all(&target_dir).await?;
    let id_str = model.as_str();

    match model {
        ModelId::CaformerB36 => {
            let repo = "TimeOfAnarchy/caformer-b36-dbv4-full-onnx-amp-fp16";
            let root_files = list_hf_repo_files(&client, repo, None)
                .await
                .unwrap_or_default();

            download_hf_file(
                &client,
                id_str,
                repo,
                "model.onnx",
                &target_dir.join("model.onnx"),
                &mut on_progress,
            )
            .await?;

            if root_files.iter().any(|p| p == "model.onnx_data") {
                download_hf_file(
                    &client,
                    id_str,
                    repo,
                    "model.onnx_data",
                    &target_dir.join("model.onnx_data"),
                    &mut on_progress,
                )
                .await?;
            }

            download_hf_file(
                &client,
                id_str,
                repo,
                "selected_tags.csv",
                &target_dir.join("selected_tags.csv"),
                &mut on_progress,
            )
            .await?;

            if root_files.is_empty() || root_files.iter().any(|p| p == "preprocess.json") {
                let _ = download_hf_file(
                    &client,
                    id_str,
                    repo,
                    "preprocess.json",
                    &target_dir.join("preprocess.json"),
                    &mut on_progress,
                )
                .await;
            }
        }

        ModelId::PpOcrV6s => {
            let det_repo_v6 = "PaddlePaddle/PP-OCRv6_small_det_onnx";
            let rec_repo_v6 = "PaddlePaddle/PP-OCRv6_small_rec_onnx";

            let v6_available = list_hf_repo_files(&client, det_repo_v6, None)
                .await
                .map(|files| files.iter().any(|f| f == "inference.onnx"))
                .unwrap_or(false)
                && list_hf_repo_files(&client, rec_repo_v6, None)
                    .await
                    .map(|files| {
                        files.iter().any(|f| f == "inference.onnx")
                            && files.iter().any(|f| f == "inference.yml")
                    })
                    .unwrap_or(false);

            if v6_available {
                download_hf_file(
                    &client,
                    id_str,
                    det_repo_v6,
                    "inference.onnx",
                    &target_dir.join("det.onnx"),
                    &mut on_progress,
                )
                .await?;
                let _ = download_hf_file(
                    &client,
                    id_str,
                    det_repo_v6,
                    "inference.yml",
                    &target_dir.join("det.yml"),
                    &mut on_progress,
                )
                .await;

                download_hf_file(
                    &client,
                    id_str,
                    rec_repo_v6,
                    "inference.onnx",
                    &target_dir.join("rec.onnx"),
                    &mut on_progress,
                )
                .await?;
                download_hf_file(
                    &client,
                    id_str,
                    rec_repo_v6,
                    "inference.yml",
                    &target_dir.join("rec.yml"),
                    &mut on_progress,
                )
                .await?;
            } else {
                let fallback_repo = "monkt/paddleocr-onnx";
                download_hf_file(
                    &client,
                    id_str,
                    fallback_repo,
                    "detection/v5/det.onnx",
                    &target_dir.join("det.onnx"),
                    &mut on_progress,
                )
                .await?;
                download_hf_file(
                    &client,
                    id_str,
                    fallback_repo,
                    "languages/latin/latin_PP-OCRv5_mobile_rec.onnx",
                    &target_dir.join("rec.onnx"),
                    &mut on_progress,
                )
                .await?;
                download_hf_file(
                    &client,
                    id_str,
                    fallback_repo,
                    "languages/latin/ppocrv5_latin_dict.txt",
                    &target_dir.join("dict.txt"),
                    &mut on_progress,
                )
                .await?;
            }
        }

        sem if sem.is_semantic() => {
            let repo = sem
                .siglip_hf_repo()
                .ok_or_else(|| anyhow!("Missing HF repository for {id_str}"))?;
            download_siglip2_repo(&client, id_str, repo, &target_dir, &mut on_progress).await?;
        }

        _ => return Err(anyhow!("Unsupported model bundle: {id_str}")),
    }

    on_progress(DownloadProgressEvent {
        model_id: id_str.to_string(),
        file_name: String::new(),
        downloaded_bytes: 0,
        total_bytes: 0,
        percent: 100.0,
        status: "completed".to_string(),
    });

    Ok(target_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_siglip2_presets_and_external_data_check() {
        let presets = ModelId::semantic_presets();
        assert_eq!(presets.len(), 5);
        assert_eq!(presets[0], ModelId::Siglip2Giant);
        assert_eq!(presets[1].siglip_image_size(), Some(512));
        assert_eq!(presets[4], ModelId::Siglip2Base);

        let tmp = tempfile::tempdir().unwrap();
        let giant_dir = tmp.path().join("siglip2_giant");
        std::fs::create_dir_all(&giant_dir).unwrap();
        // Write small header (< 16 MB) without _data -> must NOT count as installed
        std::fs::write(giant_dir.join("vision_model_fp16.onnx"), vec![0u8; 1024]).unwrap();
        std::fs::write(giant_dir.join("text_model_fp16.onnx"), vec![0u8; 1024]).unwrap();
        std::fs::write(giant_dir.join("tokenizer.json"), b"{}").unwrap();
        assert!(!ModelId::Siglip2Giant.is_installed(tmp.path()));
    }
}
