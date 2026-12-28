use anyhow::{anyhow, Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelId {
    PixaiTaggerV1,
    CamieTaggerV2,
    WdEva02LargeV3,
    CaformerB36,
    PpOcrV6s,
    Siglip2Giant,
    Siglip2So400m512,
    Siglip2So400m,
    Siglip2Large,
    Siglip2Base,
}

impl ModelId {
    /// All 4 Booru/Art Tagger presets (Best-First) + PP-OCRv6s + all 5 SigLIP 2 semantic presets (Best-First)
    pub fn all() -> [ModelId; 10] {
        [
            ModelId::PixaiTaggerV1,
            ModelId::CamieTaggerV2,
            ModelId::WdEva02LargeV3,
            ModelId::CaformerB36,
            ModelId::PpOcrV6s,
            ModelId::Siglip2Giant,
            ModelId::Siglip2So400m512,
            ModelId::Siglip2So400m,
            ModelId::Siglip2Large,
            ModelId::Siglip2Base,
        ]
    }

    pub fn tagger_presets() -> [ModelId; 4] {
        [
            ModelId::PixaiTaggerV1,
            ModelId::CamieTaggerV2,
            ModelId::WdEva02LargeV3,
            ModelId::CaformerB36,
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

    pub fn is_tagger(&self) -> bool {
        matches!(
            self,
            ModelId::PixaiTaggerV1
                | ModelId::CamieTaggerV2
                | ModelId::WdEva02LargeV3
                | ModelId::CaformerB36
        )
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
        if self.is_tagger() {
            "tagger"
        } else if *self == ModelId::PpOcrV6s {
            "ocr"
        } else {
            "semantic"
        }
    }

    pub fn tagger_source_label(&self) -> &'static str {
        match self {
            ModelId::CaformerB36 => "caformer",
            ModelId::CamieTaggerV2 => "camie_v2",
            ModelId::PixaiTaggerV1 => "pixai_v1",
            ModelId::WdEva02LargeV3 => "wd_eva02_v3",
            _ => "caformer",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ModelId::PixaiTaggerV1 => "pixai_v1",
            ModelId::CamieTaggerV2 => "camie_v2",
            ModelId::WdEva02LargeV3 => "wd_eva02_v3",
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
            "pixai_v1" => Ok(ModelId::PixaiTaggerV1),
            "camie_v2" => Ok(ModelId::CamieTaggerV2),
            "wd_eva02_v3" => Ok(ModelId::WdEva02LargeV3),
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
            ModelId::PixaiTaggerV1 => "PixAI Tagger v1.0, 1008 px",
            ModelId::CamieTaggerV2 => "Camie Tagger v2",
            ModelId::WdEva02LargeV3 => "WD EVA02-Large v3",
            ModelId::CaformerB36 => "CAFormer B36",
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
            ModelId::PixaiTaggerV1 => {
            "Highest detail & character/IP accuracy · FP16 fused MHA · 30,877 tags (incl. styles) · 1008 px"
        }
            ModelId::CamieTaggerV2 => {
                "Largest vocabulary · 70,527 Danbooru tags (rare characters, artists, series) · 512 px"
            }
            ModelId::WdEva02LargeV3 => {
            "SmilingWolf gold-standard clean precision · FP16 · 10,861 curated tags · 448 px"
        }
            ModelId::CaformerB36 => {
                "Fastest & lightest preset (default) · 12,476 Danbooru v4 tags · 384 px"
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
            ModelId::PixaiTaggerV1 => 946,
            ModelId::CamieTaggerV2 => 789,
            ModelId::WdEva02LargeV3 => 603,
            ModelId::CaformerB36 => 268,
            ModelId::PpOcrV6s => 25,
            ModelId::Siglip2Giant => 3750,
            ModelId::Siglip2So400m512 => 2280,
            ModelId::Siglip2So400m => 2275,
            ModelId::Siglip2Large => 1765,
            ModelId::Siglip2Base => 745,
        }
    }

    pub fn approx_vram_mb(&self) -> u32 {
        match self {
            ModelId::PixaiTaggerV1 => 1800,
            ModelId::CamieTaggerV2 => 1400,
            ModelId::WdEva02LargeV3 => 1100,
            ModelId::CaformerB36 => 600,
            ModelId::PpOcrV6s => 300,
            ModelId::Siglip2Giant => 5400,
            ModelId::Siglip2So400m512 => 3800,
            ModelId::Siglip2So400m => 3200,
            ModelId::Siglip2Large => 2500,
            ModelId::Siglip2Base => 1100,
        }
    }

    pub fn vram_hint(&self) -> &'static str {
        // Calibrated real DirectML Windows DX12 loaded GPU VRAM (FP16 / fused MHA with memory_pattern=false)
        match self {
            ModelId::PixaiTaggerV1 => "~1.8 GB",
            ModelId::CamieTaggerV2 => "~1.4 GB",
            ModelId::WdEva02LargeV3 => "~1.1 GB",
            ModelId::CaformerB36 => "~0.6 GB",
            ModelId::PpOcrV6s => "~0.3 GB",
            ModelId::Siglip2Giant => "~5.4 GB",
            ModelId::Siglip2So400m512 => "~3.8 GB",
            ModelId::Siglip2So400m => "~3.2 GB",
            ModelId::Siglip2Large => "~2.5 GB",
            ModelId::Siglip2Base => "~1.1 GB",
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

    pub fn model_image_size(&self) -> Option<u32> {
        match self {
            ModelId::PixaiTaggerV1 => Some(1008),
            ModelId::CamieTaggerV2 => Some(512),
            ModelId::WdEva02LargeV3 => Some(448),
            ModelId::CaformerB36 => Some(384),
            _ => self.siglip_image_size(),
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
        if self.is_tagger() {
            // Require `model_fp16_mha.onnx` (fused MultiHeadAttention) for PixAI v1.0 so non-MHA
            // `model_fp16.onnx` downloads can be cleanly upgraded via the Download button.
            let has_onnx = match self {
                ModelId::PixaiTaggerV1 => {
                    onnx_weight_file_ready(&dir, "model_fp16_mha.onnx")
                        || onnx_weight_file_ready(&dir, "model.onnx")
                }
                ModelId::WdEva02LargeV3 => {
                    onnx_weight_file_ready(&dir, "wd-eva02-large-tagger-v3-fp16.onnx")
                        || onnx_weight_file_ready(&dir, "model_fp16.onnx")
                        || onnx_weight_file_ready(&dir, "model.onnx")
                }
                _ => {
                    onnx_weight_file_ready(&dir, "model_fp16_mha.onnx")
                        || onnx_weight_file_ready(&dir, "model_fp16.onnx")
                        || onnx_weight_file_ready(&dir, "model.onnx")
                        || onnx_weight_file_ready(&dir, "camie-tagger-v2.onnx")
                }
            };
            let has_vocab = [
                "selected_tags.csv",
                "camie-tagger-v2-metadata.json",
                "metadata.json",
                "tags_v1.0.json",
                "tags.json",
            ]
            .iter()
            .any(|f| {
                std::fs::metadata(dir.join(f))
                    .map(|m| m.is_file() && m.len() > 0)
                    .unwrap_or(false)
            });
            return has_onnx && has_vocab;
        }

        match self {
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
    pub vram_mb: u32,
    pub vram_hint: String,
    pub embedding_dim: Option<usize>,
    pub image_size: Option<u32>,
    pub installed: bool,
    pub loaded: bool,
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
    loaded_models: &[ModelId],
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
                vram_mb: m.approx_vram_mb(),
                vram_hint: m.vram_hint().to_string(),
                embedding_dim: m.embedding_dim(),
                image_size: m.model_image_size(),
                installed: m.is_installed(models_root),
                loaded: loaded_models.contains(&m),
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
        .header("User-Agent", "TagAll-Desktop/0.2")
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

pub fn part_file_path(dest_path: &Path) -> PathBuf {
    let mut os = dest_path.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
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
        .header("User-Agent", "TagAll-Desktop/0.3")
        .send()
        .await
        .with_context(|| format!("Download failed: {url}"))?;

    if !resp.status().is_success() {
        return Err(anyhow!("HTTP {} while downloading {url}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    let tmp_path = part_file_path(dest_path);

    let stream_res: Result<u64> = async {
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

        if total > 0 && downloaded != total {
            return Err(anyhow!(
                "Incomplete download for {file_label}: received {downloaded} of {total} bytes"
            ));
        }
        if downloaded == 0 {
            return Err(anyhow!("Downloaded empty file (0 bytes) for {file_label}"));
        }
        Ok(downloaded)
    }
    .await;

    let downloaded = match stream_res {
        Ok(n) => n,
        Err(err) => {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(err);
        }
    };

    if dest_path.exists() {
        let _ = tokio::fs::remove_file(dest_path).await;
    }
    if let Err(rename_err) = tokio::fs::rename(&tmp_path, dest_path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(rename_err.into());
    }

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

async fn download_onnx_with_optional_data<F>(
    client: &reqwest::Client,
    id_str: &str,
    repo: &str,
    remote_onnx: &str,
    local_onnx_name: &str,
    repo_files: &[String],
    target_dir: &Path,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(DownloadProgressEvent),
{
    // Download external `_data` tensor weights FIRST so `ModelId::is_installed()` never turns true
    // before companion weights are completely written.
    let remote_data = format!("{remote_onnx}_data");
    if repo_files.iter().any(|p| p == &remote_data) {
        download_hf_file(
            client,
            id_str,
            repo,
            &remote_data,
            &target_dir.join(format!("{local_onnx_name}_data")),
            on_progress,
        )
        .await?;
    }

    download_hf_file(
        client,
        id_str,
        repo,
        remote_onnx,
        &target_dir.join(local_onnx_name),
        on_progress,
    )
    .await?;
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

    // Download config & tokenizer BEFORE ONNX weights so worker never observes a half-ready folder
    let _ = download_hf_file(
        client,
        id_str,
        repo,
        "preprocessor_config.json",
        &target_dir.join("preprocessor_config.json"),
        on_progress,
    )
    .await;

    download_hf_file(
        client,
        id_str,
        repo,
        "tokenizer.json",
        &target_dir.join("tokenizer.json"),
        on_progress,
    )
    .await?;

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

    download_onnx_with_optional_data(
        client,
        id_str,
        repo,
        vision_remote,
        &vision_local_name,
        &onnx_files,
        target_dir,
        on_progress,
    )
    .await?;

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

    download_onnx_with_optional_data(
        client,
        id_str,
        repo,
        text_remote,
        &text_local_name,
        &onnx_files,
        target_dir,
        on_progress,
    )
    .await?;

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
        ModelId::PixaiTaggerV1 => {
            let repo = "Mexes/pixai-tagger-v1.0-onnx-fp32-fp16-int8";
            let root_files = list_hf_repo_files(&client, repo, None).await?;

            // Download preprocess.json + selected_tags.csv BEFORE ONNX weights so worker never loads prematurely
            if root_files.iter().any(|p| p == "preprocess.json") {
                download_hf_file(
                    &client,
                    id_str,
                    repo,
                    "preprocess.json",
                    &target_dir.join("preprocess.json"),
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

            // Prefer `model_fp16_mha.onnx` (FP16 with fused com.microsoft.MultiHeadAttention — ~1.5× faster on DirectML)
            let onnx_remote = if root_files.iter().any(|p| p == "model_fp16_mha.onnx") {
                "model_fp16_mha.onnx"
            } else if root_files.iter().any(|p| p == "model_fp16.onnx") {
                "model_fp16.onnx"
            } else {
                "model.onnx"
            };
            download_onnx_with_optional_data(
                &client,
                id_str,
                repo,
                onnx_remote,
                onnx_remote,
                &root_files,
                &target_dir,
                &mut on_progress,
            )
            .await?;

            // Remove legacy non-fused `model_fp16.onnx` if upgrading to `model_fp16_mha.onnx`
            if onnx_remote == "model_fp16_mha.onnx" && target_dir.join("model_fp16.onnx").is_file()
            {
                let _ = tokio::fs::remove_file(target_dir.join("model_fp16.onnx")).await;
            }
        }

        ModelId::CamieTaggerV2 => {
            let repo = "Camais03/camie-tagger-v2";
            let root_files = list_hf_repo_files(&client, repo, None).await?;

            let meta_remote = if root_files
                .iter()
                .any(|p| p == "camie-tagger-v2-metadata.json")
            {
                "camie-tagger-v2-metadata.json"
            } else {
                "metadata.json"
            };

            download_hf_file(
                &client,
                id_str,
                repo,
                meta_remote,
                &target_dir.join("camie-tagger-v2-metadata.json"),
                &mut on_progress,
            )
            .await?;

            let onnx_remote = if root_files.iter().any(|p| p == "camie-tagger-v2.onnx") {
                "camie-tagger-v2.onnx"
            } else if root_files
                .iter()
                .any(|p| p == "camie-tagger-v2-initial-only.onnx")
            {
                "camie-tagger-v2-initial-only.onnx"
            } else {
                "model.onnx"
            };

            download_onnx_with_optional_data(
                &client,
                id_str,
                repo,
                onnx_remote,
                "camie-tagger-v2.onnx",
                &root_files,
                &target_dir,
                &mut on_progress,
            )
            .await?;
        }

        ModelId::WdEva02LargeV3 => {
            // Prefer AMP mixed-precision FP16 export (~603 MB vs 1.26 GB FP32, half the VRAM & download)
            let fp16_repo = "sugarknight/wd-eva02-large-tagger-v3-fp16";
            let fp16_files = list_hf_repo_files(&client, fp16_repo, None)
                .await
                .unwrap_or_default();

            if fp16_files
                .iter()
                .any(|p| p == "wd-eva02-large-tagger-v3-fp16.onnx")
            {
                download_hf_file(
                    &client,
                    id_str,
                    fp16_repo,
                    "selected_tags.csv",
                    &target_dir.join("selected_tags.csv"),
                    &mut on_progress,
                )
                .await?;

                download_onnx_with_optional_data(
                    &client,
                    id_str,
                    fp16_repo,
                    "wd-eva02-large-tagger-v3-fp16.onnx",
                    "wd-eva02-large-tagger-v3-fp16.onnx",
                    &fp16_files,
                    &target_dir,
                    &mut on_progress,
                )
                .await?;
            } else {
                let repo = "SmilingWolf/wd-eva02-large-tagger-v3";
                let root_files = list_hf_repo_files(&client, repo, None).await?;

                download_hf_file(
                    &client,
                    id_str,
                    repo,
                    "selected_tags.csv",
                    &target_dir.join("selected_tags.csv"),
                    &mut on_progress,
                )
                .await?;

                download_onnx_with_optional_data(
                    &client,
                    id_str,
                    repo,
                    "model.onnx",
                    "model.onnx",
                    &root_files,
                    &target_dir,
                    &mut on_progress,
                )
                .await?;
            }
        }

        ModelId::CaformerB36 => {
            let repo = "TimeOfAnarchy/caformer-b36-dbv4-full-onnx-amp-fp16";
            let root_files = list_hf_repo_files(&client, repo, None).await?;

            if root_files.iter().any(|p| p == "preprocess.json") {
                download_hf_file(
                    &client,
                    id_str,
                    repo,
                    "preprocess.json",
                    &target_dir.join("preprocess.json"),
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

            download_onnx_with_optional_data(
                &client,
                id_str,
                repo,
                "model.onnx",
                "model.onnx",
                &root_files,
                &target_dir,
                &mut on_progress,
            )
            .await?;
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
    fn test_tagger_and_siglip2_presets_and_external_data_check() {
        let tagger_presets = ModelId::tagger_presets();
        assert_eq!(tagger_presets.len(), 4);
        assert_eq!(tagger_presets[0], ModelId::PixaiTaggerV1);
        assert_eq!(tagger_presets[0].model_image_size(), Some(1008));
        assert_eq!(tagger_presets[1], ModelId::CamieTaggerV2);
        assert_eq!(tagger_presets[1].model_image_size(), Some(512));
        assert_eq!(tagger_presets[2], ModelId::WdEva02LargeV3);
        assert_eq!(tagger_presets[3], ModelId::CaformerB36);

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

        let camie_dir = tmp.path().join("camie_v2");
        std::fs::create_dir_all(&camie_dir).unwrap();
        std::fs::write(camie_dir.join("camie-tagger-v2.onnx"), vec![0u8; 1024]).unwrap();
        std::fs::write(camie_dir.join("camie-tagger-v2-metadata.json"), b"{}").unwrap();
        assert!(!ModelId::CamieTaggerV2.is_installed(tmp.path()));

        // PixAI v1.0 must require `model_fp16_mha.onnx` (or full `model.onnx`), not plain `model_fp16.onnx`
        let pixai_dir = tmp.path().join("pixai_v1");
        std::fs::create_dir_all(&pixai_dir).unwrap();
        std::fs::write(pixai_dir.join("selected_tags.csv"), b"tag_id,name,category\n0,1girl,0\n").unwrap();
        std::fs::write(pixai_dir.join("model_fp16.onnx"), vec![0u8; 17 * 1024 * 1024]).unwrap();
        assert!(!ModelId::PixaiTaggerV1.is_installed(tmp.path()));
        std::fs::write(pixai_dir.join("model_fp16_mha.onnx"), vec![0u8; 17 * 1024 * 1024]).unwrap();
        assert!(ModelId::PixaiTaggerV1.is_installed(tmp.path()));

        // Verify `.part` paths never collide between `.onnx` and `.onnx_data`
        assert_ne!(
            part_file_path(&giant_dir.join("vision_model_fp16.onnx")),
            part_file_path(&giant_dir.join("vision_model_fp16.onnx_data"))
        );
    }
}
