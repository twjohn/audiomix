//! Windows Real-Time Audio Scheduling Helpers (MMCSS `"Pro Audio"` & EcoQoS opt-out).
//!
//! Keeps ONLY the dedicated real-time audio threads (WASAPI output callback + 4 USB/IP
//! isochronous receiver threads) scheduled at Windows Multimedia Class Scheduler Service
//! `"Pro Audio"` priority so heavy app/game launches can never preempt audio, while leaving
//! UI and background polling threads at normal priority so AudioMix never competes with games.

/// Opt the AudioMix process out of Windows 11 EcoQoS background Efficiency Mode and
/// hidden-window timer resolution throttling, while keeping normal process priority.
#[cfg(windows)]
pub fn disable_windows_eco_qos() {
    use windows::Win32::System::Threading::{
        GetCurrentProcess, ProcessPowerThrottling, SetProcessInformation,
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_STATE,
    };

    // Windows 11 22H2+ flag preventing the OS from throttling high-res timers when minimized to tray
    const PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION: u32 = 0x4;

    unsafe {
        let proc = GetCurrentProcess();
        let state_win11 = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED
                | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
            StateMask: 0,
        };
        let ok = SetProcessInformation(
            proc,
            ProcessPowerThrottling,
            (&state_win11 as *const PROCESS_POWER_THROTTLING_STATE).cast(),
            core::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
        .is_ok();

        if !ok {
            // Fallback for Windows 10 where IGNORE_TIMER_RESOLUTION is not recognized
            let state_win10 = PROCESS_POWER_THROTTLING_STATE {
                Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
                ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                StateMask: 0,
            };
            let _ = SetProcessInformation(
                proc,
                ProcessPowerThrottling,
                (&state_win10 as *const PROCESS_POWER_THROTTLING_STATE).cast(),
                core::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            );
        }
    }
}

#[cfg(not(windows))]
pub fn disable_windows_eco_qos() {}

/// RAII guard registering the current thread with Windows MMCSS `"Pro Audio"` (`AVRT_PRIORITY_CRITICAL`),
/// automatically reverting on drop. Safe to hold inside an audio callback closure or worker thread.
pub struct MmcssAudioGuard {
    #[cfg(windows)]
    handle: windows::Win32::Foundation::HANDLE,
}

// `HANDLE` returned by `AvSetMmThreadCharacteristicsW` is only ever held until the owning audio
// thread drops its closure/stack frame; wrap cleanly for `cpal`'s `Send` closure bound.
unsafe impl Send for MmcssAudioGuard {}

impl MmcssAudioGuard {
    #[cfg(windows)]
    pub fn register_pro_audio() -> Self {
        use windows::core::w;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::Threading::{
            AvSetMmThreadCharacteristicsW, AvSetMmThreadPriority, GetCurrentThread,
            SetThreadPriority, AVRT_PRIORITY_CRITICAL, THREAD_PRIORITY_HIGHEST,
        };

        let mut task_index = 0u32;
        let handle = unsafe {
            match AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task_index) {
                Ok(h) if !h.is_invalid() => {
                    let _ = AvSetMmThreadPriority(h, AVRT_PRIORITY_CRITICAL);
                    h
                }
                _ => {
                    // Fallback if MMCSS service is unavailable
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                    HANDLE::default()
                }
            }
        };
        Self { handle }
    }

    #[cfg(not(windows))]
    pub fn register_pro_audio() -> Self {
        Self {}
    }

    pub fn is_mmcss_registered(&self) -> bool {
        #[cfg(windows)]
        {
            !self.handle.is_invalid()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
}

#[cfg(windows)]
impl Drop for MmcssAudioGuard {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = windows::Win32::System::Threading::AvRevertMmThreadCharacteristics(
                    self.handle,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mmcss_pro_audio_and_eco_qos_registration() {
        disable_windows_eco_qos();
        let guard = MmcssAudioGuard::register_pro_audio();
        #[cfg(windows)]
        assert!(
            guard.is_mmcss_registered(),
            "expected Windows MMCSS Pro Audio registration to succeed"
        );
        drop(guard);
    }
}
