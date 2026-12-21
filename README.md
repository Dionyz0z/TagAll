# TagAll

Local AI image tagger, hybrid search engine (tags, OCR & semantic meaning), and smart Booru-style renamer built with **native Rust + Tauri v2** and **ONNX Runtime (DirectML GPU)**.

## Features

- **100% Local & Private**: Runs locally via ONNX Runtime (`ort` v2 with `DirectML` GPU acceleration for DirectX 12 GPUs such as NVIDIA RTX (4GB VRAM) and automatic CPU fallback). Images never leave your PC.
- **Manual-First Tagging**: Adding a folder indexes files, dimensions, thumbnails, and color palettes immediately without starting unwanted AI tagging. Tag a single image, your selection, or the current view on demand — with a live Stop button for the queue.
- **3 Modular Local AI Pipelines**:
  1. **CAFormer B36 (`caformer_b36.dbv4-full`)**: 12,476 Danbooru v4 tags in `snake_case` (characters, outfits, traits, NSFW rating).
  2. **SigLIP 2 Base (`384×384`)**: Multilingual 768-D semantic search (English & German) + zero-shot tags for memes, screenshots, and photos.
  3. **PP-OCRv6s / Latin**: Local text recognition across 50 languages for memes, comics, speech bubbles, and screenshots (with per-line and full OCR deletion + single-letter noise filtering).
- **Live Confidence Thresholds**: All AI predictions `≥ 0.15` are stored in SQLite. Adjust General & Character thresholds directly in **Settings → Tagging** to reclassify your entire library instantaneously via SQL without re-running ONNX.
- **True Masonry Gallery**: Uses each image's real aspect ratio with 640px uncropped thumbnails so portrait images never get cropped.
- **Perceptual Color Palette**: OkLab 3D-histogram clustering combining up to 3 dominant surface colors and up to 2 saturated accent colors (with 1-click single or library-wide recalculation).
- **Smart Booru Renamer with 1-Click Batch Undo**:
  - Rename single images or batches with live preview (e.g. `21009_1girl_animal_ears_bangs_black_hair_blush.png`).
  - Automatic redundant sub-tag removal (e.g. keeps `sharp_teeth`, drops redundant `teeth`) and optional character-tag exclusion.
  - Every rename batch is recorded with a `batch_id` for 1-click rollback.
- **Settings & Languages**: Unified Settings modal (**General**, **AI Models**, **Tagging**, **Library**) with **English (default)** and **German (`Deutsch`)** interface languages.
- **In-Place Folder Watching**: Keeps files in your existing folders with SHA-256 move/rename tracking and live filesystem watching.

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
