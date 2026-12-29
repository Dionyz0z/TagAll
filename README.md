<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./tagall-logo/banner-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="./tagall-logo/banner-light.png" />
    <img alt="TagAll - Local AI image tagger, hybrid search & Booru-style renamer" src="./tagall-logo/banner-dark.png" width="100%" />
  </picture>
</p>

<p align="center">
  <b>Organize, auto-tag, and search your messy image, meme, screenshot & art folders - 100% locally.</b><br />
  No cloud. No Python setup. No extra files dumped into your folders.
</p>

<p align="center">
  <a href="https://dionyz0z.github.io/TagAll/"><b>Website</b></a> &middot;
  <a href="../../releases/latest"><b>Latest Release</b></a> &middot;
  <a href="../../issues"><b>Report Issue</b></a> &middot;
  <a href="./LICENSE"><b>GPL-3.0 License</b></a>
</p>

<p align="center">
  <img alt="TagAll Desktop App Preview" src="./docs/app-preview.jpg" width="100%" />
</p>

## Quick Start

1. Download the latest Windows installer (`-setup.exe` / `.msi`) or standalone **`portable.zip`** from [**Releases**](../../releases/latest).
2. Launch **TagAll** and add any existing image folder (your files stay untouched right where they are).
3. Open **Settings -> AI Models** to pick and download your local models once, then tag individual images, selections, or entire folders offline whenever you want.

> **Portable Mode:** The `*-portable.zip` build runs completely standalone (SQLite database, WebP thumbnails, and AI models stay inside `./data/` next to `TagAll.exe` - nothing written to `%APPDATA%`). Installer builds also include a built-in update check in **Settings -> General**.

---

## What It Does

- **4 selectable Art & Booru taggers (with 1-click model swap):** Choose between **CAFormer B36** (fast default), **WD EVA02-Large v3** (SmilingWolf curated precision), **Camie Tagger v2** (70k+ Danbooru vocabulary), or **PixAI Tagger v1.0** (1008px high-detail character/IP & style tags). Switch presets anytime via a fast tagger-only re-scan without losing manual tags, OCR text, or embeddings.
- **Hybrid Tag, OCR & Meaning Search (EN & DE):** Combine Booru tags (`1girl smile -explicit`, including compound/digit-prefixed matching so `girl` finds `1girl` and `catgirl`, plus emoticon tags like `^_^`), recognized text inside images (`ocr:meme`), visual similarity (**Find Similar**), and multilingual **SigLIP 2** meaning search (`Base` up to `So400m 512px` & `Giant`). Clicking **Meaning** preloads only the lightweight text encoder while you type.
- **Zero-noise curation, aliases & custom tags:** High-confidence predictions become searchable right away while uncertain guesses stay dimmed as one-click suggestions. Adjust confidence sliders live in milliseconds without re-running AI, merge/rename or blacklist tags from the sidebar, map tag aliases (e.g. `fake_screenshot = screenshot`), and define your own zero-shot concepts in `custom_tags.txt` (0 MB extra VRAM).
- **Keeps your folders clean:** Works strictly in-place without copying files into a proprietary vault or littering your folders with `.txt` or `.xmp` sidecars. SHA-256 content tracking + live folder watching keep tags attached across moves and renames.
- **Built for browsing, not camera rolls:** Virtualized uncropped masonry gallery (no cropped heads on portrait art), resizable & collapsible sidebars (`Ctrl+B` / `Ctrl+I`), zoomable detail canvas with clickable OCR overlays, custom **Smart Views**, NSFW blur/safe-mode toggles, OkLab color palettes, and an English / German UI.
- **Smart Booru-Style Batch Renamer (with 1-Click Undo):** Turn random hashes or `Screenshot_2026...png` into clean filenames like `21009_1girl_animal_ears_bangs_black_hair_blush.png` - with redundant sub-tag deduplication, optional character-tag exclusion, live collision-safe preview, and instant batch rollback.
- **DirectML GPU acceleration + live VRAM monitor:** Runs out of the box on **NVIDIA, AMD, and Intel** DirectX 12 GPUs (no CUDA or ROCm setup). Peaks at **~2.0 GB VRAM** with the default preset stack, shows live system-wide + TagAll GPU VRAM usage with a traffic-light budget bar in Settings, auto-unloads after 90s idle, includes a 1-click **Free VRAM** button, and falls back to CPU automatically.

## Requirements

- **OS:** Windows 10 / 11 (64-bit)
- **GPU:** Any DirectX 12 GPU (NVIDIA, AMD, or Intel) with **4 GB+ VRAM** recommended (automatic CPU fallback included)

> [!NOTE]
> **Windows SmartScreen & Antivirus Warnings**
>
> Prebuilt release binaries are built transparently via GitHub Actions ([`release.yml`](./.github/workflows/release.yml)) and are **not commercially code-signed**, as code-signing certificates are costly for independent open-source projects. Windows SmartScreen may flag new releases as unrecognized.
>
> - **SmartScreen:** Click **More info** -> **Run anyway**.
> - **Prefer building yourself?** Inspect the source and compile locally below.

---

<details>
<summary><b>Local AI Models & Calibrated DirectML VRAM Usage</b></summary>

All models download directly inside **Settings -> AI Models** (with custom model folder support) and run 100% offline via ONNX Runtime + DirectML (`FP16` / fused MultiHeadAttention where supported):

### 1. Art, Anime & General Booru Taggers (pick 1 active)

| Preset | Resolution | Vocabulary | Disk | Loaded VRAM | Best For |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **CAFormer B36** *(default)* | 384 px | 12,476 tags | ~0.27 GB | **~0.6 GB** | Fastest everyday tagging on 4-6 GB GPUs |
| **WD EVA02-Large v3** *(FP16)* | 448 px | 10,861 tags | ~0.60 GB | **~1.1 GB** | Clean, high-precision SmilingWolf Booru tags |
| **Camie Tagger v2** | 512 px | 70,527 tags | ~0.79 GB | **~1.4 GB** | Rare characters, artists & niche franchises |
| **PixAI Tagger v1.0** *(FP16 MHA)* | 1008 px | 30,877 tags | ~0.95 GB | **~1.8 GB** | Highest fine-detail, IP & `style` accuracy |

### 2. Multilingual Semantic Search & Zero-Shot Concepts (pick 1 active)

| Preset | Embedding | Resolution | Disk | Loaded VRAM (Full)* | Notes |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **SigLIP 2 Base** *(default)* | 768-D | 384 px | ~0.75 GB | **~1.1 GB** | Fast EN/DE meaning search & similarity |
| **SigLIP 2 Large** | 1024-D | 384 px | ~1.76 GB | **~2.5 GB** | Stronger multilingual nuance, moderate VRAM |
| **SigLIP 2 So400m** | 1152-D | 384 px | ~2.28 GB | **~3.2 GB** | Sweet spot quality & speed on 8 GB+ GPUs |
| **SigLIP 2 So400m, 512 px** | 1152-D | 512 px | ~2.28 GB | **~3.8 GB** | Finer small-detail & UI recognition |
| **SigLIP 2 Giant** | 1536-D | 384 px | ~3.75 GB | **~5.4 GB** | Maximum retrieval quality for 12 GB+ GPUs |

*\*During `Meaning` text search alone, TagAll loads only the SigLIP 2 text encoder (roughly 25-35% of full model VRAM) and loads the vision encoder only when indexing images.*

### 3. Local OCR (Memes, Comics & Screenshots)

| Model | Languages | Disk | Loaded VRAM | Role |
| :--- | :---: | :---: | :---: | :--- |
| **PP-OCRv6s / Latin** | 50 languages | ~25 MB | **~0.3 GB** | Reads meme captions, dialogue & UI text; also gates UI/screenshot zero-shot tags so clean art avoids false screenshot tags |

</details>

<details>
<summary><b>Architecture & Building from Source</b></summary>

### Stack & Technical Highlights
Built with **Rust + Tauri v2**, **React 19 + TypeScript + Tailwind CSS v4**, **SQLite (FTS5)**, and **ONNX Runtime (`ort` v2 via DirectML)**:

- **Instant threshold reclassification:** All auto-tag predictions `>= 0.15` are stored in SQLite (`confirmed`, `searchable_suggestion`, `uncertain_idea`, `hidden`), allowing separate General and Character threshold sliders to reclassify the entire library via SQL in milliseconds.
- **Per-model embedding isolation:** `image_embeddings` and the in-memory L2-normalized cosine `VectorIndex` isolate vectors by `model_id` & dimension so switching SigLIP 2 presets preserves previously computed embeddings.
- **Hybrid lexical + compound FTS5 search:** Custom FTS5 token expansion indexes exact Booru tags alongside digit-split roots (`1girl` -> `1girl girl` while keeping short IDs like `2b`, `a2`, `3d` intact) plus a `>= 4`-char compound substring fallback (`catgirl`, `swimsuit`).
- **Live DXGI + PDH GPU telemetry:** Queries per-adapter dedicated GPU memory via DXGI (`QueryVideoMemoryInfo`) and Windows PDH GPU Process Memory counters to distinguish TagAll's VRAM from other running apps.
- **Virtualized masonry & perceptual palettes:** Shortest-column masonry grid backed by uncropped `640px` `.webp` thumbnails and OkLab 3D-histogram dominant + accent color extraction.

### Prerequisites (Building Locally on Windows)
- **Node.js** 20+ (`npm`)
- **Rust** stable (`x86_64-pc-windows-msvc`)
- **Visual Studio 2022 / 2026 Build Tools** with the *Desktop development with C++* workload

### Development & Tests

```powershell
# Install frontend dependencies:
npm install

# Start TagAll in development mode (auto-detects MSVC environment):
npm run tauri:dev

# Typecheck + build frontend production bundle:
npm run build

# Build production Windows installer & bundle (copies DirectML.dll automatically):
npm run tauri:build

# Run Rust unit test suite:
.\scripts\cargo-msvc.bat test --lib --manifest-path src-tauri/Cargo.toml
```
</details>

## License
This project is licensed under the **GNU General Public License v3.0** - see the [LICENSE](./LICENSE) file for details.
