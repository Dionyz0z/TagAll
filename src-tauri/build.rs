fn stage_directml_dll() {
    #[cfg(target_os = "windows")]
    {
        use std::path::{Path, PathBuf};

        let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") else {
            return;
        };
        let res_dir = Path::new(&manifest_dir).join("resources");
        let _ = std::fs::create_dir_all(&res_dir);
        let dest = res_dir.join("DirectML.dll");

        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(out_dir) = std::env::var("OUT_DIR") {
            let mut cur = Path::new(&out_dir);
            for _ in 0..4 {
                if let Some(parent) = cur.parent() {
                    candidates.push(parent.join("DirectML.dll"));
                    cur = parent;
                }
            }
        }
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let dfbin = Path::new(&local_app_data)
                .join("ort.pyke.io")
                .join("dfbin")
                .join("x86_64-pc-windows-msvc");
            if let Ok(entries) = std::fs::read_dir(dfbin) {
                for entry in entries.flatten() {
                    candidates.push(entry.path().join("DirectML.dll"));
                }
            }
        }

        for src in candidates {
            let Ok(src_meta) = std::fs::metadata(&src) else {
                continue;
            };
            if !src_meta.is_file() || src_meta.len() < 100_000 {
                continue;
            }
            let already_matches = std::fs::metadata(&dest)
                .map(|m| m.is_file() && m.len() == src_meta.len())
                .unwrap_or(false);
            if !already_matches {
                let _ = std::fs::copy(&src, &dest);
            }
            break;
        }
    }
}

fn main() {
    stage_directml_dll();
    tauri_build::build()
}
