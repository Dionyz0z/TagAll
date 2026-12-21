# TagAll

Lokaler KI-Bild-Tagger, Hybrid-Suchmaschine (Tags, OCR & Bedeutung) und Booru-Style Renamer in **nativem Rust + Tauri v2** mit **ONNX Runtime (DirectML GPU)**.

## Features

- **100 % Lokal & Privat**: Alle Modelle laufen lokal über ONNX Runtime (`ort` v2 mit `DirectML`-GPU-Beschleunigung für DirectX-12-Grafikkarten wie Nvidia RTX (4GB VRAM) sowie automatischem CPU-Fallback).
- **3 Modulare KI-Pipelines (wie in Refern)**:
  1. **CAFormer B36 (`caformer_b36.dbv4-full`)**: 12.476 Danbooru-v4-Tags im `snake_case`-Stil (`1girl`, `animal_ears`, `bangs`, `black_hair`, `blush`, Charaktere & NSFW-Rating).
  2. **SigLIP 2 Base (`384×384`)**: Zweisprachige semantische Bedeutungssuche auf Deutsch & Englisch (`768-D` Vektoren) + Zero-Shot-Tags für Memes, Screenshots und Fotos.
  3. **PP-OCRv6s / Latin**: Lokale Texterkennung inkl. deutscher Umlaute (`ä, ö, ü, ß`) für Memes, Sprechblasen und Screenshots.
- **In-Place Ordnerüberwachung**: Deine Bilder bleiben in deinen bestehenden Ordnern (inkl. Live-File-Watcher und SHA-256-Erkennung bei verschobenen Dateien).
- **Refern-Style 2-Stufen-Vorschläge**:
  - *Durchsuchbare Vorschläge* (sofort in der Suche auffindbar, per `+` bestätigen oder per `×` verwerfen)
  - *Unsicherere Ideen (nicht in der Suche)*
- **Smart Booru-Renamer mit 1-Klick-Batch-Undo**:
  - Benennt Bilder einzeln, im Batch (mit Live-Vorschau) oder optional automatisch pro Ordner um, z. B.:
    `21009_1girl_animal_ears_bangs_black_hair_blush.png`
  - Jede Einzel- und Batch-Umbenennung wird mit `batch_id` in SQLite protokolliert und lässt sich per 1-Klick rückgängig machen.

## Entwicklung & Start

```powershell
# Entwicklungsmodus starten (mit Visual Studio 18 C++ Umgebung):
cmd /c "scripts\cargo-msvc.bat tauri dev"
# bzw. über npm:
npm run tauri:dev

# Rust Unit-Tests ausführen:
cmd /c "scripts\cargo-msvc.bat test --manifest-path src-tauri/Cargo.toml"
```
