use anyhow::{anyhow, Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelId {
    CaformerB36,
    Siglip2Base,
    PpOcrV6s,
}

impl ModelId {
    pub fn all() -> [ModelId; 3] {
        [
            ModelId::CaformerB36,
            ModelId::Siglip2Base,
            ModelId::PpOcrV6s,
        ]
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ModelId::CaformerB36 => "caformer_b36",
            ModelId::Siglip2Base => "siglip2_base",
            ModelId::PpOcrV6s => "pp_ocrv6s",
        }
    }

    pub fn from_id(s: &str) -> Result<Self> {
        match s {
            "caformer_b36" => Ok(ModelId::CaformerB36),
            "siglip2_base" => Ok(ModelId::Siglip2Base),
            "pp_ocrv6s" => Ok(ModelId::PpOcrV6s),
            _ => Err(anyhow!("Unbekannte Modell-ID: {s}")),
        }
    }

    pub fn folder_name(&self) -> &'static str {
        self.as_str()
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ModelId::CaformerB36 => "CAFormer B36 (Art & Anime/NSFW Tagger)",
            ModelId::Siglip2Base => "SigLIP 2 Base 384px (Bedeutungssuche & Meme-Tags)",
            ModelId::PpOcrV6s => "PP-OCRv6s / Latin (Texterkennung & Memes inkl. Umlaute)",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            ModelId::CaformerB36 => {
                "12.476 Danbooru-v4-Tags im snake_case-Stil (Charaktere, Kleidung, Merkmale, NSFW-Rating)."
            }
            ModelId::Siglip2Base => {
                "Multilinguale 768-D Vektorsuche (Deutsch & Englisch) + Zero-Shot-Tags für Memes, Screenshots und Fotos."
            }
            ModelId::PpOcrV6s => {
                "Liest Text in Memes, Comics, Sprechblasen und UI-Screenshots inkl. deutscher Umlaute (ä, ö, ü, ß)."
            }
        }
    }

    pub fn approx_size_mb(&self) -> u32 {
        match self {
            ModelId::CaformerB36 => 270,
            ModelId::Siglip2Base => 385,
            ModelId::PpOcrV6s => 25,
        }
    }

    pub fn is_installed(&self, models_root: &Path) -> bool {
        let dir = models_root.join(self.folder_name());
        match self {
            ModelId::CaformerB36 => {
                dir.join("model.onnx").is_file() && dir.join("selected_tags.csv").is_file()
            }
            ModelId::Siglip2Base => {
                let has_vis = dir.join("vision_model.onnx").is_file()
                    || dir.join("vision_model_fp16.onnx").is_file();
                let has_txt = dir.join("text_model.onnx").is_file()
                    || dir.join("text_model_fp16.onnx").is_file();
                has_vis && has_txt && dir.join("tokenizer.json").is_file()
            }
            ModelId::PpOcrV6s => {
                let has_dict = dir.join("rec.yml").is_file() || dir.join("dict.txt").is_file();
                dir.join("det.onnx").is_file() && dir.join("rec.onnx").is_file() && has_dict
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfoDto {
    pub id: String,
    pub name: String,
    pub description: String,
    pub approx_size_mb: u32,
    pub installed: bool,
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

pub fn list_models_status(models_root: &Path) -> Vec<ModelInfoDto> {
    ModelId::all()
        .into_iter()
        .map(|m| {
            let dir = models_root.join(m.folder_name());
            ModelInfoDto {
                id: m.as_str().to_string(),
                name: m.display_name().to_string(),
                description: m.description().to_string(),
                approx_size_mb: m.approx_size_mb(),
                installed: m.is_installed(models_root),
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

async fn list_hf_repo_files(client: &reqwest::Client, repo: &str, subpath: Option<&str>) -> Result<Vec<String>> {
    let url = match subpath {
        Some(sub) if !sub.is_empty() => format!("https://huggingface.co/api/models/{repo}/tree/main/{sub}"),
        _ => format!("https://huggingface.co/api/models/{repo}/tree/main"),
    };
    let resp = client
        .get(&url)
        .header("User-Agent", "TagAll-Desktop/0.1")
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(anyhow!("HF API Status {} für {}", resp.status(), url));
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
        .with_context(|| format!("Download fehlgeschlagen: {url}"))?;

    if !resp.status().is_success() {
        return Err(anyhow!(
            "HTTP {} beim Laden von {url}",
            resp.status()
        ));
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
            let root_files = list_hf_repo_files(&client, repo, None).await.unwrap_or_default();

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

        ModelId::Siglip2Base => {
            let repo = "onnx-community/siglip2-base-patch16-384-ONNX";
            let onnx_files = list_hf_repo_files(&client, repo, Some("onnx")).await?;

            // Prefer fp16 weights if present for fast GPU DirectML execution & half download size, fallback to fp32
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
                &client,
                id_str,
                repo,
                vision_remote,
                &target_dir.join(&vision_local_name),
                &mut on_progress,
            )
            .await?;

            // Check companion .onnx_data external weights file
            let vision_data_remote = format!("{vision_remote}_data");
            if onnx_files.iter().any(|f| f == &vision_data_remote) {
                download_hf_file(
                    &client,
                    id_str,
                    repo,
                    &vision_data_remote,
                    &target_dir.join(format!("{vision_local_name}_data")),
                    &mut on_progress,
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
                &client,
                id_str,
                repo,
                text_remote,
                &target_dir.join(&text_local_name),
                &mut on_progress,
            )
            .await?;

            let text_data_remote = format!("{text_remote}_data");
            if onnx_files.iter().any(|f| f == &text_data_remote) {
                download_hf_file(
                    &client,
                    id_str,
                    repo,
                    &text_data_remote,
                    &target_dir.join(format!("{text_local_name}_data")),
                    &mut on_progress,
                )
                .await?;
            }

            download_hf_file(
                &client,
                id_str,
                repo,
                "tokenizer.json",
                &target_dir.join("tokenizer.json"),
                &mut on_progress,
            )
            .await?;

            let _ = download_hf_file(
                &client,
                id_str,
                repo,
                "preprocessor_config.json",
                &target_dir.join("preprocessor_config.json"),
                &mut on_progress,
            )
            .await;
        }

        ModelId::PpOcrV6s => {
            // Try official PaddlePaddle PP-OCRv6_small ONNX repositories first (inference.onnx + inference.yml)
            let det_repo_v6 = "PaddlePaddle/PP-OCRv6_small_det_onnx";
            let rec_repo_v6 = "PaddlePaddle/PP-OCRv6_small_rec_onnx";

            let v6_available = list_hf_repo_files(&client, det_repo_v6, None)
                .await
                .map(|files| files.iter().any(|f| f == "inference.onnx"))
                .unwrap_or(false)
                && list_hf_repo_files(&client, rec_repo_v6, None)
                    .await
                    .map(|files| files.iter().any(|f| f == "inference.onnx") && files.iter().any(|f| f == "inference.yml"))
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
                // Verified fallback: monkt/paddleocr-onnx PP-OCRv5 + Latin dictionary (32 languages incl. German äöüß)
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
