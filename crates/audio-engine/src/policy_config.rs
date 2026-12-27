//! Windows Audio Endpoint & Per-App Device Routing via COM/WinRT:
//! - `IPolicyConfig::SetDefaultEndpoint` switches Windows' active system default playback device.
//! - `IAudioPolicyConfigFactory::SetPersistedDefaultAudioEndpoint` routes individual running
//!   processes (PIDs) to specific playback devices when channels are unlinked.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderEndpointInfo {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualCablePair {
    pub label: String,
    /// Windows playback endpoint where apps send audio (e.g. `CABLE Input (...)`)
    pub render_name: String,
    /// Paired Windows capture endpoint that feeds AudioMix's RT DSP engine (e.g. `CABLE Output (...)`)
    pub capture_name: String,
}

pub fn is_virtual_audio_device_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.contains("audiomix - ")
        || l.contains("vb-audio")
        || l.contains("cable input")
        || l.contains("cable output")
        || l.contains("cable-a")
        || l.contains("cable-b")
        || l.contains("cable-c")
        || l.contains("cable-d")
        || l.contains("hi-fi cable")
        || l.contains("voicemeeter")
        || l.contains("virtual audio cable")
        || l.contains("virtual cable")
}

/// Pair matching Windows render (sink) and capture (source) virtual cable endpoints
/// (supports VB-Cable, VB-Cable A/B/C/D, Hi-Fi Cable, VoiceMeeter VAIO/AUX/VAIO3, and generic VACs).
pub fn match_virtual_cable_pairs(
    render_names: &[String],
    capture_names: &[String],
) -> Vec<VirtualCablePair> {
    let mut pairs = Vec::new();
    let mut used_captures = std::collections::HashSet::<String>::new();

    for r in render_names {
        if !is_virtual_audio_device_name(r) {
            continue;
        }
        let r_low = r.to_ascii_lowercase();
        let expected_cap_low = if r_low.contains(" input") {
            Some(r_low.replacen(" input", " output", 1))
        } else if r_low.contains(" in ") {
            Some(r_low.replacen(" in ", " out ", 1))
        } else if r_low.starts_with("speakers (") {
            Some(r_low.replacen("speakers (", "microphone (", 1))
        } else if r_low.contains(" speaker") {
            Some(r_low.replacen(" speaker", " microphone", 1))
        } else {
            None
        };

        let matched = capture_names.iter().find(|c| {
            let c_low = c.to_ascii_lowercase();
            if used_captures.contains(&c_low) {
                return false;
            }
            if let Some(exp) = &expected_cap_low {
                if &c_low == exp {
                    return true;
                }
            }
            // Match identical parenthesized hardware name (e.g. "Speakers (Virtual Cable 1)" <-> "Line (Virtual Cable 1)")
            if let (Some(r_paren), Some(c_paren)) = (r_low.find('('), c_low.find('(')) {
                if r_low[r_paren..] == c_low[c_paren..] {
                    return true;
                }
            }
            // Exact-name virtual cables (e.g. "Line 1 (Virtual Audio Cable)")
            c_low == r_low
        });

        if let Some(cap) = matched {
            used_captures.insert(cap.to_ascii_lowercase());
            let label = if r_low.starts_with("speakers (") {
                r.split('(')
                    .nth(1)
                    .map(|s| s.trim_end_matches(')').trim().to_string())
                    .unwrap_or_else(|| r.clone())
            } else {
                r.split('(')
                    .next()
                    .unwrap_or(r)
                    .replace(" Input", "")
                    .replace(" input", "")
                    .trim()
                    .to_string()
            };
            pairs.push(VirtualCablePair {
                label: if label.is_empty() { r.clone() } else { label },
                render_name: r.clone(),
                capture_name: cap.clone(),
            });
        }
    }

    pairs.sort_by(|a, b| a.label.to_ascii_lowercase().cmp(&b.label.to_ascii_lowercase()));
    pairs
}

#[cfg(windows)]
mod imp {
    use std::collections::HashMap;
    use std::ffi::c_void;

    use windows::core::{GUID, HRESULT, HSTRING, PCWSTR};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{
        eCapture, eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole, IMMDevice,
        IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED, STGM_READ,
    };
    use windows::Win32::System::WinRT::{
        RoGetActivationFactory, RoInitialize, RoUninitialize, WindowsCreateString,
        RO_INIT_MULTITHREADED,
    };

    use super::RenderEndpointInfo;

    #[windows_core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    unsafe trait IPolicyConfig: windows_core::IUnknown {
        fn get_mix_format(&self, id: PCWSTR, fmt: *mut *mut c_void) -> HRESULT;
        fn get_device_format(&self, id: PCWSTR, def: i32, fmt: *mut *mut c_void) -> HRESULT;
        fn reset_device_format(&self, id: PCWSTR) -> HRESULT;
        fn set_device_format(&self, id: PCWSTR, ep: *mut c_void, mix: *mut c_void) -> HRESULT;
        fn get_processing_period(&self, id: PCWSTR, def: i32, d: *mut i64, m: *mut i64)
            -> HRESULT;
        fn set_processing_period(&self, id: PCWSTR, p: *mut i64) -> HRESULT;
        fn get_share_mode(&self, id: PCWSTR, m: *mut c_void) -> HRESULT;
        fn set_share_mode(&self, id: PCWSTR, m: *mut c_void) -> HRESULT;
        fn get_property_value(&self, id: PCWSTR, key: *const c_void, val: *mut c_void) -> HRESULT;
        fn set_property_value(&self, id: PCWSTR, key: *const c_void, val: *const c_void)
            -> HRESULT;
        fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
        fn set_endpoint_visibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
    }

    // CPolicyConfigClient CLSID: {870af99c-171d-4f9e-af0d-e63df40c2bc9}
    const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    // IAudioPolicyConfigFactory (Win10 21H2+ / Win11): {ab3d4648-e242-459f-b02f-541c70306324}
    const IID_AUDIO_POLICY_CONFIG_21H2: GUID =
        GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324);
    const IID_AUDIO_POLICY_CONFIG_LEGACY: GUID =
        GUID::from_u128(0x2a59116d_6c4f_45e0_a74f_707e3fef9258);

    const DEVINTERFACE_AUDIO_RENDER: &str = "{e6327cad-dcec-4949-ae8a-991e976a79d2}";

    struct ComGuard(bool);

    impl ComGuard {
        fn init() -> Self {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            Self(hr.is_ok())
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    #[repr(C)]
    struct IUnknownVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
    }

    unsafe fn com_release(ptr: *mut c_void) {
        if !ptr.is_null() {
            let vtbl = *(ptr as *const *const IUnknownVtbl);
            ((*vtbl).release)(ptr);
        }
    }

    unsafe fn device_friendly_name(dev: &IMMDevice) -> String {
        let Ok(store) = dev.OpenPropertyStore(STGM_READ) else {
            return String::new();
        };
        let Ok(val) = store.GetValue(&PKEY_Device_FriendlyName) else {
            return String::new();
        };
        val.to_string()
    }

    /// Enumerate all active Windows playback endpoints with disambiguated display names
    /// (e.g., `"ASUS VG34V (...) #1"` and `"ASUS VG34V (...) #2"` when two monitors share a name).
    pub fn list_active_render_endpoints() -> Vec<RenderEndpointInfo> {
        let _com = ComGuard::init();
        let mut raw_list: Vec<(String, String)> = Vec::new();
        let mut default_id = String::new();

        unsafe {
            let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return Vec::new();
            };
            if let Ok(def) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                if let Ok(pw) = def.GetId() {
                    default_id = pw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(pw.0 as *const c_void));
                }
            }
            let Ok(collection) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
                return Vec::new();
            };
            let count = collection.GetCount().unwrap_or(0);
            for i in 0..count {
                let Ok(dev) = collection.Item(i) else {
                    continue;
                };
                let name = device_friendly_name(&dev);
                let id = if let Ok(pw) = dev.GetId() {
                    let s = pw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(pw.0 as *const c_void));
                    s
                } else {
                    String::new()
                };
                if !id.is_empty() && !name.is_empty() {
                    raw_list.push((id, name));
                }
            }
        }

        // Count duplicate friendly names so identical monitors get distinct "#1" / "#2" labels
        let mut counts: HashMap<String, usize> = HashMap::new();
        for (_, name) in &raw_list {
            *counts.entry(name.to_ascii_lowercase()).or_insert(0) += 1;
        }
        let mut seen: HashMap<String, usize> = HashMap::new();

        raw_list
            .into_iter()
            .map(|(id, name)| {
                let key = name.to_ascii_lowercase();
                let display_name = if counts.get(&key).copied().unwrap_or(0) > 1 {
                    let idx = seen.entry(key).or_insert(0);
                    *idx += 1;
                    format!("{name} #{idx}")
                } else {
                    name.clone()
                };
                RenderEndpointInfo {
                    is_default: id.eq_ignore_ascii_case(&default_id),
                    id,
                    name,
                    display_name,
                }
            })
            .collect()
    }

    /// Resolve an active Windows render endpoint by its exact MMDevice ID, disambiguated
    /// display name (`"ASUS VG34V (...) #2"`), or base friendly name.
    pub fn find_render_device_id_by_name(query: &str) -> Result<(String, String), String> {
        let target = query.trim().to_ascii_lowercase();
        if target.is_empty() {
            return Err("Empty device name".to_string());
        }
        let endpoints = list_active_render_endpoints();

        // 1. Exact ID match
        if let Some(ep) = endpoints.iter().find(|e| e.id.to_ascii_lowercase() == target) {
            return Ok((ep.id.clone(), ep.display_name.clone()));
        }
        // 2. Exact disambiguated display_name match (e.g. "ASUS VG34V (...) #2")
        if let Some(ep) = endpoints
            .iter()
            .find(|e| e.display_name.to_ascii_lowercase() == target)
        {
            return Ok((ep.id.clone(), ep.display_name.clone()));
        }
        // 3. Exact base friendly name match
        if let Some(ep) = endpoints
            .iter()
            .find(|e| e.name.to_ascii_lowercase() == target)
        {
            return Ok((ep.id.clone(), ep.display_name.clone()));
        }
        // 4. Substring fallback
        if let Some(ep) = endpoints.iter().find(|e| {
            let dn = e.display_name.to_ascii_lowercase();
            let bn = e.name.to_ascii_lowercase();
            dn.contains(&target) || target.contains(&bn)
        }) {
            return Ok((ep.id.clone(), ep.display_name.clone()));
        }

        Err(format!("Active output device '{query}' not found"))
    }

    pub fn set_system_default_render_device_by_id(device_id: &str) -> Result<(), String> {
        let _com = ComGuard::init();
        unsafe {
            let policy: IPolicyConfig =
                CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
                    .map_err(|e| format!("Failed to create IPolicyConfig: {e}"))?;
            let wide_id: Vec<u16> = device_id.encode_utf16().chain(Some(0)).collect();
            for role in [eConsole, eMultimedia, eCommunications] {
                let hr = policy.set_default_endpoint(PCWSTR(wide_id.as_ptr()), role);
                if hr.is_err() {
                    return Err(format!(
                        "IPolicyConfig::SetDefaultEndpoint({role:?}) failed: {hr:?}"
                    ));
                }
            }
        }
        Ok(())
    }

    /// Switch Windows' system default playback device (`eConsole`, `eMultimedia`, `eCommunications`)
    /// via `IPolicyConfig::SetDefaultEndpoint`.
    pub fn set_system_default_render_device(device_name: &str) -> Result<String, String> {
        let (device_id, matched_name) = find_render_device_id_by_name(device_name)?;
        set_system_default_render_device_by_id(&device_id)?;
        Ok(matched_name)
    }

    /// Switches Windows' system default microphone (`eCapture`) across Console, Multimedia,
    /// and Communications roles so newly attached Virtual Cables never hijack the physical mic.
    pub fn set_system_default_capture_device(device_name: &str) -> Result<String, String> {
        let _com = ComGuard::init();
        let target = device_name.trim().to_ascii_lowercase();
        let mut found: Option<(String, String)> = None;

        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("Failed to create MMDeviceEnumerator: {e}"))?;
            let collection = enumerator
                .EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
                .map_err(|e| format!("Failed to enumerate capture endpoints: {e}"))?;
            let count = collection.GetCount().unwrap_or(0);
            for i in 0..count {
                let Ok(dev) = collection.Item(i) else {
                    continue;
                };
                let name = device_friendly_name(&dev);
                if name.is_empty() {
                    continue;
                }
                let Ok(pw) = dev.GetId() else {
                    continue;
                };
                let id = pw.to_string().unwrap_or_default();
                windows::Win32::System::Com::CoTaskMemFree(Some(pw.0 as *const c_void));
                let n_low = name.to_ascii_lowercase();
                if n_low == target || n_low.contains(&target) || target.contains(&n_low) {
                    found = Some((id, name));
                    break;
                }
            }
        }

        let (id, matched) = found
            .ok_or_else(|| format!("Capture endpoint '{device_name}' not found in Windows"))?;
        set_system_default_render_device_by_id(&id)?;
        Ok(matched)
    }

    struct RoGuard(bool);

    impl RoGuard {
        fn init() -> Self {
            Self(unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok())
        }
    }

    impl Drop for RoGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { RoUninitialize() };
            }
        }
    }

    struct RawComPtr(*mut c_void);

    impl Drop for RawComPtr {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { com_release(self.0) };
            }
        }
    }

    unsafe fn open_audio_policy_factory() -> Result<RawComPtr, String> {
        let class_name = HSTRING::from("Windows.Media.Internal.AudioPolicyConfig");

        if let Ok(unk) = RoGetActivationFactory::<windows::core::IUnknown>(&class_name) {
            let mut ptr: *mut c_void = std::ptr::null_mut();
            if windows::core::Interface::query(&unk, &IID_AUDIO_POLICY_CONFIG_21H2, &mut ptr)
                .is_ok()
                && !ptr.is_null()
            {
                return Ok(RawComPtr(ptr));
            }
            let mut ptr_legacy: *mut c_void = std::ptr::null_mut();
            if windows::core::Interface::query(
                &unk,
                &IID_AUDIO_POLICY_CONFIG_LEGACY,
                &mut ptr_legacy,
            )
            .is_ok()
                && !ptr_legacy.is_null()
            {
                return Ok(RawComPtr(ptr_legacy));
            }
        }

        Err("IAudioPolicyConfigFactory not available on this Windows version".to_string())
    }

    fn format_render_interface_path(mmdevice_id: &str) -> String {
        format!(r"\\?\SWD#MMDEVAPI#{mmdevice_id}#{DEVINTERFACE_AUDIO_RENDER}")
    }

    /// Best-effort per-process Windows playback routing (used when playback channels are unlinked).
    pub fn set_process_render_device(pid: u32, device_name: Option<&str>) -> Result<(), String> {
        if pid == 0 {
            return Ok(());
        }
        let target_mm_id = match device_name {
            Some(name) if !name.trim().is_empty() => {
                let (mm_id, _) = find_render_device_id_by_name(name)?;
                Some(mm_id)
            }
            _ => None,
        };

        let _com = ComGuard::init();
        let _ro = RoGuard::init();
        unsafe {
            let factory = open_audio_policy_factory()?;
            let vtbl = *(factory.0 as *const *const *const c_void);
            let set_fn: unsafe extern "system" fn(
                *mut c_void,
                u32,
                EDataFlow,
                ERole,
                *mut c_void,
            ) -> HRESULT = std::mem::transmute(*vtbl.add(25));

            let hstring_dev = if let Some(ref mm_id) = target_mm_id {
                let s = format_render_interface_path(mm_id);
                let wide: Vec<u16> = s.encode_utf16().collect();
                WindowsCreateString(Some(&wide))
                    .map_err(|e| format!("WindowsCreateString failed: {e}"))?
            } else {
                HSTRING::new()
            };

            let raw_hstr = std::mem::transmute_copy::<HSTRING, *mut c_void>(&hstring_dev);
            let hr1 = set_fn(factory.0, pid, eRender, eMultimedia, raw_hstr);
            let hr2 = set_fn(factory.0, pid, eRender, eConsole, raw_hstr);
            let _hr3 = set_fn(factory.0, pid, eRender, eCommunications, raw_hstr);
            drop(hstring_dev);
            drop(factory);

            if hr1.is_err() && hr2.is_err() {
                return Err(format!(
                    "SetPersistedDefaultAudioEndpoint(pid={pid}) failed: {hr1:?} / {hr2:?}"
                ));
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::RenderEndpointInfo;

    pub fn list_active_render_endpoints() -> Vec<RenderEndpointInfo> {
        Vec::new()
    }

    pub fn find_render_device_id_by_name(_query: &str) -> Result<(String, String), String> {
        Err("Not supported on this OS".to_string())
    }

    pub fn set_system_default_render_device_by_id(_device_id: &str) -> Result<(), String> {
        Ok(())
    }

    pub fn set_system_default_render_device(_device_name: &str) -> Result<String, String> {
        Err("Not supported on this OS".to_string())
    }

    pub fn set_system_default_capture_device(_device_name: &str) -> Result<String, String> {
        Err("Not supported on this OS".to_string())
    }

    pub fn set_process_render_device(_pid: u32, _device_name: Option<&str>) -> Result<(), String> {
        Ok(())
    }
}

pub use imp::{
    find_render_device_id_by_name, list_active_render_endpoints, set_process_render_device,
    set_system_default_capture_device, set_system_default_render_device,
    set_system_default_render_device_by_id,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_list_render_endpoints_disambiguates_duplicates() {
        let eps = list_active_render_endpoints();
        println!("Active Windows render endpoints ({}):", eps.len());
        for ep in &eps {
            println!(
                "  default={} display='{}' id={}",
                ep.is_default, ep.display_name, ep.id
            );
        }
        // Ensure every display_name is unique so duplicate monitors are selectable individually
        let mut uniq = std::collections::HashSet::new();
        for ep in &eps {
            assert!(
                uniq.insert(ep.display_name.clone()),
                "Duplicate display_name found: {}",
                ep.display_name
            );
        }
    }

    #[test]
    fn test_match_virtual_cable_pairs_vb_and_voicemeeter() {
        let renders = vec![
            "Speakers (SteelSeries Alias)".to_string(),
            "CABLE Input (VB-Audio Virtual Cable)".to_string(),
            "VoiceMeeter Input (VB-Audio VoiceMeeter VAIO)".to_string(),
            "VoiceMeeter Aux Input (VB-Audio VoiceMeeter AUX VAIO)".to_string(),
            "VoiceMeeter VAIO3 Input (VB-Audio VoiceMeeter VAIO3)".to_string(),
            "Line 1 (Virtual Audio Cable)".to_string(),
            "Speakers (Virtual Cable 1)".to_string(),
        ];
        let captures = vec![
            "Microphone (SteelSeries Alias)".to_string(),
            "CABLE Output (VB-Audio Virtual Cable)".to_string(),
            "VoiceMeeter Output (VB-Audio VoiceMeeter VAIO)".to_string(),
            "VoiceMeeter Aux Output (VB-Audio VoiceMeeter AUX VAIO)".to_string(),
            "VoiceMeeter VAIO3 Output (VB-Audio VoiceMeeter VAIO3)".to_string(),
            "Line 1 (Virtual Audio Cable)".to_string(),
            "Microphone (Virtual Cable 1)".to_string(),
        ];
        let pairs = match_virtual_cable_pairs(&renders, &captures);
        assert_eq!(pairs.len(), 6);
        assert_eq!(pairs[0].label, "CABLE");
        assert_eq!(pairs[0].render_name, "CABLE Input (VB-Audio Virtual Cable)");
        assert_eq!(pairs[0].capture_name, "CABLE Output (VB-Audio Virtual Cable)");
        assert_eq!(pairs[1].label, "Line 1");
        assert_eq!(pairs[2].label, "Virtual Cable 1");
        assert_eq!(pairs[3].label, "VoiceMeeter");
        assert_eq!(pairs[4].label, "VoiceMeeter Aux");
        assert_eq!(pairs[5].label, "VoiceMeeter VAIO3");
    }
}
