use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuVramInfoDto {
    /// Full DXGI adapter description, e.g. "NVIDIA GeForce RTX 4070"
    pub adapter_name: String,
    /// Compact display label for the VRAM bar, e.g. "RTX 4070" or "RX 7800 XT"
    pub short_name: String,
    /// Dedicated GPU VRAM in bytes (or shared memory budget on unified-memory iGPUs/APUs)
    pub total_vram_bytes: u64,
    /// Live video memory currently used by this TagAll process in bytes (via IDXGIAdapter3::QueryVideoMemoryInfo)
    pub process_vram_bytes: u64,
    /// True when total_vram_bytes comes from shared unified system memory (APU / iGPU with < 512 MB dedicated)
    pub is_unified_memory: bool,
    /// Hardware DXGI adapter index selected (matches DirectML device_id)
    #[serde(skip)]
    pub device_id: i32,
}

pub fn shorten_gpu_name(full: &str) -> String {
    let mut s = full.trim().to_string();
    for prefix in [
        "NVIDIA GeForce ",
        "NVIDIA ",
        "AMD Radeon(TM) ",
        "AMD Radeon ",
        "Intel(R) Arc(TM) ",
        "Intel(R) ",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            if !rest.trim().is_empty() {
                s = rest.trim().to_string();
                break;
            }
        }
    }
    if let Some(rest) = s.strip_suffix(" Graphics") {
        if rest.trim().len() >= 3 {
            s = rest.trim().to_string();
        }
    }
    s
}

#[cfg(target_os = "windows")]
pub fn query_dxgi_gpu_vram() -> Option<GpuVramInfoDto> {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIAdapter1, IDXGIAdapter3, IDXGIFactory1,
        DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
        DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO,
    };

    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut best: Option<(i32, IDXGIAdapter1, String, u64, u64)> = None;

        let mut idx: u32 = 0;
        while let Ok(adapter) = factory.EnumAdapters1(idx) {
            let cur_idx = idx;
            idx += 1;

            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            // Skip Microsoft Basic Render Driver / WARP software adapters
            if (desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32)) != 0 {
                continue;
            }

            let nul_pos = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..nul_pos])
                .trim()
                .to_string();
            if name.is_empty() {
                continue;
            }

            let dedicated = desc.DedicatedVideoMemory as u64;
            let shared = desc.SharedSystemMemory as u64;

            let replace = match &best {
                None => true,
                // Prefer discrete GPU with highest DedicatedVideoMemory; break ties by SharedSystemMemory
                Some((_, _, _, best_ded, best_shared)) => {
                    (dedicated, shared) > (*best_ded, *best_shared)
                }
            };

            if replace {
                best = Some((cur_idx as i32, adapter, name, dedicated, shared));
            }
        }

        let (device_id, adapter, adapter_name, dedicated, shared) = best?;
        let is_unified_memory = dedicated < 512 * 1024 * 1024 && shared > dedicated;
        let total_vram_bytes = if is_unified_memory {
            shared
        } else {
            dedicated
        };

        if total_vram_bytes == 0 {
            return None;
        }

        let mut process_vram_bytes = 0u64;
        if let Ok(adapter3) = adapter.cast::<IDXGIAdapter3>() {
            let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            let seg = if is_unified_memory {
                DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL
            } else {
                DXGI_MEMORY_SEGMENT_GROUP_LOCAL
            };
            if adapter3.QueryVideoMemoryInfo(0, seg, &mut info).is_ok() {
                process_vram_bytes = info.CurrentUsage;
            }
        }

        let short_name = shorten_gpu_name(&adapter_name);
        Some(GpuVramInfoDto {
            adapter_name,
            short_name,
            total_vram_bytes,
            process_vram_bytes,
            is_unified_memory,
            device_id,
        })
    }
}

#[cfg(not(target_os = "windows"))]
pub fn query_dxgi_gpu_vram() -> Option<GpuVramInfoDto> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shorten_gpu_name() {
        assert_eq!(
            shorten_gpu_name("NVIDIA GeForce RTX 4070"),
            "RTX 4070"
        );
        assert_eq!(
            shorten_gpu_name("AMD Radeon RX 7800 XT"),
            "RX 7800 XT"
        );
        assert_eq!(
            shorten_gpu_name("AMD Radeon(TM) 780M Graphics"),
            "780M"
        );
        assert_eq!(
            shorten_gpu_name("Intel(R) Arc(TM) A770 Graphics"),
            "A770"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn test_dxgi_query_does_not_panic() {
        let info = query_dxgi_gpu_vram();
        if let Some(gpu) = info {
            assert!(!gpu.adapter_name.is_empty());
            assert!(!gpu.short_name.is_empty());
            assert!(gpu.total_vram_bytes > 0);
        }
    }
}
