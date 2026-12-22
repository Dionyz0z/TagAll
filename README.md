<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./tagall-logo/banner-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="./tagall-logo/banner-light.png" />
    <img alt="TagAll — Local AI image tagger, hybrid search & Booru-style renamer" src="./tagall-logo/banner-dark.png" width="100%" />
  </picture>
</p>

Local AI image tagger, hybrid search engine (tags, OCR & semantic meaning), and smart Booru-style renamer built with **native Rust + Tauri v2** and **ONNX Runtime (DirectML GPU)**.

<p align="center">
  <img alt="TagAll Desktop App Preview" src="./docs/app-preview.jpg" width="100%" />
</p>

## Features

- **100% Local & Private**: Runs locally via ONNX Runtime (`ort` v2 with `DirectML` GPU acceleration for DirectX 12 GPUs 
Windows 10/11 · GPU-accelerated on NVIDIA, AMD & Intel (DirectML, no CUDA/ROCm required) · 4 GB+ VRAM (6–8 GB recommended) + automatic CPU fallback. 
Images never leave your PC!
- **Manual-First Tagging**: Adding a folder indexes files, dimensions, thumbnails, and color palettes immediately without starting unwanted AI tagging. Tag a single image, your selection, or the current view on demand — with a live Stop button for the queue.
- **3 Modular Local AI Pipelines**:
  1. **CAFormer B36 (`caformer_b36.dbv4-full`)**: 12,476 Danbooru v4 tags in `snake_case` (characters, outfits, traits, NSFW rating).
  2. **SigLIP 2 Base (`384×384`)**: Multilingual 768-D semantic search (English & German) + zero-shot tags for memes, screenshots, and photos.
  3. **PP-OCRv6s / Latin**: Local text recognition across 50 languages for memes, comics, speech bubbles, and screenshots (with per-line and full OCR deletion + single-letter noise filtering).
- **Live Confidence Thresholds**: All AI predictions `≥ 0.15` are stored in SQLite. Adjust General & Character thresholds directly in **Settings → Tagging** to reclassify your entire library instantaneously via SQL without re-running ONNX.
- **Virtualized Masonry Gallery**: True shortest-column masonry using each image's real aspect ratio, rendering compact `640px` uncropped `.webp` thumbnails with viewport virtualization (only visible cards mounted in the DOM) for smooth scrolling across thousands of images.
- **Custom Dark Context Menu & OS Integration**:
  - Frameless dark window titlebar with native minimize, maximize/restore, and close controls.
  - Right-click any image for **Copy Image**, **Find Similar (SigLIP 2)**, **Show in Explorer**, **Re-tag**, **Rename**, and **Move to Recycle Bin**.
- **Perceptual Color Palette**: OkLab 3D-histogram clustering combining up to 3 dominant surface colors and up to 2 saturated accent colors (with 1-click single or library-wide recalculation + cache-busted thumbnail refresh).
- **Smart Booru Renamer with 1-Click Batch Undo**:
  - Rename single images or batches with live preview (e.g. `21009_1girl_animal_ears_bangs_black_hair_blush.png`).
  - Automatic redundant sub-tag removal (e.g. keeps `sharp_teeth`, drops redundant `teeth`) and optional character-tag exclusion.
  - Every rename batch is recorded with a `batch_id` for 1-click rollback.
- **Settings, Library Reset & Languages**: Unified Settings modal (**General**, **AI Models**, **Tagging**, **Library**) with safe **Clear database** reset (leaves downloaded ONNX models untouched) and **English (default)** / **German (`Deutsch`)** interface languages.
- **In-Place Folder Watching, Portable `.zip` & Automated Releases**: Keeps files in your existing folders with SHA-256 move/rename tracking and live filesystem watching; supports a 100% standalone **Portable Mode** (place `portable.txt` next to `TagAll.exe` — included in the `*-portable.zip` release — to store database, thumbnails, AI models, and WebView2 profile locally inside `./data/` with zero OS footprint); ships a GitHub Actions release workflow (`.github/workflows/release.yml`) that builds Windows `.exe`, `.msi`, and `*-portable.zip` releases automatically.

> [!NOTE]
> **Windows SmartScreen & Antivirus False Positives**
>
> The prebuilt `.exe` is **not code-signed**, as code-signing certificates are expensive for independent open-source projects. Because of this, Windows SmartScreen or certain antivirus tools may flag the executable as unrecognized or report a false positive.
>
> - **Windows SmartScreen:** Click **More info** → **Run anyway**.
> - **Transparency:** If you prefer not to run prebuilt binaries, feel free to inspect the source code and build it yourself.

## Development & Tests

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

## License

This project is licensed under the **GNU General Public License v3.0** — see the [LICENSE](./LICENSE) file for details.
