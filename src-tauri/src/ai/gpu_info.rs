use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GpuVramInfoDto {
    /// Full DXGI adapter description, e.g. "NVIDIA GeForce RTX 2060 SUPER"
    pub adapter_name: String,
    /// Compact display label for the VRAM bar, e.g. "RTX 2060 SUPER"
    pub short_name: String,
    /// Physical / usable dedicated GPU VRAM in bytes from DXGI DedicatedVideoMemory (or SharedSystemMemory on unified APUs)
    pub total_bytes: u64,
    /// Live video memory currently used by this TagAll process in bytes (DXGI QueryVideoMemoryInfo().CurrentUsage)
    pub app_used_bytes: u64,
    /// System-wide dedicated GPU VRAM used across all processes in bytes (PDH `\GPU Adapter Memory(*)\Dedicated Usage`, fallback to app_used_bytes)
    pub system_used_bytes: u64,
    /// GPU VRAM used by Windows & other applications (`system_used_bytes.saturating_sub(app_used_bytes)`)
    pub other_apps_bytes: u64,
    /// True when total_bytes comes from shared unified system memory (APU / iGPU with < 512 MB dedicated)
    pub is_unified_memory: bool,
    /// Hardware DXGI adapter index selected (matches DirectML device_id)
    #[serde(skip)]
    pub device_id: i32,
}

///Sanitizes and clamps `(app_used_bytes, system_used_bytes, other_apps_bytes)` so invariants
/// `other_apps_bytes + app_used_bytes == system_used_bytes <= total_bytes` always hold without underflow.
pub fn compute_vram_breakdown(
    total_bytes: u64,
    app_raw_bytes: u64,
    pdh_system_bytes: Option<u64>,
) -> (u64, u64, u64) {
    let app_used = if total_bytes > 0 {
        app_raw_bytes.min(total_bytes)
    } else {
        app_raw_bytes
    };

    let raw_system = pdh_system_bytes.unwrap_or(app_used).max(app_used);
    let system_used = if total_bytes > 0 {
        raw_system.min(total_bytes)
    } else {
        raw_system
    };

    let other_apps = system_used.saturating_sub(app_used);
    (app_used, system_used, other_apps)
}

/// Parses `(high_part_u32, low_part_u32)` from a Windows PDH GPU instance name such as
/// `"luid_0x00000000_0x00012A4F_phys_0"` (case-insensitive, supports padded or unpadded hex).
pub fn parse_pdh_instance_luid(instance_name: &str) -> Option<(u32, u32)> {
    let lower = instance_name.to_ascii_lowercase();
    let idx = lower.find("luid_0x")?;
    let after_first_prefix = &lower[idx + "luid_0x".len()..];

    let sep_pos = after_first_prefix.find('_')?;
    let high_hex = &after_first_prefix[..sep_pos];
    if high_hex.is_empty() {
        return None;
    }
    let high = u32::from_str_radix(high_hex, 16).ok()?;

    let rest = after_first_prefix[sep_pos + 1..].strip_prefix("0x")?;
    let low_end = rest
        .find(|c: char| !c.is_ascii_hexdigit())
        .unwrap_or(rest.len());
    let low_hex = &rest[..low_end];
    if low_hex.is_empty() {
        return None;
    }
    let low = u32::from_str_radix(low_hex, 16).ok()?;

    Some((high, low))
}

/// Sums PDH `Dedicated Usage` counter samples matching the target DXGI `AdapterLuid` `(high_part as u32, low_part)`.
pub fn sum_matching_luid_samples<'a, I>(
    samples: I,
    target_luid_high: i32,
    target_luid_low: u32,
) -> Option<u64>
where
    I: IntoIterator<Item = (&'a str, i64)>,
{
    let target = (target_luid_high as u32, target_luid_low);
    let mut matched = false;
    let mut total: u64 = 0;

    for (inst_name, raw_val) in samples {
        if parse_pdh_instance_luid(inst_name) == Some(target) {
            matched = true;
            if raw_val > 0 {
                total = total.saturating_add(raw_val as u64);
            }
        }
    }

    if matched {
        Some(total)
    } else {
        None
    }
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
struct PdhDedicatedVramQuery {
    query: windows::Win32::System::Performance::PDH_HQUERY,
    counter: windows::Win32::System::Performance::PDH_HCOUNTER,
    scratch: Vec<u8>,
}

#[cfg(target_os = "windows")]
// SAFETY: A PDH_HQUERY handle is only ever accessed through `Mutex<GpuMonitor>`, ensuring serialized single-caller access.
unsafe impl Send for PdhDedicatedVramQuery {}

#[cfg(target_os = "windows")]
impl PdhDedicatedVramQuery {
    fn open() -> Option<Self> {
        use windows::core::{w, PCWSTR};
        use windows::Win32::System::Performance::{
            PdhAddEnglishCounterW, PdhCloseQuery, PdhOpenQueryW, PDH_HCOUNTER, PDH_HQUERY,
        };

        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 || query.is_invalid() {
                return None;
            }

            let mut counter = PDH_HCOUNTER::default();
            // CRITICAL: Use PdhAddEnglishCounterW so `\GPU Adapter Memory(*)\Dedicated Usage` works on German & all non-English Windows locales.
            let status = PdhAddEnglishCounterW(
                query,
                w!("\\GPU Adapter Memory(*)\\Dedicated Usage"),
                0,
                &mut counter,
            );
            if status != 0 || counter.is_invalid() {
                let _ = PdhCloseQuery(query);
                return None;
            }

            Some(Self {
                query,
                counter,
                scratch: Vec::with_capacity(4096),
            })
        }
    }

    fn sample_for_luid(&mut self, luid_high: i32, luid_low: u32) -> Option<u64> {
        use windows::Win32::System::Performance::{
            PdhCollectQueryData, PdhGetFormattedCounterArrayW, PDH_CSTATUS_NEW_DATA,
            PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_LARGE, PDH_MORE_DATA,
        };

        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }

            let mut buf_size: u32 = 0;
            let mut item_count: u32 = 0;
            let first = PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_LARGE,
                &mut buf_size,
                &mut item_count,
                None,
            );
            if first != PDH_MORE_DATA && first != 0 {
                return None;
            }
            if buf_size == 0 || item_count == 0 {
                return None;
            }

            let needed = (buf_size as usize) + 64;
            if self.scratch.len() < needed {
                self.scratch.resize(needed, 0);
            }
            let mut actual_size = self.scratch.len() as u32;
            let items_ptr = self.scratch.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;

            let second = PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_LARGE,
                &mut actual_size,
                &mut item_count,
                Some(items_ptr),
            );
            if second != 0 || item_count == 0 {
                return None;
            }

            let slice = std::slice::from_raw_parts(items_ptr, item_count as usize);
            let target = (luid_high as u32, luid_low);
            let mut matched = false;
            let mut sum_bytes: u64 = 0;

            for item in slice {
                if item.szName.is_null() {
                    continue;
                }
                if item.FmtValue.CStatus != PDH_CSTATUS_VALID_DATA
                    && item.FmtValue.CStatus != PDH_CSTATUS_NEW_DATA
                {
                    continue;
                }
                // Decode null-terminated UTF-16 instance name safely
                let mut len = 0usize;
                while len < 512 && *item.szName.0.add(len) != 0 {
                    len += 1;
                }
                let wide = std::slice::from_raw_parts(item.szName.0, len);
                let name = String::from_utf16_lossy(wide);
                if parse_pdh_instance_luid(&name) == Some(target) {
                    matched = true;
                    let val = item.FmtValue.Anonymous.largeValue;
                    if val > 0 {
                        sum_bytes = sum_bytes.saturating_add(val as u64);
                    }
                }
            }

            if matched {
                Some(sum_bytes)
            } else {
                None
            }
        }
    }
}

#[cfg(target_os = "windows")]
impl Drop for PdhDedicatedVramQuery {
    fn drop(&mut self) {
        unsafe {
            if !self.query.is_invalid() {
                let _ = windows::Win32::System::Performance::PdhCloseQuery(self.query);
            }
        }
    }
}

#[cfg(target_os = "windows")]
struct CachedDxgiAdapter {
    device_id: i32,
    luid_high: i32,
    luid_low: u32,
    adapter_name: String,
    short_name: String,
    total_bytes: u64,
    is_unified_memory: bool,
    adapter3: Option<windows::Win32::Graphics::Dxgi::IDXGIAdapter3>,
}

#[cfg(target_os = "windows")]
// SAFETY: IDXGIAdapter3 COM interface is thread-safe (`QueryVideoMemoryInfo` is free-threaded in DXGI 1.4) and guarded by `Mutex<GpuMonitor>`.
unsafe impl Send for CachedDxgiAdapter {}

/// Reusable GPU VRAM monitor holding both the selected DXGI adapter and the English PDH query handle.
pub struct GpuMonitor {
    #[cfg(target_os = "windows")]
    dxgi: Option<CachedDxgiAdapter>,
    #[cfg(target_os = "windows")]
    pdh: Option<PdhDedicatedVramQuery>,
    #[cfg(target_os = "windows")]
    pdh_init_attempted: bool,
}

impl Default for GpuMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuMonitor {
    pub fn new() -> Self {
        #[cfg(target_os = "windows")]
        {
            let dxgi = init_best_dxgi_adapter();
            let pdh = if dxgi.is_some() {
                PdhDedicatedVramQuery::open()
            } else {
                None
            };
            Self {
                dxgi,
                pdh,
                pdh_init_attempted: true,
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            Self {}
        }
    }

    pub fn preferred_device_id(&self) -> Option<i32> {
        #[cfg(target_os = "windows")]
        {
            self.dxgi.as_ref().map(|d| d.device_id)
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }

    pub fn query(&mut self) -> Option<GpuVramInfoDto> {
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::Graphics::Dxgi::{
                DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
                DXGI_QUERY_VIDEO_MEMORY_INFO,
            };

            if self.dxgi.is_none() {
                self.dxgi = init_best_dxgi_adapter();
            }
            let dxgi = self.dxgi.as_ref()?;

            if self.pdh.is_none() && !self.pdh_init_attempted {
                self.pdh = PdhDedicatedVramQuery::open();
                self.pdh_init_attempted = true;
            }

            let mut app_raw_bytes = 0u64;
            if let Some(ref adapter3) = dxgi.adapter3 {
                unsafe {
                    let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                    let seg = if dxgi.is_unified_memory {
                        DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL
                    } else {
                        DXGI_MEMORY_SEGMENT_GROUP_LOCAL
                    };
                    if adapter3.QueryVideoMemoryInfo(0, seg, &mut info).is_ok() {
                        app_raw_bytes = info.CurrentUsage;
                    }
                }
            }

            let pdh_bytes = if dxgi.is_unified_memory {
                None
            } else {
                self.pdh
                    .as_mut()
                    .and_then(|p| p.sample_for_luid(dxgi.luid_high, dxgi.luid_low))
            };

            let (app_used_bytes, system_used_bytes, other_apps_bytes) =
                compute_vram_breakdown(dxgi.total_bytes, app_raw_bytes, pdh_bytes);

            Some(GpuVramInfoDto {
                adapter_name: dxgi.adapter_name.clone(),
                short_name: dxgi.short_name.clone(),
                total_bytes: dxgi.total_bytes,
                app_used_bytes,
                system_used_bytes,
                other_apps_bytes,
                is_unified_memory: dxgi.is_unified_memory,
                device_id: dxgi.device_id,
            })
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }
}

#[cfg(target_os = "windows")]
fn init_best_dxgi_adapter() -> Option<CachedDxgiAdapter> {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIAdapter1, IDXGIAdapter3, IDXGIFactory1,
        DXGI_ADAPTER_FLAG_SOFTWARE,
    };

    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut best: Option<(i32, IDXGIAdapter1, String, u64, u64, i32, u32)> = None;

        let mut idx: u32 = 0;
        while let Ok(adapter) = factory.EnumAdapters1(idx) {
            let cur_idx = idx;
            idx += 1;

            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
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
                Some((_, _, _, best_ded, best_shared, _, _)) => {
                    (dedicated, shared) > (*best_ded, *best_shared)
                }
            };

            if replace {
                best = Some((
                    cur_idx as i32,
                    adapter,
                    name,
                    dedicated,
                    shared,
                    desc.AdapterLuid.HighPart,
                    desc.AdapterLuid.LowPart,
                ));
            }
        }

        let (device_id, adapter, adapter_name, dedicated, shared, luid_high, luid_low) = best?;
        let is_unified_memory = dedicated < 512 * 1024 * 1024 && shared > dedicated;
        let total_bytes = if is_unified_memory { shared } else { dedicated };
        if total_bytes == 0 {
            return None;
        }

        let adapter3 = adapter.cast::<IDXGIAdapter3>().ok();
        let short_name = shorten_gpu_name(&adapter_name);

        Some(CachedDxgiAdapter {
            device_id,
            luid_high,
            luid_low,
            adapter_name,
            short_name,
            total_bytes,
            is_unified_memory,
            adapter3,
        })
    }
}

/// Convenience query using a global lazy reusable `GpuMonitor` for callers without `&SharedState` (such as DirectML session builder).
pub fn preferred_directml_device_id() -> Option<i32> {
    use parking_lot::Mutex;
    use std::sync::OnceLock;

    static GLOBAL_GPU_MONITOR: OnceLock<Mutex<GpuMonitor>> = OnceLock::new();
    let m = GLOBAL_GPU_MONITOR.get_or_init(|| Mutex::new(GpuMonitor::new()));
    let guard = m.lock();
    guard.preferred_device_id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shorten_gpu_name() {
        assert_eq!(
            shorten_gpu_name("NVIDIA GeForce RTX 2060 SUPER"),
            "RTX 2060 SUPER"
        );
        assert_eq!(shorten_gpu_name("NVIDIA GeForce RTX 4070"), "RTX 4070");
        assert_eq!(shorten_gpu_name("AMD Radeon RX 7800 XT"), "RX 7800 XT");
        assert_eq!(shorten_gpu_name("AMD Radeon(TM) 780M Graphics"), "780M");
        assert_eq!(shorten_gpu_name("Intel(R) Arc(TM) A770 Graphics"), "A770");
    }

    #[test]
    fn test_pdh_luid_parsing_and_dual_gpu_filtering() {
        assert_eq!(
            parse_pdh_instance_luid("luid_0x00000000_0x00012A4F_phys_0"),
            Some((0, 0x0001_2a4f))
        );
        assert_eq!(
            parse_pdh_instance_luid("LUID_0x00000001_0x00ABCDEF_PHYS_1"),
            Some((1, 0x00ab_cdef))
        );
        assert_eq!(
            parse_pdh_instance_luid("pid_4120_luid_0x0_0x9f_phys_0"),
            Some((0, 0x9f))
        );
        assert_eq!(parse_pdh_instance_luid("invalid_instance"), None);

        // Simulate dual-GPU machine (iGPU LUID 0x1010 with 600 MB + dGPU LUID 0x2A4F with 7.2 GB across 2 phys segments)
        let samples = [
            ("luid_0x00000000_0x00001010_phys_0", 600_000_000i64),
            ("luid_0x00000000_0x00012A4F_phys_0", 7_000_000_000i64),
            ("luid_0x00000000_0x00012a4f_phys_1", 200_000_000i64),
        ];

        // Must match ONLY dGPU (case-insensitive) and ignore the 600 MB iGPU
        let dgpu_sum = sum_matching_luid_samples(samples, 0, 0x0001_2a4f);
        assert_eq!(dgpu_sum, Some(7_200_000_000));

        // Unknown LUID -> None (triggers clean fallback to app_used_bytes)
        assert_eq!(sum_matching_luid_samples(samples, 0, 0x9999_9999), None);
    }

    #[test]
    fn test_vram_breakdown_clamping_and_fallbacks() {
        let total = 8 * 1024 * 1024 * 1024u64; // 8.0 GiB
        let app = 4_400_000_000u64;
        let sys = 7_200_000_000u64;

        // 1. Normal PDH + DXGI case: other_apps = system - app
        let (a, s, o) = compute_vram_breakdown(total, app, Some(sys));
        assert_eq!(a, app);
        assert_eq!(s, sys);
        assert_eq!(o, sys - app);
        assert_eq!(a + o, s);

        // 2. Fallback when PDH fails (None): system falls back to app, other_apps = 0
        let (a, s, o) = compute_vram_breakdown(total, app, None);
        assert_eq!(a, app);
        assert_eq!(s, app);
        assert_eq!(o, 0);

        // 3. Sampling jitter where PDH reads slightly less than DXGI CurrentUsage: clamped so system >= app and other == 0
        let (a, s, o) = compute_vram_breakdown(total, app, Some(app - 50_000_000));
        assert_eq!(a, app);
        assert_eq!(s, app);
        assert_eq!(o, 0);

        // 4. Upper-bound clamping when values exceed total_bytes
        let (a, s, o) = compute_vram_breakdown(total, total + 100, Some(total + 500));
        assert_eq!(a, total);
        assert_eq!(s, total);
        assert_eq!(o, 0);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn test_dxgi_and_pdh_monitor_reuse_does_not_panic() {
        let mut monitor = GpuMonitor::new();
        let first = monitor.query();
        let second = monitor.query();
        if let (Some(g1), Some(g2)) = (first, second) {
            assert!(!g1.adapter_name.is_empty());
            assert_eq!(g1.total_bytes, g2.total_bytes);
            assert!(g2.system_used_bytes >= g2.app_used_bytes);
            assert_eq!(
                g2.other_apps_bytes,
                g2.system_used_bytes - g2.app_used_bytes
            );
            assert!(g2.system_used_bytes <= g2.total_bytes);
        }
    }
}
