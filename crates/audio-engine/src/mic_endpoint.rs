use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareMicStatus {
    pub device_name: String,
    pub muted: bool,
    pub available: bool,
}

impl Default for HardwareMicStatus {
    fn default() -> Self {
        Self {
            device_name: "Default Microphone".to_string(),
            muted: false,
            available: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SystemMasterVolume {
    /// Windows system volume scalar `0.0..=1.0` (`0%..100%`) on the default playback device.
    pub scalar: f32,
    pub muted: bool,
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eCapture, eCommunications, eConsole, eMultimedia, eRender, IMMDevice, IMMDeviceEnumerator,
        MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
        STGM_READ,
    };

    use super::{HardwareMicStatus, SystemMasterVolume};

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

    unsafe fn device_friendly_name(dev: &IMMDevice) -> String {
        let Ok(store) = dev.OpenPropertyStore(STGM_READ) else {
            return "Microphone".to_string();
        };
        let Ok(val) = store.GetValue(&PKEY_Device_FriendlyName) else {
            return "Microphone".to_string();
        };
        let s = val.to_string();
        if s.trim().is_empty() {
            "Microphone".to_string()
        } else {
            s
        }
    }

    unsafe fn find_target_mic(
        enumerator: &IMMDeviceEnumerator,
        preferred_name: Option<&str>,
    ) -> Option<(IMMDevice, String)> {
        let pref = preferred_name
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        if let Ok(collection) = enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) {
            let count = collection.GetCount().unwrap_or(0);
            let mut all: Vec<(IMMDevice, String)> = Vec::new();
            for i in 0..count {
                if let Ok(dev) = collection.Item(i) {
                    let name = device_friendly_name(&dev);
                    all.push((dev, name));
                }
            }

            // 1. Exact or substring match against user's configured Mic input device
            if let Some(ref target) = pref {
                if let Some(exact) = all
                    .iter()
                    .find(|(_, n)| n.to_ascii_lowercase() == *target)
                {
                    return Some(exact.clone());
                }
                if let Some(partial) = all
                    .iter()
                    .find(|(_, n)| n.to_ascii_lowercase().contains(target))
                {
                    return Some(partial.clone());
                }
            }

            // 2. If default capture is a virtual Sonar mic, prefer a real hardware mic (e.g. SteelSeries Alias)
            if let Ok(def) = enumerator
                .GetDefaultAudioEndpoint(eCapture, eCommunications)
                .or_else(|_| enumerator.GetDefaultAudioEndpoint(eCapture, eMultimedia))
            {
                let def_name = device_friendly_name(&def);
                let def_lower = def_name.to_ascii_lowercase();
                if def_lower.contains("sonar") {
                    if let Some(hw) = all.iter().find(|(_, n)| {
                        let l = n.to_ascii_lowercase();
                        l.contains("steelseries") && !l.contains("sonar")
                    }) {
                        return Some(hw.clone());
                    }
                }
                return Some((def, def_name));
            }

            if let Some(first) = all.into_iter().next() {
                return Some(first);
            }
        }

        // Direct default fallback
        let dev = enumerator
            .GetDefaultAudioEndpoint(eCapture, eCommunications)
            .or_else(|_| enumerator.GetDefaultAudioEndpoint(eCapture, eMultimedia))
            .ok()?;
        let name = device_friendly_name(&dev);
        Some((dev, name))
    }

    pub fn get_hardware_mic_status(preferred_name: Option<&str>) -> HardwareMicStatus {
        let _com = ComGuard::init();
        unsafe {
            let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return HardwareMicStatus::default();
            };
            let Some((dev, name)) = find_target_mic(&enumerator, preferred_name) else {
                return HardwareMicStatus::default();
            };
            let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) else {
                return HardwareMicStatus {
                    device_name: name,
                    muted: false,
                    available: false,
                };
            };
            let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            HardwareMicStatus {
                device_name: name,
                muted,
                available: true,
            }
        }
    }

    fn set_hardware_mic_mute_inner(
        preferred_name: Option<&str>,
        muted: bool,
        sync_alias_hid: bool,
    ) -> Result<HardwareMicStatus, String> {
        let _com = ComGuard::init();
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("Failed to create MMDeviceEnumerator: {e}"))?;
            let (dev, name) = find_target_mic(&enumerator, preferred_name)
                .ok_or_else(|| "No active Windows microphone endpoint found".to_string())?;
            let vol = dev
                .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
                .map_err(|e| format!("Failed to activate IAudioEndpointVolume on '{name}': {e}"))?;
            vol.SetMute(muted, std::ptr::null())
                .map_err(|e| format!("Failed to set hardware mute on '{name}': {e}"))?;
            // Sync physical SteelSeries Alias hardware mute & red-"X" LED over USB HID (0xFFC0)
            if sync_alias_hid && name.to_ascii_lowercase().contains("alias") {
                let _ = crate::alias_hid::set_alias_hardware_mute(muted);
            }
            let actual = vol.GetMute().map(|b| b.as_bool()).unwrap_or(muted);
            Ok(HardwareMicStatus {
                device_name: name,
                muted: actual,
                available: true,
            })
        }
    }

    pub fn set_hardware_mic_mute(
        preferred_name: Option<&str>,
        muted: bool,
    ) -> Result<HardwareMicStatus, String> {
        set_hardware_mic_mute_inner(preferred_name, muted, true)
    }

    /// Update Windows endpoint mute without writing back over Alias HID (used when syncing
    /// incoming physical button events from the Alias itself to avoid redundant HID writes).
    pub fn set_windows_mic_mute_only(
        preferred_name: Option<&str>,
        muted: bool,
    ) -> Result<HardwareMicStatus, String> {
        set_hardware_mic_mute_inner(preferred_name, muted, false)
    }

    pub fn set_hardware_mic_volume(
        preferred_name: Option<&str>,
        scalar: f32,
    ) -> Result<f32, String> {
        let _com = ComGuard::init();
        let clamped = scalar.clamp(0.0, 1.0);
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("Failed to create MMDeviceEnumerator: {e}"))?;
            let (dev, name) = find_target_mic(&enumerator, preferred_name)
                .ok_or_else(|| "No active Windows microphone endpoint found".to_string())?;
            let vol = dev
                .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
                .map_err(|e| format!("Failed to activate IAudioEndpointVolume on '{name}': {e}"))?;
            vol.SetMasterVolumeLevelScalar(clamped, std::ptr::null())
                .map_err(|e| format!("Failed to set hardware volume on '{name}': {e}"))?;
            Ok(vol.GetMasterVolumeLevelScalar().unwrap_or(clamped))
        }
    }

    /// Read Windows' current default playback device volume (`0.0..=1.0`) and mute state
    /// (the exact endpoint controlled by keyboard Vol+/Vol-/Mute keys and the taskbar slider).
    pub fn get_system_master_volume() -> Option<SystemMasterVolume> {
        let _com = ComGuard::init();
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let dev = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia))
                .ok()?;
            let vol = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()?;
            let scalar = vol.GetMasterVolumeLevelScalar().ok()?.clamp(0.0, 1.0);
            let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            Some(SystemMasterVolume { scalar, muted })
        }
    }

    /// Write scalar volume (`0.0..=1.0`) and mute state to Windows' current default playback device
    /// so the Windows taskbar speaker slider & icon mirror AudioMix's Master Bus.
    pub fn set_system_master_volume(scalar: f32, muted: bool) -> Result<(), String> {
        let _com = ComGuard::init();
        let clamped = scalar.clamp(0.0, 1.0);
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("Failed to create MMDeviceEnumerator: {e}"))?;
            let dev = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia))
                .map_err(|e| format!("No active default playback device: {e}"))?;
            let vol = dev
                .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
                .map_err(|e| format!("Failed to activate IAudioEndpointVolume: {e}"))?;
            let _ = vol.SetMasterVolumeLevelScalar(clamped, std::ptr::null());
            let _ = vol.SetMute(muted, std::ptr::null());
            Ok(())
        }
    }

    /// Persistent cached COM handle to Windows' default render `IAudioEndpointVolume`.
    /// Avoids recreating `MMDeviceEnumerator` + COM proxies 20 times/sec on the telemetry thread.
    pub struct SystemMasterMonitor {
        enumerator: Option<IMMDeviceEnumerator>,
        cached_dev_id: String,
        cached_vol: Option<IAudioEndpointVolume>,
        last_dev_check: std::time::Instant,
        endpoint_switched: bool,
        // Declared LAST so COM interfaces release BEFORE `CoUninitialize()` runs on drop!
        _com: ComGuard,
    }

    impl SystemMasterMonitor {
        pub fn new() -> Self {
            let com = ComGuard::init();
            let enumerator = unsafe {
                CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .ok()
            };
            Self {
                enumerator,
                cached_dev_id: String::new(),
                cached_vol: None,
                last_dev_check: std::time::Instant::now()
                    .checked_sub(std::time::Duration::from_secs(2))
                    .unwrap_or_else(std::time::Instant::now),
                endpoint_switched: false,
                _com: com,
            }
        }

        pub fn invalidate(&mut self) {
            self.cached_vol = None;
            self.cached_dev_id.clear();
            self.endpoint_switched = false;
        }

        fn ensure_endpoint(&mut self, force_refresh: bool) {
            use windows::Win32::System::Com::CoTaskMemFree;

            let need_check = force_refresh
                || self.cached_vol.is_none()
                || self.last_dev_check.elapsed() >= std::time::Duration::from_millis(800);

            if need_check {
                self.last_dev_check = std::time::Instant::now();
                if self.enumerator.is_none() {
                    self.enumerator = unsafe {
                        CoCreateInstance::<_, IMMDeviceEnumerator>(
                            &MMDeviceEnumerator,
                            None,
                            CLSCTX_ALL,
                        )
                        .ok()
                    };
                }
                if let Some(ref enumerator) = self.enumerator {
                    unsafe {
                        if let Ok(dev) = enumerator
                            .GetDefaultAudioEndpoint(eRender, eConsole)
                            .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia))
                        {
                            let id = dev
                                .GetId()
                                .ok()
                                .map(|pw| {
                                    let s = pw.to_string().unwrap_or_default();
                                    CoTaskMemFree(Some(pw.0 as *const _));
                                    s
                                })
                                .unwrap_or_default();
                            if self.cached_vol.is_none() || (!id.is_empty() && id != self.cached_dev_id)
                            {
                                if !self.cached_dev_id.is_empty() && !id.is_empty() && id != self.cached_dev_id {
                                    self.endpoint_switched = true;
                                }
                                self.cached_vol =
                                    dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok();
                                self.cached_dev_id = id;
                            }
                        } else {
                            self.cached_vol = None;
                        }
                    }
                }
            }
        }

        pub fn get(&mut self) -> Option<SystemMasterVolume> {
            self.get_checked().map(|(v, _)| v)
        }

        /// Returns `(volume, endpoint_switched)`. When `endpoint_switched` is `true`, Windows just
        /// changed its default render endpoint, so the caller should push AudioMix's Master Bus
        /// onto the new endpoint instead of pulling the new endpoint's old cached volume.
        pub fn get_checked(&mut self) -> Option<(SystemMasterVolume, bool)> {
            self.ensure_endpoint(false);
            let switched = std::mem::replace(&mut self.endpoint_switched, false);
            let vol = self.cached_vol.as_ref()?;
            unsafe {
                match (vol.GetMasterVolumeLevelScalar(), vol.GetMute()) {
                    (Ok(scalar), Ok(muted)) => Some((
                        SystemMasterVolume {
                            scalar: scalar.clamp(0.0, 1.0),
                            muted: muted.as_bool(),
                        },
                        switched,
                    )),
                    _ => {
                        self.invalidate();
                        None
                    }
                }
            }
        }

        /// Apply master volume & mute to Windows' default render endpoint and return the
        /// quantized readback scalar so coarse UAC1 steps never cause feedback jitter.
        pub fn set(&mut self, scalar: f32, muted: bool) -> Option<f32> {
            let clamped = scalar.clamp(0.0, 1.0);
            self.ensure_endpoint(true);
            self.endpoint_switched = false;
            if let Some(vol) = self.cached_vol.as_ref() {
                unsafe {
                    let _ = vol.SetMasterVolumeLevelScalar(clamped, std::ptr::null());
                    let _ = vol.SetMute(muted, std::ptr::null());
                    return vol
                        .GetMasterVolumeLevelScalar()
                        .ok()
                        .map(|s| s.clamp(0.0, 1.0))
                        .or(Some(clamped));
                }
            }
            None
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{HardwareMicStatus, SystemMasterVolume};

    pub fn get_hardware_mic_status(_preferred_name: Option<&str>) -> HardwareMicStatus {
        HardwareMicStatus::default()
    }

    pub fn set_hardware_mic_mute(
        _preferred_name: Option<&str>,
        muted: bool,
    ) -> Result<HardwareMicStatus, String> {
        Ok(HardwareMicStatus {
            device_name: "Microphone".to_string(),
            muted,
            available: false,
        })
    }

    pub fn set_windows_mic_mute_only(
        _preferred_name: Option<&str>,
        muted: bool,
    ) -> Result<HardwareMicStatus, String> {
        Ok(HardwareMicStatus {
            device_name: "Microphone".to_string(),
            muted,
            available: false,
        })
    }

    pub fn set_hardware_mic_volume(
        _preferred_name: Option<&str>,
        scalar: f32,
    ) -> Result<f32, String> {
        Ok(scalar.clamp(0.0, 1.0))
    }

    pub fn get_system_master_volume() -> Option<SystemMasterVolume> {
        None
    }

    pub fn set_system_master_volume(_scalar: f32, _muted: bool) -> Result<(), String> {
        Ok(())
    }

    pub struct SystemMasterMonitor;

    impl SystemMasterMonitor {
        pub fn new() -> Self {
            Self
        }
        pub fn invalidate(&mut self) {}
        pub fn get(&mut self) -> Option<SystemMasterVolume> {
            None
        }
        pub fn get_checked(&mut self) -> Option<(SystemMasterVolume, bool)> {
            None
        }
        pub fn set(&mut self, scalar: f32, _muted: bool) -> Option<f32> {
            Some(scalar.clamp(0.0, 1.0))
        }
    }
}

pub use imp::{
    get_hardware_mic_status, get_system_master_volume, set_hardware_mic_mute,
    set_hardware_mic_volume, set_system_master_volume, set_windows_mic_mute_only,
    SystemMasterMonitor,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_hardware_mic_readonly() {
        let status = get_hardware_mic_status(None);
        println!(
            "Detected hardware mic endpoint: '{}' (available={}, muted={})",
            status.device_name, status.available, status.muted
        );
    }
}
