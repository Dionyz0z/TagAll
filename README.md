<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./tagall-logo/banner-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="./tagall-logo/banner-light.png" />
    <img alt="TagAll — Local AI image tagger, hybrid search & Booru-style renamer" src="./tagall-logo/banner-dark.png" width="100%" />
  </picture>
</p>

<p align="center">
  <b>Organize, auto-tag, and search your messy image, meme, screenshot & art folders — 100% locally.</b><br />
  No cloud. No Python setup. No extra files dumped into your folders.
</p>

<p align="center">
  <img alt="TagAll Desktop App Preview" src="./docs/app-preview.jpg" width="100%" />
</p>

## Quick Start

1. Download the latest installer (`.exe` / `.msi`) or standalone **`portable.zip`** from [**Releases**](../../releases).
2. Launch **TagAll** and add any existing image folder (your files stay right where they are).
3. Open **Settings → AI Models** to download the local models once — then tag individual images, selections, or whole folders whenever you want.

> **Portable Mode:** The `*-portable.zip` build runs completely standalone (database, thumbnails, and AI models stay inside `./data/` next to `TagAll.exe` — nothing written to your OS).

---

## What It Does

- **Actually understands messy folders:** Auto-tags art, anime, characters, memes, and screenshots — and lets you search by **tags**, **text inside images (OCR)**, or **plain-language meaning** (English & German).
- **No spammy tags:** High-confidence tags are searchable right away, while uncertain guesses stay dimmed as one-click suggestions. Adjust strictness anytime via live sliders without re-scanning your images.
- **Keeps your folders clean:** Works in-place without moving files or cluttering your folders with `.txt` / `.xmp` sidecars.
- **Built for browsing, not camera rolls:** Smooth masonry gallery (no cropped heads on portrait images), custom **Smart Views**, NSFW blur/filter, similar-image search, color palettes, right-click menu, and an English / German UI.
- **Smart Booru-Style Renamer (with 1-Click Undo):** Turn ugly hashes or `Screenshot_2026...png` into clean filenames like `21009_1girl_animal_ears_bangs_black_hair_blush.png` — with live preview and instant batch rollback.
- **Runs on almost any Windows GPU:** Works out of the box on **NVIDIA, AMD, and Intel** GPUs (no CUDA or ROCm install needed). Measured under **3.5 GB peak VRAM** with all models loaded (smallest models), includes a **Free VRAM** button, and falls back to CPU automatically.

## Requirements

- **OS:** Windows 10 / 11 (64-bit)
- **GPU:** Any DirectX 12 GPU (NVIDIA, AMD, or Intel) with **4 GB+ VRAM** (automatic CPU fallback included)

> [!NOTE]
> **Windows SmartScreen & Antivirus Warnings**
>
> The prebuilt binaries are **not code-signed**, as code-signing certificates are expensive for independent open-source projects. Windows SmartScreen or antivirus tools may flag the executable as unrecognized.
>
> - **SmartScreen:** Click **More info** → **Run anyway**.
> - **Prefer not to run prebuilt binaries?** Inspect the source code and build it yourself below.

---

<details>
<summary><b>Under the Hood (AI Models, Architecture & Building from Source)</b></summary>

### Stack & Local AI Pipelines
Built with **Rust + Tauri v2**, **React + TypeScript**, **SQLite (FTS5)**, and **ONNX Runtime (`ort` v2 via DirectML)**:

1. **Art / Anime / General Tagging — CAFormer B36 (`caformer_b36.dbv4-full`):** 12,476 Danbooru v4 tags in `snake_case` (characters, traits, outfits, NSFW rating).
2. **Semantic Search & Zero-Shot Meme/Custom Tags — SigLIP 2 Presets (`Base` up to `Giant` & `So400m 512px`):** Multilingual embeddings (EN & DE) for meaning search, visual similarity search, and 180+ zero-shot meme/gaming/real-world concepts + user-editable `custom_tags.txt` (0 MB extra VRAM).
3. **Text Recognition — PP-OCRv6s / Latin:** 50-language local OCR for memes, comics, tweets, and screenshots (with per-line/full clear and noise filtering).

### Technical Highlights
- **Live threshold reclassification:** Predictions `≥ 0.15` are persisted in SQLite so threshold sliders reclassify the whole library via SQL in milliseconds without re-running ONNX.
- **In-place tracking:** SHA-256 content tracking + filesystem watching keeps tags attached across moves and renames.
- **Performance:** Virtualized shortest-column masonry grid using uncropped `640px` `.webp` thumbnails.
- **Perceptual palettes:** OkLab 3D-histogram clustering combining up to 3 dominant colors and 2 saturated accent colors.
- **Batch renamer safety:** Redundant sub-tag deduplication (e.g. drops `teeth` when `sharp_teeth` is present), optional character-tag exclusion, and `batch_id`-based 1-click undo.
- **Releases:** Automated Windows `.exe`, `.msi`, and `*-portable.zip` builds via `.github/workflows/release.yml`.

### Development & Tests

```powershell
# Start TagAll in development mode (loads Visual Studio C++ build env if present):
npm run tauri:dev

# Build frontend only (TypeScript check + Vite bundle):
npm run build

# Build production desktop bundle:
npm run tauri:build

# Run Rust unit tests:
cmd /c scripts\cargo-msvc.bat test --lib --manifest-path src-tauri/Cargo.toml
```
</details>

## License
This project is licensed under the **GNU General Public License v3.0** — see the [LICENSE](./LICENSE) file for details.
